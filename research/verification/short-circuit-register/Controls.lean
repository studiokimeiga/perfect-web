import RegisterExecution

namespace Pleris.Certificate.Register

def ids : Params := ⟨0, 1, 2⟩
def input : Env := ⟨true, 4, 2⟩

-- The register interpreter permits a reused, non-top computed value.
-- The linear certificate must still refuse these more general programs.
def reuse : Code :=
  .intConst 3 4 (.intConst 4 1 (.add 5 3 3 (.gt 6 5 4 (.ret 6))))
example : execute ids input reuse = some (.bool true) := by decide
example : project ids reuse = none := by decide

-- A region can read a register defined in its parent, but its local
-- destination must not be visible in the parent's continuation.
def capture : Code :=
  .intConst 3 6 (.branch 5 0 (.gt 4 3 1 (.ret 4)) (.ret 0) (.ret 5))
example : execute ids input capture = some (.bool true) := by decide
example : project ids capture = none := by decide

def escaped : Code :=
  .branch 5 0 (.boolConst 3 true (.ret 3)) (.ret 0) (.ret 3)
example : execute ids input escaped = none := by decide

-- Eagerness: even a discarded arithmetic result traps on overflow.
def deadTrap : Code :=
  .intConst 3 1 (.add 4 1 3 (.ret 0))
example : execute ids edge deadTrap = none := by decide

-- But an unselected region is not executed; the identical addition is safe
-- when placed behind a false short-circuiting guard.
def guarded : Code :=
  .branch 7 0 (.intConst 3 1 (.add 4 1 3 (.gt 5 4 2 (.ret 5))))
    (.boolConst 6 false (.ret 6)) (.ret 7)
example : execute ids edge guarded = some (.bool false) := by decide
example : execute ids {edge with flag := true} guarded = none := by decide
example : validate ids (.both flag (.atom (.gt (.add .x (.lit 1)) .y))) guarded = true := by decide

end Pleris.Certificate.Register
