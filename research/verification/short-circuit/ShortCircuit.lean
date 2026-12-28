/- ADR-0039 and ADR-0044. Only logical expressions are lowered here.
   The source and target share the meaning of arithmetic and comparison. -/
namespace Pleris

structure Env where
  flag : Bool
  x : Int
  y : Int

def checked (n : Int) : Option Int :=
  if -9223372036854775808 ≤ n ∧ n ≤ 9223372036854775807 then some n else none

inductive NumExpr where
  | x | y
  | lit (n : Int)
  | add (a b : NumExpr)

def number (ρ : Env) : NumExpr → Option Int
  | .x => checked ρ.x
  | .y => checked ρ.y
  | .lit n => checked n
  | .add a b => do
    let x ← number ρ a
    let y ← number ρ b
    checked (x + y)

inductive Atom where
  | flag
  | lit (b : Bool)
  | gt (a b : NumExpr)

def readAtom (ρ : Env) : Atom → Option Bool
  | .flag => some ρ.flag
  | .lit b => some b
  | .gt a b => do
    let x ← number ρ a
    let y ← number ρ b
    pure (decide (x > y))

inductive Expr where
  | atom (a : Atom)
  | both (l r : Expr)
  | either (l r : Expr)

-- none is precisely signed addition overflow for the generated inputs.
def eval (ρ : Env) : Expr → Option Bool
  | .atom a => readAtom ρ a
  | .both l r =>
    match eval ρ l with
    | none => none
    | some false => some false
    | some true => eval ρ r
  | .either l r =>
    match eval ρ l with
    | none => none
    | some true => some true
    | some false => eval ρ r

inductive Region where
  | leaf (a : Atom)
  | branch (cond yes no : Region)

def run (ρ : Env) : Region → Option Bool
  | .leaf a => readAtom ρ a
  | .branch c t f =>
    match run ρ c with
    | none => none
    | some true => run ρ t
    | some false => run ρ f

def lower : Expr → Region
  | .atom a => .leaf a
  | .both l r => .branch (lower l) (lower r) (.leaf (.lit false))
  | .either l r => .branch (lower l) (.leaf (.lit true)) (lower r)

theorem preserves (ρ : Env) (e : Expr) : run ρ (lower e) = eval ρ e := by
  induction e with
  | atom a => rfl
  | both l r ihl ihr =>
    rw [lower, run, eval, ihl, ihr] <;>
      cases eval ρ l with
      | none => rfl
      | some b => cases b <;> rfl
  | either l r ihl ihr =>
    rw [lower, run, eval, ihl, ihr] <;>
      cases eval ρ l with
      | none => rfl
      | some b => cases b <;> rfl

-- A narrow cost model: count each comparison or flag read as one
-- observation. Boolean constants (including synthetic branch returns)
-- cost zero. Preserve order and multiplicity, even on a trap.
def observe : Atom → List Atom
  | .lit _ => []
  | a => [a]

def visits (ρ : Env) : Expr → List Atom
  | .atom a => observe a
  | .both l r =>
    visits ρ l ++ match eval ρ l with
      | some true => visits ρ r
      | _ => []
  | .either l r =>
    visits ρ l ++ match eval ρ l with
      | some false => visits ρ r
      | _ => []

def executed (ρ : Env) : Region → List Atom
  | .leaf a => observe a
  | .branch c t f =>
    executed ρ c ++ match run ρ c with
      | none => []
      | some true => executed ρ t
      | some false => executed ρ f

theorem preservesVisits (ρ : Env) (e : Expr) :
    executed ρ (lower e) = visits ρ e := by
  induction e with
  | atom a => rfl
  | both l r ihl ihr =>
    rw [lower, executed, visits, preserves, ihl, ihr] <;>
      cases eval ρ l with
      | none => rfl
      | some b => cases b <;> rfl
  | either l r ihl ihr =>
    rw [lower, executed, visits, preserves, ihl, ihr] <;>
      cases eval ρ l with
      | none => rfl
      | some b => cases b <;> rfl

def edge : Env := ⟨false, 9223372036854775807, 0⟩
def nextGreater : Expr := .atom (.gt (.add .x (.lit 1)) .x)
def flag : Expr := .atom .flag

-- Evaluating both sides in advance loses each of these two answers.
example : eval edge (.both flag nextGreater) = some false := by decide
example : eval { edge with flag := true } (.either flag nextGreater) = some true := by decide
example : eval edge (.either flag nextGreater) = none := by decide
example : eval edge (.both nextGreater flag) = none := by decide
example : eval { edge with x := 9223372036854775806 } nextGreater = some true := by decide

-- The corpus is generated from eval alone. No IR or encoder supplies an answer.
def numText : NumExpr → String
  | .x => "x"
  | .y => "y"
  | .lit n => toString n
  | .add a b => "(" ++ numText a ++ " + " ++ numText b ++ ")"

def source : Expr → String
  | .atom .flag => "flag"
  | .atom (.lit b) => toString b
  | .atom (.gt a b) => "(" ++ numText a ++ " > " ++ numText b ++ ")"
  | .both l r => "(" ++ source l ++ " & " ++ source r ++ ")"
  | .either l r => "(" ++ source l ++ " | " ++ source r ++ ")"

def forms : List Expr := Id.run do
  let a : Expr := .atom (.gt (.add .x (.lit 1)) (.lit 0))
  let b : Expr := .atom (.gt (.add .y (.lit 1)) (.lit 0))
  let c : Expr := .atom (.gt (.add (.add .x (.lit 1)) .y) .x)
  let mut xs : List Expr := []
  for op in [Expr.both, Expr.either] do
    for lhs in [flag, a, b] do
      for rhs in [flag, a, b] do
        xs := xs ++ [op lhs rhs]
    for inner in [Expr.both, Expr.either] do
      xs := xs ++ [op flag (inner a b), op (inner flag a) b,
                   op a (inner b flag), op (inner a b) flag]
    xs := xs ++ [op flag nextGreater, op nextGreater flag, op flag c, op c flag]
  return xs

def inputs : List Env := Id.run do
  let values : List Int := [-9223372036854775808, -1, 0, 9223372036854775806, 9223372036854775807]
  let mut xs : List Env := []
  for f in [false, true] do
    for x in values do
      for y in values do
        xs := xs ++ [Env.mk f x y]
  return xs

def mark : Option Bool → String
  | some true => "T"
  | some false => "F"
  | none => "!"

end Pleris

open Pleris in
def main : IO Unit := do
  for ρ in inputs do
    IO.println s!"{ρ.flag}\t{ρ.x}\t{ρ.y}"
  for e in forms do
    let answers := String.join (inputs.map fun ρ => mark (eval ρ e))
    IO.println s!"{source e}\t{answers}"
