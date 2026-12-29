import RawExecution
namespace Pleris.Certificate.Raw

-- An executable trace observer of the same primitive instructions.
-- Distinct from source-level logical observation counts. The examples below
-- test the observer; the universal theorem proves result/trap, not this trace.
inductive Event where
  | constant (dst : Nat)
  | addition (dst : Nat)
  | comparison (dst : Nat)
  | branch (dst : Nat)
  | returned (id : Nat)
  deriving DecidableEq

def trace (p : Params) (ρ : Env) (code : Code) (s : Option Registers) :
    List Event :=
  match s with
  | none => []
  | some _ =>
    match code with
    | .ret id => [.returned id]
    | .intConst dst n next =>
      .constant dst :: trace p ρ next (push dst ((checked n).map .int) s)
    | .boolConst dst b next =>
      .constant dst :: trace p ρ next (push dst (some (.bool b)) s)
    | .add dst lhs rhs next =>
      .addition dst :: trace p ρ next (binary p ρ dst lhs rhs addOp s)
    | .gt dst lhs rhs next =>
      .comparison dst :: trace p ρ next (binary p ρ dst lhs rhs gtOp s)
    | .branch dst cond yes no next =>
      .branch dst :: (match readBool p ρ cond s with
        | none => []
        | some (b, _) =>
          (if b then trace p ρ yes (some []) else trace p ρ no (some [])) ++
          trace p ρ next (branchStep p ρ dst cond
            (fun () => exec p ρ yes (some []))
            (fun () => exec p ρ no (some [])) s))
termination_by structural code

def params : Params := ⟨0, 1, 2⟩
def risky : Code :=
  .intConst 3 1 (.add 4 1 3 (.gt 5 4 2 (.ret 5)))
def zero : Code := .boolConst 6 false (.ret 6)
def one : Code := .boolConst 6 true (.ret 6)
def andCode : Code := .branch 7 0 risky zero (.ret 7)
def orCode : Code := .branch 7 0 one risky (.ret 7)

example : execute params edge andCode = some (.bool false) := by decide
example : execute params {edge with flag := true} andCode = none := by decide
example : execute params {edge with flag := true} orCode = some (.bool true) := by decide
example : execute params edge orCode = none := by decide

example : trace params edge andCode (some []) =
    [.branch 7, .constant 6, .returned 6, .returned 7] := by decide
example : trace params {edge with flag := true} andCode (some []) =
    [.branch 7, .constant 3, .addition 4] := by decide
example : trace params {edge with flag := true} orCode (some []) =
    [.branch 7, .constant 6, .returned 6, .returned 7] := by decide
example : trace params edge orCode (some []) =
    [.branch 7, .constant 3, .addition 4] := by decide

end Pleris.Certificate.Raw
