/-!
A two-observation-level fragment of ADR-0129. A private comparison is
abstracted to a Boolean input; this is not the production type checker.
The observation is the ordered public-log trace (including absence).
-/
namespace PublicLog

inductive Expr where
  | lit (b : Bool)
  | publicInput
  | privateInput
  | choose (cond yes no : Expr)

def eval (p s : Bool) : Expr → Bool
  | .lit b => b
  | .publicInput => p
  | .privateInput => s
  | .choose c t f => if eval p s c then eval p s t else eval p s f

-- The public projection of label union: all contributors must be public.
def isPublic : Expr → Bool
  | .lit _ => true
  | .publicInput => true
  | .privateInput => false
  | .choose c t f => isPublic c && (isPublic t && isPublic f)

theorem publicValue (p s₁ s₂ : Bool) (e : Expr)
    (h : isPublic e = true) : eval p s₁ e = eval p s₂ e := by
  induction e with
  | lit b => rfl
  | publicInput => rfl
  | privateInput => simp [isPublic] at h
  | choose c t f ihc iht ihf =>
    simp only [isPublic, Bool.and_eq_true] at h
    simp only [eval]
    rw [ihc h.1, iht h.2.1, ihf h.2.2]

inductive Cmd where
  | skip
  | emit (value : Expr)
  | guarded (cond : Expr) (body : Cmd)
  | seq (l r : Cmd)

-- pc is true precisely when the enclosing control context is public.
def safe (pc : Bool) : Cmd → Bool
  | .skip => true
  | .emit e => pc && isPublic e
  | .guarded c body => safe (pc && isPublic c) body
  | .seq l r => safe pc l && safe pc r

def observe (p s : Bool) : Cmd → List Bool
  | .skip => []
  | .emit e => [eval p s e]
  | .guarded c body => if eval p s c then observe p s body else []
  | .seq l r => observe p s l ++ observe p s r

theorem quiet (p s : Bool) (c : Cmd) (h : safe false c = true) :
    observe p s c = [] := by
  induction c with
  | skip => rfl
  | emit e => simp [safe] at h
  | guarded e body ih =>
    have hb : safe false body = true := by simpa [safe] using h
    simp [observe, ih hb]
  | seq l r ihl ihr =>
    simp only [safe, Bool.and_eq_true] at h
    simp [observe, ihl h.1, ihr h.2]

-- Two runs agree on the public input but may have arbitrary private inputs.
-- Equality of lists covers the contents, order and number of log records.
theorem noninterference (p s₁ s₂ : Bool) (c : Cmd)
    (h : safe true c = true) : observe p s₁ c = observe p s₂ c := by
  induction c with
  | skip => rfl
  | emit e =>
    have he : isPublic e = true := by simpa [safe] using h
    simp only [observe, publicValue p s₁ s₂ e he]
  | guarded e body ih =>
    cases he : isPublic e with
    | false =>
      have hb : safe false body = true := by simpa [safe, he] using h
      simp [observe, quiet p s₁ body hb, quiet p s₂ body hb]
    | true =>
      have hb : safe true body = true := by simpa [safe, he] using h
      simp only [observe]
      rw [publicValue p s₁ s₂ e he, ih hb]
  | seq l r ihl ihr =>
    simp only [safe, Bool.and_eq_true] at h
    simp only [observe, ihl h.1, ihr h.2]

-- Concrete two-run leaks, not just failures of admission.
def direct : Cmd := .emit .privateInput
def implicitValue : Cmd := .emit (.choose .privateInput (.lit true) (.lit false))
def implicitPresence : Cmd := .guarded .privateInput (.emit (.lit true))

example : observe false false direct ≠ observe false true direct := by decide
example : observe false false implicitValue ≠ observe false true implicitValue := by decide
example : observe false false implicitPresence ≠ observe false true implicitPresence := by decide
example : safe true direct = false := by decide
example : safe true implicitValue = false := by decide
example : safe true implicitPresence = false := by decide
example : safe true (.guarded .publicInput (.emit (.lit true))) = true := by decide

-- Syntax projection to the actual checker. left/right are session-labelled
-- parameters; the comparison is the private input of the abstract model.
def exprText : Expr → String
  | .lit b => toString b
  | .publicInput => "flag"
  | .privateInput => "(left == right)"
  | .choose c t f =>
    "(if " ++ exprText c ++ " { " ++ exprText t ++ " } else { " ++ exprText f ++ " })"

-- Literal backslash-n separates statements in the TSV body.
def cmdText : Cmd → String
  | .skip => "()"
  | .emit e => "log.public(" ++ exprText e ++ ")"
  | .guarded c body => "if " ++ exprText c ++ " {\\n" ++ cmdText body ++ "\\n}"
  | .seq l r => cmdText l ++ "\\n" ++ cmdText r

def atoms : List Expr := [.lit false, .lit true, .publicInput, .privateInput]

def corpus : List Cmd := Id.run do
  let mut xs := atoms.map Cmd.emit
  for c in atoms do
    for t in atoms do
      for f in atoms do
        xs := xs ++ [.emit (.choose c t f)]
  for a in atoms do
    for b in atoms do
      xs := xs ++ [.guarded a (.emit b),
                  .guarded a (.guarded b (.emit (.lit true))),
                  .seq (.emit a) (.emit b)]
  return xs ++ [.skip, .guarded .privateInput .skip,
                .seq (.guarded .privateInput .skip) (.emit .publicInput)]

end PublicLog

def main : IO Unit := do
  for c in PublicLog.corpus do
    let verdict := if PublicLog.safe true c then "accept" else "reject"
    IO.println (verdict ++ "\t" ++ PublicLog.cmdText c)
