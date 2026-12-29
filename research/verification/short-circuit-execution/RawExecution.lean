import Certificate

/-! Executable, eager, concrete semantics of the admitted linear SSA fragment.
No source expression, symbolic stack, or normalization is consulted by exec.
Computed registers are consumed in the fragment's stack order; parameters
may be read repeatedly. This is not an interpreter for arbitrary Pleris IR. -/
namespace Pleris.Certificate.Raw

inductive Concrete where
  | int (n : Int)
  | bool (b : Bool)
  deriving DecidableEq, Repr

abbrev Registers := List (Nat × Concrete)

def param (p : Params) (ρ : Env) (id : Nat) : Option Concrete :=
  if id == p.flag then some (.bool ρ.flag)
  else if id == p.x then (checked ρ.x).map .int
  else if id == p.y then (checked ρ.y).map .int
  else none

def read (p : Params) (ρ : Env) (id : Nat) (s : Registers) :
    Option (Concrete × Registers) :=
  match s with
  | (dst, v) :: rest =>
    if id == dst then some (v, rest)
    else (param p ρ id).map (fun v => (v, s))
  | [] => (param p ρ id).map (fun v => (v, []))

def readOpt (p : Params) (ρ : Env) (id : Nat) (s : Option Registers) :
    Option (Concrete × Registers) :=
  s.bind (read p ρ id)

def readInt (p : Params) (ρ : Env) (id : Nat) (s : Option Registers) :
    Option (Int × Registers) := do
  let (v, rest) ← readOpt p ρ id s
  match v with
  | .int n => some (n, rest)
  | .bool _ => none

def readBool (p : Params) (ρ : Env) (id : Nat) (s : Option Registers) :
    Option (Bool × Registers) := do
  let (v, rest) ← readOpt p ρ id s
  match v with
  | .bool b => some (b, rest)
  | .int _ => none

def push (dst : Nat) (v : Option Concrete) (s : Option Registers) :
    Option Registers := do
  let v ← v
  let s ← s
  pure ((dst, v) :: s)

def addOp (l r : Int) : Option Concrete := (checked (l + r)).map .int
def gtOp (l r : Int) : Option Concrete := some (.bool (decide (l > r)))

def binary (p : Params) (ρ : Env) (dst lhs rhs : Nat)
    (op : Int → Int → Option Concrete) (s : Option Registers) :
    Option Registers := do
  let (r, s) ← readInt p ρ rhs s
  let (l, s) ← readInt p ρ lhs (some s)
  push dst (op l r) (some s)

def branchStep (p : Params) (ρ : Env) (dst cond : Nat)
    (yes no : Unit → Option Concrete) (s : Option Registers) : Option Registers := do
  let (b, s) ← readBool p ρ cond s
  let v ← if b then yes () else no ()
  match v with
  | .bool b => some ((dst, .bool b) :: s)
  | .int _ => none

-- Failure is propagated eagerly by each instruction. A branch invokes only
-- its selected arm, in an empty local register frame. No symbolic terms
-- or answers are stored by the interpreter.
def exec (p : Params) (ρ : Env) (code : Code) (s : Option Registers) :
    Option Concrete :=
  match code with
  | .ret id => do
    let (v, rest) ← readOpt p ρ id s
    if rest.isEmpty then some v else none
  | .intConst dst n next =>
    exec p ρ next (push dst ((checked n).map .int) s)
  | .boolConst dst b next =>
    exec p ρ next (push dst (some (.bool b)) s)
  | .add dst lhs rhs next =>
    exec p ρ next (binary p ρ dst lhs rhs addOp s)
  | .gt dst lhs rhs next =>
    exec p ρ next (binary p ρ dst lhs rhs gtOp s)
  | .branch dst cond yes no next =>
    exec p ρ next (branchStep p ρ dst cond
      (fun () => exec p ρ yes (some []))
      (fun () => exec p ρ no (some [])) s)
termination_by structural code

def execute (p : Params) (ρ : Env) (code : Code) : Option Concrete :=
  exec p ρ code (some [])

-- Proof relation only: interpret symbolic live values and pending failures.
-- Every stack entry must be realized; a trap in any live value traps the
-- entire concrete state. No execution of Code occurs here.
def realize (ρ : Env) : Value → Option Concrete
  | .num e => (number ρ e).map .int
  | .logic r => (run ρ r).map .bool

