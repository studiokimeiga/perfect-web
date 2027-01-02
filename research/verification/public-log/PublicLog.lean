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

-- Eliminate conjunctions of Booleans by computation, rather than
-- rewriting propositions via extensionality.
theorem andLeft (a b : Bool) (h : (a && b) = true) : a = true := by
  cases a with
  | false => cases h
  | true => rfl

theorem andRight (a b : Bool) (h : (a && b) = true) : b = true := by
  cases a with
  | false => cases h
  | true => exact h

theorem publicValue (p s₁ s₂ : Bool) (e : Expr)
    (h : isPublic e = true) : eval p s₁ e = eval p s₂ e := by
  induction e with
  | lit b => rfl
  | publicInput => rfl
  | privateInput => cases h
  | choose c t f ihc iht ihf =>
    have hc := andLeft (isPublic c) (isPublic t && isPublic f) h
    have htf := andRight (isPublic c) (isPublic t && isPublic f) h
    have ht := andLeft (isPublic t) (isPublic f) htf
    have hf := andRight (isPublic t) (isPublic f) htf
    change (if eval p s₁ c then eval p s₁ t else eval p s₁ f) =
      (if eval p s₂ c then eval p s₂ t else eval p s₂ f)
    rw [ihc hc, iht ht, ihf hf]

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
  | emit e => cases h
  | guarded e body ih =>
    have hb : safe false body = true := h
    change (if eval p s e then observe p s body else []) = []
    rw [ih hb]
    cases eval p s e <;> rfl
  | seq l r ihl ihr =>
    have hl := andLeft (safe false l) (safe false r) h
    have hr := andRight (safe false l) (safe false r) h
    change observe p s l ++ observe p s r = []
    rw [ihl hl, ihr hr] <;> rfl

-- Two runs agree on the public input but may have arbitrary private inputs.
-- Equality of lists covers the contents, order and number of log records.
theorem noninterference (p s₁ s₂ : Bool) (c : Cmd)
    (h : safe true c = true) : observe p s₁ c = observe p s₂ c := by
  induction c with
  | skip => rfl
  | emit e =>
    have he : isPublic e = true := h
    change [eval p s₁ e] = [eval p s₂ e]
    rw [publicValue p s₁ s₂ e he]
  | guarded e body ih =>
    change safe (isPublic e) body = true at h
    cases he : isPublic e with
    | false =>
      have hb : safe false body = true := by
        exact Eq.mp (congrArg (fun b => safe b body = true) he) h
      change (if eval p s₁ e then observe p s₁ body else []) =
        (if eval p s₂ e then observe p s₂ body else [])
      rw [quiet p s₁ body hb, quiet p s₂ body hb]
      cases eval p s₁ e <;> cases eval p s₂ e <;> rfl
    | true =>
      have hb : safe true body = true := by
        exact Eq.mp (congrArg (fun b => safe b body = true) he) h
      change (if eval p s₁ e then observe p s₁ body else []) =
        (if eval p s₂ e then observe p s₂ body else [])
      rw [publicValue p s₁ s₂ e he, ih hb]
  | seq l r ihl ihr =>
    have hl := andLeft (safe true l) (safe true r) h
    have hr := andRight (safe true l) (safe true r) h
    change observe p s₁ l ++ observe p s₁ r = observe p s₂ l ++ observe p s₂ r
    rw [ihl hl, ihr hr]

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
