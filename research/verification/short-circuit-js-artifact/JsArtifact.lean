import RegisterExecution

/-! A deliberately closed decoder of the actual generated ES module text.
    The arithmetic prelude is pinned byte-for-byte; no arbitrary JS,
    declarations, imports, dynamic calls or trailing text are admitted.
    The decoded semantics is the independently defined register semantics.
    This is translation validation of the artifact, NOT a formal semantics
    of the JavaScript engine or a proof of its numeric implementation. -/
namespace Pleris.Certificate.JsArtifact

deriving instance DecidableEq for Params
deriving instance DecidableEq for Code

def unprefix (pre text : String) : Option String :=
  let chars := text.toList
  if chars.take pre.length == pre.toList then
    some (String.ofList (chars.drop pre.length))
  else none

def unsuffix (suffix text : String) : Option String :=
  let chars := text.toList.reverse
  if chars.take suffix.length == suffix.toList.reverse then
    some (String.ofList (chars.drop suffix.length).reverse)
  else none

def words (line : String) : List String :=
  (String.ofList (line.toList.dropWhile (fun c => c == ' '))).splitOn " "

def trimIndent (line : String) : String :=
  String.ofList (line.toList.dropWhile (fun c => c == ' '))

def reg (token : String) : Option Nat := do
  let digits ← unprefix "v" token
  let n ← digits.toNat?
  if toString n == digits && decide (n ≤ 4294967295) then some n else none

def regEnd (token : String) : Option Nat := do
  reg (← unsuffix ";" token)

def intLiteral (token : String) : Option Int := do
  let (big, raw) :=
    match unsuffix "n" token with
    | some stripped => (true, stripped)
    | none => (false, token)
  let (neg, digits) :=
    match unprefix "-" raw with
    | some stripped => (true, stripped)
    | none => (false, raw)
  let n ← digits.toNat?
  let z : Int := if neg then -(Int.ofNat n) else Int.ofNat n
  if toString z != raw then none
  else if big != decide (n > 9007199254740992) then none
  else checked z

def helperPrelude : String := "function trap(what) {\n  throw new Error(\"trap: \" + what);\n}\n\n// An Int is a number within 2^53 of zero and a BigInt past it, 64 bits\n// at most (ADR-0039, ADR-0433): one form for each value, so that two\n// equal ones are `===`, and the form JSON gives each Int it carries. A\n// result 64 bits do not hold traps: one they wrap is not itself.\nfunction big(v) {\n  if (BigInt.asIntN(64, v) !== v) trap(\"Int overflow\");\n  return v >= -9007199254740992n && v <= 9007199254740992n ? Number(v) : v;\n}\n\n// Two numbers' sum, difference or product is exact where it is a safe\n// integer, the nearest double to one past 2^53 - 1 being at least 2^53;\n// past that it is made again as a BigInt.\nfunction add(a, b) {\n  if (typeof a === \"number\" && typeof b === \"number\") {\n    const r = a + b;\n    if (r >= -9007199254740991 && r <= 9007199254740991) return r;\n  }\n  return big(BigInt(a) + BigInt(b));\n}\n\n"

inductive Finish where
  | root
  | arm (dst : Nat)