def realizeStack (ρ : Env) : Stack → Option Registers
  | [] => some []
  | (id, v) :: rest => push id (realize ρ v) (realizeStack ρ rest)

def realizeTaken (ρ : Env) (v : Value × Stack) : Option (Concrete × Registers) := do
  let (v, stack) := v
  let value ← realize ρ v
  let regs ← realizeStack ρ stack
  pure (value, regs)

theorem realizeFlag (ρ : Env) :
    realize ρ (.logic (.leaf .flag)) = some (.bool ρ.flag) := rfl

theorem realizeX (ρ : Env) :
    realize ρ (.num .x) = (checked ρ.x).map .int := rfl

theorem realizeY (ρ : Env) :
    realize ρ (.num .y) = (checked ρ.y).map .int := rfl

theorem readCommutes (p : Params) (ρ : Env) (id : Nat) (s : Stack) :
    readOpt p ρ id (realizeStack ρ s) =
      (take p id s).bind (realizeTaken ρ) := by
  cases s with
  | nil =>
    by_cases hf : (id == p.flag) = true
    · simp [readOpt, read, param, take, realizeStack, realizeTaken, realize, run, readAtom, hf]
    · by_cases hx : (id == p.x) = true
      · cases hc : checked ρ.x <;>
          simp [readOpt, read, param, take, realizeStack, realizeTaken, realize, number, hf, hx, hc]
      · by_cases hy : (id == p.y) = true
        · cases hc : checked ρ.y <;>
            simp [readOpt, read, param, take, realizeStack, realizeTaken, realize, number, hf, hx, hy, hc]
        · simp [readOpt, read, param, take, realizeStack, hf, hx, hy]
  | cons a rest =>
    rcases a with ⟨dst, v⟩
    by_cases hd : (id == dst) = true
    · cases hv : realize ρ v <;> cases hs : realizeStack ρ rest <;>
        simp [readOpt, read, take, realizeStack, realizeTaken, push, hd, hv, hs]
    · by_cases hf : (id == p.flag) = true
      · cases hv : realize ρ v <;> cases hs : realizeStack ρ rest <;>
          simp [readOpt, read, param, take, realizeStack, realizeTaken, push, realizeFlag, hd, hf, hv, hs]
      · by_cases hx : (id == p.x) = true
        · cases hv : realize ρ v <;> cases hs : realizeStack ρ rest <;> cases hc : checked ρ.x <;>
            simp [readOpt, read, param, take, realizeStack, realizeTaken, push, realizeX, hd, hf, hx, hv, hs, hc]
        · by_cases hy : (id == p.y) = true
          · cases hv : realize ρ v <;> cases hs : realizeStack ρ rest <;> cases hc : checked ρ.y <;>
              simp [readOpt, read, param, take, realizeStack, realizeTaken, push, realizeY, hd, hf, hx, hy, hv, hs, hc]
          · cases hv : realize ρ v <;> cases hs : realizeStack ρ rest <;>
              simp [readOpt, read, param, take, realizeStack, push, hd, hf, hx, hy, hv, hs]

theorem readIntCommutes (p : Params) (ρ : Env) (id : Nat) (s rest : Stack)
    (e : NumExpr) (h : takeNum p id s = some (e, rest)) :
    readInt p ρ id (realizeStack ρ s) =
      (do let n ← number ρ e; let regs ← realizeStack ρ rest; pure (n, regs)) := by
  unfold takeNum at h
  cases ht : take p id s with
  | none => simp [ht] at h
  | some a =>
    rcases a with ⟨v, tail⟩
    cases v with
    | logic r => simp [ht] at h
    | num n =>
      simp [ht] at h
      rcases h with ⟨rfl, rfl⟩
      unfold readInt
      rw [readCommutes, ht]
      cases hn : number ρ n <;> cases hs : realizeStack ρ tail <;>
        simp [realizeTaken, realize, hn, hs]

