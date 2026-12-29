import ShortCircuit

/-! A fail-closed structural validator over the projected production SSA.
The Rust adapter supplies actual IDs, instructions and terminators; it does
not supply a normalized region or decide whether lowering is correct. -/

namespace Pleris

deriving instance DecidableEq for NumExpr
deriving instance DecidableEq for Atom
deriving instance DecidableEq for Region

namespace Certificate

structure Params where
  flag : Nat
  x : Nat
  y : Nat

-- A continuation preserves the instruction order of each actual SSA region.
-- The only supported terminator (including a nested region's yield) is ret.
inductive Code where
  | ret (id : Nat)
  | intConst (dst : Nat) (n : Int) (next : Code)
  | boolConst (dst : Nat) (b : Bool) (next : Code)
  | add (dst lhs rhs : Nat) (next : Code)
  | gt (dst lhs rhs : Nat) (next : Code)
  | branch (dst cond : Nat) (yes no next : Code)

inductive Value where
  | num (e : NumExpr)
  | logic (r : Region)

abbrev Stack := List (Nat × Value)
abbrev Seen := List Nat

-- Only external parameters can be reused. All instructions must be
-- consumed exactly once, in reverse postorder, in their own region.
-- A parameter read has no instruction; taking it leaves the stack alone.
def take (p : Params) (id : Nat) (stk : Stack) : Option (Value × Stack) :=
  match stk with
  | (dst, v) :: rest =>
      if id == dst then some (v, rest)
      else if id == p.flag then some (.logic (.leaf .flag), stk)
      else if id == p.x then some (.num .x, stk)
      else if id == p.y then some (.num .y, stk)
      else none
  | [] =>
      if id == p.flag then some (.logic (.leaf .flag), [])
      else if id == p.x then some (.num .x, [])
      else if id == p.y then some (.num .y, [])
      else none

def takeNum (p : Params) (id : Nat) (stk : Stack) : Option (NumExpr × Stack) := do
  let (v, rest) ← take p id stk
  match v with
  | .num e => some (e, rest)
  | .logic _ => none

def takeLogic (p : Params) (id : Nat) (stk : Stack) : Option (Region × Stack) := do
  let (v, rest) ← take p id stk
  match v with
  | .logic r => some (r, rest)
  | .num _ => none

def reserve (id : Nat) (seen : Seen) : Option Seen :=
  if seen.contains id then none else some (id :: seen)

-- Structural recursion on the actual code, not on the expected source.
-- Branch arms cannot see a computed value from their parent or sibling.
-- This deliberately refuses common subexpression sharing/captures;
-- they require a richer certificate, not an unchecked shortcut.
def normalize (p : Params) (code : Code) (stk : Stack) (seen : Seen) :
    Option (Value × Seen) :=
  match code with
  | .ret id => do
      let (v, rest) ← take p id stk
      if rest.isEmpty then some (v, seen) else none
  | .intConst dst n next => do
      let seen ← reserve dst seen
      let _ ← checked n
      normalize p next ((dst, .num (.lit n)) :: stk) seen
  | .boolConst dst b next => do
      let seen ← reserve dst seen
      normalize p next ((dst, .logic (.leaf (.lit b))) :: stk) seen
  | .add dst lhs rhs next => do
      let seen ← reserve dst seen
      let (r, stk) ← takeNum p rhs stk
      let (l, stk) ← takeNum p lhs stk
      normalize p next ((dst, .num (.add l r)) :: stk) seen
  | .gt dst lhs rhs next => do
      let seen ← reserve dst seen
      let (r, stk) ← takeNum p rhs stk
      let (l, stk) ← takeNum p lhs stk
      normalize p next ((dst, .logic (.leaf (.gt l r))) :: stk) seen
  | .branch dst cond yes no next => do
      let seen ← reserve dst seen
      let (c, stk) ← takeLogic p cond stk
      let (t, seen) ← normalize p yes [] seen
      let (f, seen) ← normalize p no [] seen
      match t, f with
      | .logic t, .logic f =>
          normalize p next ((dst, .logic (.branch c t f)) :: stk) seen
      | _, _ => none
termination_by structural code

def project (p : Params) (code : Code) : Option Region := do
  let seen ← reserve p.x [p.flag]
  let seen ← reserve p.y seen
  let (v, _) ← normalize p code [] seen
  match v with
  | .logic r => some r
  | .num _ => none

-- Canonical, conservative translation validation. The equality check
-- compares normalized actual instructions against the proved lowering;
-- it cannot be satisfied by returning the source's expected result.
def validate (p : Params) (e : Expr) (code : Code) : Bool :=
  match project p code with
  | none => false
  | some r => decide (r = lower e)

theorem accepted (p : Params) (e : Expr) (code : Code)
    (h : validate p e code = true) : project p code = some (lower e) := by
  unfold validate at h
  cases hp : project p code with
  | none =>
    rw [hp] at h
    cases h
  | some r =>
    rw [hp] at h
    have hr : r = lower e := of_decide_eq_true h
    first
    | exact congrArg some hr
    | exact hp.trans (congrArg some hr)

-- The outer Option distinguishes an unsupported/malformed projection from
-- a modeled trap, which is the inner none. No bounded environment corpus
-- appears in these theorem statements.
theorem resultSound (p : Params) (e : Expr) (code : Code)
    (h : validate p e code = true) (ρ : Env) :
    (project p code).map (run ρ) = some (eval ρ e) := by
  rw [accepted p e code h]
  change some (run ρ (lower e)) = some (eval ρ e)
  rw [preserves]

theorem visitsSound (p : Params) (e : Expr) (code : Code)
    (h : validate p e code = true) (ρ : Env) :
    (project p code).map (executed ρ) = some (visits ρ e) := by
  rw [accepted p e code h]
  change some (executed ρ (lower e)) = some (visits ρ e)
  rw [preservesVisits]

end Certificate
end Pleris