-- Parse the exact emitted statement order. For a region, a single
-- assignment to the owning branch's result ID closes the region. The
-- enclosing parser checks its else/close delimiter before continuing.
-- Fuel is a line count bound; no external parser or code generator is used.
def sequence : Nat → Finish → List String → Option (Code × List String × Bool)
  | 0, _, _ => none
  | _, _, [] => none
  | fuel + 1, finish, line :: tail => do
    match words line with
    | ["return", token] =>
      match finish with
      | .root => pure (.ret (← regEnd token), tail, false)
      | .arm _ => none
    | ["const", dst, "=", token] =>
      let dst ← reg dst
      let value ← unsuffix ";" token
      let (next, rest, adds) ← sequence fuel finish tail
      if value == "true" then pure (.boolConst dst true next, rest, adds)
      else if value == "false" then pure (.boolConst dst false next, rest, adds)
      else pure (.intConst dst (← intLiteral value) next, rest, adds)
    | ["const", dst, "=", lhs, ">", rhs] =>
      let dst ← reg dst
      let l ← reg lhs
      let r ← regEnd rhs
      let (next, rest, adds) ← sequence fuel finish tail
      pure (.gt dst l r next, rest, adds)
    | ["const", dst, "=", lhs, rhs] =>
      let dst ← reg dst
      let l ← reg (← unsuffix "," (← unprefix "add(" lhs))
      let r ← reg (← unsuffix ");" rhs)
      let (next, rest, _) ← sequence fuel finish tail
      pure (.add dst l r next, rest, true)
    | ["let", dst] =>
      let dst ← regEnd dst
      let ifLine :: afterIf := tail | none
      let ["if", cond, "{"] := words ifLine | none
      let cond ← reg (← unsuffix ")" (← unprefix "(" cond))
      let (yes, afterYes, addYes) ← sequence fuel (.arm dst) afterIf
      let elseLine :: afterElse := afterYes | none
      if trimIndent elseLine != "} else {" then none else do
        let (no, afterNo, addNo) ← sequence fuel (.arm dst) afterElse
        let close :: afterClose := afterNo | none
        if trimIndent close != "}" then none else do
          let (next, rest, addNext) ← sequence fuel finish afterClose
          pure (.branch dst cond yes no next, rest, addYes || addNo || addNext)
    | [dst, "=", token] =>
      match finish with
      | .root => none
      | .arm target =>
        let d ← reg dst
        if d != target then none
        else pure (.ret (← regEnd token), tail, false)
    | _ => none
termination_by structural fuel _ _ => fuel

def decode (component text : String) : Option (Params × Code) := do
  let body ← unprefix ("// Generated by pw: pure computation `" ++ component ++
    "` (ADR-0044). Do not edit.\n\n") text
  let (helper, body) := match unprefix helperPrelude body with
    | some after => (true, after)
    | none => (false, body)
  let declaration :: lines := body.splitOn "\n" | none
  let args ← unsuffix ") {" (← unprefix "export function run(" declaration)
  let [a, b, c] := args.splitOn ", " | none
  let p : Params := ⟨(← reg a), (← reg b), (← reg c)⟩
  let (code, rest, adds) ← sequence (lines.length + 1) .root lines
  if rest == ["}", ""] && helper == adds then pure (p, code) else none

def matchesArtifact (component text : String) (p : Params) (code : Code) : Bool :=
  match decode component text with
  | none => false
  | some pair => decide (pair = (p, code))

theorem matched (component text : String) (p : Params) (code : Code)
    (h : matchesArtifact component text p code = true) :
    decode component text = some (p, code) := by
  unfold matchesArtifact at h
  cases hd : decode component text with
  | none => rw [hd] at h; cases h
  | some pair =>
    rw [hd] at h
    have heq : pair = (p, code) := of_decide_eq_true h
    first | exact congrArg some heq | exact hd.trans (congrArg some heq)

-- The outer option is a decoder refusal, the inner option is a modeled
-- runtime trap. The proof quantifies over all source model inputs.
def decodedExecution (component text : String) (ρ : Env) :
    Option (Option Raw.Concrete) :=
  (decode component text).map (fun (p, code) => Register.execute p ρ code)

theorem artifactSound (component text : String) (p : Params) (e : Expr)
    (code : Code) (ρ : Env)
    (h : matchesArtifact component text p code = true) (hv : validate p e code = true) :
    decodedExecution component text ρ = some ((eval ρ e).map Raw.Concrete.bool) := by
  unfold decodedExecution
  rw [matched component text p code h]
  change some (Register.execute p ρ code) = _
  rw [Register.admittedRegisterExecution p e code ρ hv]

end Pleris.Certificate.JsArtifact