theorem readBoolCommutes (p : Params) (ρ : Env) (id : Nat) (s rest : Stack)
    (r : Region) (h : takeLogic p id s = some (r, rest)) :
    readBool p ρ id (realizeStack ρ s) =
      (do let b ← run ρ r; let regs ← realizeStack ρ rest; pure (b, regs)) := by
  unfold takeLogic at h
  cases ht : take p id s with
  | none => simp [ht] at h
  | some a =>
    rcases a with ⟨v, tail⟩
    cases v with
    | num n => simp [ht] at h
    | logic r' =>
      simp [ht] at h
      rcases h with ⟨rfl, rfl⟩
      unfold readBool
      rw [readCommutes, ht]
      cases hb : run ρ r' <;> cases hs : realizeStack ρ tail <;>
        simp [realizeTaken, realize, hb, hs]

@[simp] theorem readIntNone (p : Params) (ρ : Env) (id : Nat) :
    readInt p ρ id none = none := rfl

theorem binaryCommutes (p : Params) (ρ : Env) (dst lhs rhs : Nat)
    (op : Int → Int → Option Concrete) (s middle rest : Stack) (l r : NumExpr)
    (hr : takeNum p rhs s = some (r, middle))
    (hl : takeNum p lhs middle = some (l, rest)) :
    binary p ρ dst lhs rhs op (realizeStack ρ s) =
      push dst (do let a ← number ρ l; let b ← number ρ r; op a b) (realizeStack ρ rest) := by
  unfold binary
  rw [readIntCommutes p ρ rhs s middle r hr]
  have hleft := readIntCommutes p ρ lhs middle rest l hl
  cases hrn : number ρ r <;> cases hm : realizeStack ρ middle <;>
    cases hln : number ρ l <;> cases hs : realizeStack ρ rest <;>
    simp_all [push]

theorem branchCommutes (p : Params) (ρ : Env) (dst cond : Nat)
    (s rest : Stack) (c t f : Region) (h : takeLogic p cond s = some (c, rest)) :
    branchStep p ρ dst cond
      (fun () => realize ρ (.logic t)) (fun () => realize ρ (.logic f))
      (realizeStack ρ s) =
    push dst (realize ρ (.logic (.branch c t f))) (realizeStack ρ rest) := by
  unfold branchStep
  rw [readBoolCommutes p ρ cond s rest c h]
  cases hc : run ρ c with
  | none => simp [push, realize, run, hc]
  | some b =>
    cases b <;> cases hs : realizeStack ρ rest <;>
      cases ht : run ρ t <;> cases hf : run ρ f <;>
      simp_all [push, realize, run]

theorem addRealize (ρ : Env) (l r : NumExpr) :
    (do let a ← number ρ l; let b ← number ρ r; addOp a b) =
      realize ρ (.num (.add l r)) := by
  cases hl : number ρ l <;> cases hr : number ρ r <;>
    simp [addOp, realize, number, hl, hr]

theorem gtRealize (ρ : Env) (l r : NumExpr) :
    (do let a ← number ρ l; let b ← number ρ r; gtOp a b) =
      realize ρ (.logic (.leaf (.gt l r))) := by
  cases hl : number ρ l <;> cases hr : number ρ r <;>
    simp [gtOp, realize, run, readAtom, hl, hr]

-- General simulation invariant, including failed live values, arbitrary
-- input environments, nested branch frames, and all admitted SSA IDs.
theorem normalizationSound (p : Params) (ρ : Env) (code : Code)
    (s : Stack) (seen : Seen) (v : Value) (after : Seen)
    (h : normalize p code s seen = some (v, after)) :
    exec p ρ code (realizeStack ρ s) = realize ρ v := by
  induction code generalizing s seen v after with
  | ret id =>
    simp only [normalize] at h
    cases ht : take p id s with
    | none => simp [ht] at h
    | some a =>
      rcases a with ⟨sv, rest⟩
      cases rest with
      | nil =>
        simp [ht] at h
        rcases h with ⟨rfl, rfl⟩
        simp only [exec]
        rw [readCommutes, ht]
        cases hv : realize ρ sv <;> simp [realizeTaken, realizeStack, hv]
      | cons x xs => simp [ht] at h
  | intConst dst n next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      cases hn : checked n with
      | none => simp [hs, hn] at h
      | some n' =>
        have step : normalize p next ((dst, .num (.lit n)) :: s) seen' = some (v, after) := by
          simpa [hs, hn] using h
        simpa [exec, realizeStack, realize, number] using ih _ _ _ _ step
  | boolConst dst b next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      have step : normalize p next ((dst, .logic (.leaf (.lit b))) :: s) seen' = some (v, after) := by
        simpa [hs] using h
      simpa [exec, realizeStack, realize, run, readAtom] using ih _ _ _ _ step
  | add dst lhs rhs next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      cases hr : takeNum p rhs s with
      | none => simp [hs, hr] at h
      | some a =>
        rcases a with ⟨r, middle⟩
        cases hl : takeNum p lhs middle with
        | none => simp [hs, hr, hl] at h
        | some b =>
          rcases b with ⟨l, rest⟩
          have step : normalize p next ((dst, .num (.add l r)) :: rest) seen' = some (v, after) := by
            simpa [hs, hr, hl] using h
          rw [exec, binaryCommutes p ρ dst lhs rhs addOp s middle rest l r hr hl, addRealize]
          exact ih _ _ _ _ step
  | gt dst lhs rhs next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      cases hr : takeNum p rhs s with
      | none => simp [hs, hr] at h
      | some a =>
        rcases a with ⟨r, middle⟩
        cases hl : takeNum p lhs middle with
        | none => simp [hs, hr, hl] at h
        | some b =>
          rcases b with ⟨l, rest⟩
          have step : normalize p next ((dst, .logic (.leaf (.gt l r))) :: rest) seen' = some (v, after) := by
            simpa [hs, hr, hl] using h
          rw [exec, binaryCommutes p ρ dst lhs rhs gtOp s middle rest l r hr hl, gtRealize]
          exact ih _ _ _ _ step
  | branch dst cond yes no next ihy ihn ihnext =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      cases hc : takeLogic p cond s with
      | none => simp [hs, hc] at h
      | some a =>
        rcases a with ⟨c, rest⟩
        cases hy : normalize p yes [] seen' with
        | none => simp [hs, hc, hy] at h
        | some b =>
          rcases b with ⟨t, seenY⟩
          cases hn : normalize p no [] seenY with
          | none => simp [hs, hc, hy, hn] at h
          | some d =>
            rcases d with ⟨f, seenN⟩
            cases t with
            | num n =>
              cases f <;> simp [hs, hc, hy, hn] at h
            | logic t =>
              cases f with
              | num n => simp [hs, hc, hy, hn] at h
              | logic f =>
                have step : normalize p next ((dst, .logic (.branch c t f)) :: rest) seenN = some (v, after) := by
                  simpa [hs, hc, hy, hn] using h
                have ey := ihy _ _ _ _ hy
                have en := ihn _ _ _ _ hn
                change exec p ρ yes (some []) = realize ρ (.logic t) at ey
                change exec p ρ no (some []) = realize ρ (.logic f) at en
                rw [exec, ey, en, branchCommutes p ρ dst cond s rest c t f hc]
                exact ihnext _ _ _ _ step

theorem projectSound (p : Params) (ρ : Env) (code : Code) (r : Region)
    (h : project p code = some r) :
    execute p ρ code = (run ρ r).map Concrete.bool := by
  unfold project at h
  cases hx : reserve p.x [p.flag] with
  | none => simp [hx] at h
  | some seen =>
    cases hy : reserve p.y seen with
    | none => simp [hx, hy] at h
    | some seen' =>
      cases hn : normalize p code [] seen' with
      | none => simp [hx, hy, hn] at h
      | some a =>
        rcases a with ⟨v, after⟩
        cases v with
        | num n => simp [hx, hy, hn] at h
        | logic r' =>
          simp [hx, hy, hn] at h
          subst r
          exact normalizationSound p ρ code [] seen' (.logic r') after hn

-- Universal across input environments, not a finite differential test.
-- This closes the semantics gap for the admitted projected fragment,
-- NOT for the Rust serialization or arbitrary production IR.
theorem admittedExecution (p : Params) (e : Expr) (code : Code) (ρ : Env)
    (h : validate p e code = true) :
    execute p ρ code = (eval ρ e).map Concrete.bool := by
  rw [projectSound p ρ code (lower e) (accepted p e code h), preserves]

end Pleris.Certificate.Raw
