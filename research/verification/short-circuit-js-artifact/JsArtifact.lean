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

abbrev Bytes := List Nat

def unprefix (pre text : Bytes) : Option Bytes :=
  if text.take pre.length == pre then some (text.drop pre.length) else none

def unsuffix (suffix text : Bytes) : Option Bytes :=
  (unprefix suffix.reverse text.reverse).map List.reverse

-- Structural splitting retains the empty final line. All tokens are bytes,
-- so kernel reduction does not depend on native String operations.
def splitByte (sep : Nat) : Bytes → List Bytes
  | [] => [[]]
  | c :: cs =>
    match splitByte sep cs with
    | [] => [[c]]
    | x :: xs => if c == sep then [] :: x :: xs else (c :: x) :: xs

def trimIndent (line : Bytes) : Bytes :=
  line.dropWhile (fun c => c == 32)

def words (line : Bytes) : List Bytes :=
  splitByte 32 (trimIndent line)

def digitsAux : Bytes → Nat → Option Nat
  | [], n => some n
  | c :: cs, n =>
    if c ≥ 48 && c ≤ 57 then digitsAux cs (n * 10 + (c - 48)) else none

def digits (raw : Bytes) : Option Nat :=
  match raw with
  | [] => none
  | 48 :: _ :: _ => none
  | _ => digitsAux raw 0

def reg (token : Bytes) : Option Nat := do
  let raw ← unprefix [118] token
  let n ← digits raw
  if n ≤ 4294967295 then some n else none

def regEnd (token : Bytes) : Option Nat := do
  reg (← unsuffix [59] token)

def intLiteral (token : Bytes) : Option Int := do
  let (big, raw) :=
    match unsuffix [110] token with
    | some stripped => (true, stripped)
    | none => (false, token)
  let (neg, rawDigits) :=
    match unprefix [45] raw with
    | some stripped => (true, stripped)
    | none => (false, raw)
  let n ← digits rawDigits
  let z : Int := if neg then -(Int.ofNat n) else Int.ofNat n
  if neg && n == 0 then none
  else if big != decide (n > 9007199254740992) then none
  else checked z

-- Exact trap, big and add helpers emitted by js_pure.rs.
def helperPrelude : Bytes := [
  102, 117, 110, 99, 116, 105, 111, 110, 32, 116, 114, 97, 112, 40, 119, 104, 97, 116, 41, 32, 123, 10, 32, 32,
  116, 104, 114, 111, 119, 32, 110, 101, 119, 32, 69, 114, 114, 111, 114, 40, 34, 116, 114, 97, 112, 58, 32, 34,
  32, 43, 32, 119, 104, 97, 116, 41, 59, 10, 125, 10, 10, 47, 47, 32, 65, 110, 32, 73, 110, 116, 32, 105,
  115, 32, 97, 32, 110, 117, 109, 98, 101, 114, 32, 119, 105, 116, 104, 105, 110, 32, 50, 94, 53, 51, 32, 111,
  102, 32, 122, 101, 114, 111, 32, 97, 110, 100, 32, 97, 32, 66, 105, 103, 73, 110, 116, 32, 112, 97, 115, 116,
  32, 105, 116, 44, 32, 54, 52, 32, 98, 105, 116, 115, 10, 47, 47, 32, 97, 116, 32, 109, 111, 115, 116, 32,
  40, 65, 68, 82, 45, 48, 48, 51, 57, 44, 32, 65, 68, 82, 45, 48, 52, 51, 51, 41, 58, 32, 111, 110,
  101, 32, 102, 111, 114, 109, 32, 102, 111, 114, 32, 101, 97, 99, 104, 32, 118, 97, 108, 117, 101, 44, 32, 115,
  111, 32, 116, 104, 97, 116, 32, 116, 119, 111, 10, 47, 47, 32, 101, 113, 117, 97, 108, 32, 111, 110, 101, 115,
  32, 97, 114, 101, 32, 96, 61, 61, 61, 96, 44, 32, 97, 110, 100, 32, 116, 104, 101, 32, 102, 111, 114, 109,
  32, 74, 83, 79, 78, 32, 103, 105, 118, 101, 115, 32, 101, 97, 99, 104, 32, 73, 110, 116, 32, 105, 116, 32,
  99, 97, 114, 114, 105, 101, 115, 46, 32, 65, 10, 47, 47, 32, 114, 101, 115, 117, 108, 116, 32, 54, 52, 32,
  98, 105, 116, 115, 32, 100, 111, 32, 110, 111, 116, 32, 104, 111, 108, 100, 32, 116, 114, 97, 112, 115, 58, 32,
  111, 110, 101, 32, 116, 104, 101, 121, 32, 119, 114, 97, 112, 32, 105, 115, 32, 110, 111, 116, 32, 105, 116, 115,
  101, 108, 102, 46, 10, 102, 117, 110, 99, 116, 105, 111, 110, 32, 98, 105, 103, 40, 118, 41, 32, 123, 10, 32,
  32, 105, 102, 32, 40, 66, 105, 103, 73, 110, 116, 46, 97, 115, 73, 110, 116, 78, 40, 54, 52, 44, 32, 118,
  41, 32, 33, 61, 61, 32, 118, 41, 32, 116, 114, 97, 112, 40, 34, 73, 110, 116, 32, 111, 118, 101, 114, 102,
  108, 111, 119, 34, 41, 59, 10, 32, 32, 114, 101, 116, 117, 114, 110, 32, 118, 32, 62, 61, 32, 45, 57, 48,
  48, 55, 49, 57, 57, 50, 53, 52, 55, 52, 48, 57, 57, 50, 110, 32, 38, 38, 32, 118, 32, 60, 61, 32,
  57, 48, 48, 55, 49, 57, 57, 50, 53, 52, 55, 52, 48, 57, 57, 50, 110, 32, 63, 32, 78, 117, 109, 98,
  101, 114, 40, 118, 41, 32, 58, 32, 118, 59, 10, 125, 10, 10, 47, 47, 32, 84, 119, 111, 32, 110, 117, 109,
  98, 101, 114, 115, 39, 32, 115, 117, 109, 44, 32, 100, 105, 102, 102, 101, 114, 101, 110, 99, 101, 32, 111, 114,
  32, 112, 114, 111, 100, 117, 99, 116, 32, 105, 115, 32, 101, 120, 97, 99, 116, 32, 119, 104, 101, 114, 101, 32,
  105, 116, 32, 105, 115, 32, 97, 32, 115, 97, 102, 101, 10, 47, 47, 32, 105, 110, 116, 101, 103, 101, 114, 44,
  32, 116, 104, 101, 32, 110, 101, 97, 114, 101, 115, 116, 32, 100, 111, 117, 98, 108, 101, 32, 116, 111, 32, 111,
  110, 101, 32, 112, 97, 115, 116, 32, 50, 94, 53, 51, 32, 45, 32, 49, 32, 98, 101, 105, 110, 103, 32, 97,
  116, 32, 108, 101, 97, 115, 116, 32, 50, 94, 53, 51, 59, 10, 47, 47, 32, 112, 97, 115, 116, 32, 116, 104,
  97, 116, 32, 105, 116, 32, 105, 115, 32, 109, 97, 100, 101, 32, 97, 103, 97, 105, 110, 32, 97, 115, 32, 97,
  32, 66, 105, 103, 73, 110, 116, 46, 10, 102, 117, 110, 99, 116, 105, 111, 110, 32, 97, 100, 100, 40, 97, 44,
  32, 98, 41, 32, 123, 10, 32, 32, 105, 102, 32, 40, 116, 121, 112, 101, 111, 102, 32, 97, 32, 61, 61, 61,
  32, 34, 110, 117, 109, 98, 101, 114, 34, 32, 38, 38, 32, 116, 121, 112, 101, 111, 102, 32, 98, 32, 61, 61,
  61, 32, 34, 110, 117, 109, 98, 101, 114, 34, 41, 32, 123, 10, 32, 32, 32, 32, 99, 111, 110, 115, 116, 32,
  114, 32, 61, 32, 97, 32, 43, 32, 98, 59, 10, 32, 32, 32, 32, 105, 102, 32, 40, 114, 32, 62, 61, 32,
  45, 57, 48, 48, 55, 49, 57, 57, 50, 53, 52, 55, 52, 48, 57, 57, 49, 32, 38, 38, 32, 114, 32, 60,
  61, 32, 57, 48, 48, 55, 49, 57, 57, 50, 53, 52, 55, 52, 48, 57, 57, 49, 41, 32, 114, 101, 116, 117,
  114, 110, 32, 114, 59, 10, 32, 32, 125, 10, 32, 32, 114, 101, 116, 117, 114, 110, 32, 98, 105, 103, 40, 66,
  105, 103, 73, 110, 116, 40, 97, 41, 32, 43, 32, 66, 105, 103, 73, 110, 116, 40, 98, 41, 41, 59, 10, 125,
  10, 10
]

inductive Finish where
  | root
  | arm (dst : Nat)

-- Parse the exact emitted statement order. For a region, a single
-- assignment to the owning branch's result ID closes the region. The
-- enclosing parser checks its else/close delimiter before continuing.
-- Fuel is a line count bound; no external parser or code generator is used.
def sequence : Nat → Finish → List Bytes → Option (Code × List Bytes × Bool)
  | 0, _, _ => none
  | _, _, [] => none
  | fuel + 1, finish, line :: tail => do
    match words line with
    | [[114, 101, 116, 117, 114, 110], token] =>
      match finish with
      | .root => pure (.ret (← regEnd token), tail, false)
      | .arm _ => none
    | [[99, 111, 110, 115, 116], dst, [61], token] =>
      let dst ← reg dst
      let value ← unsuffix [59] token
      let (next, rest, adds) ← sequence fuel finish tail
      if value == [116, 114, 117, 101] then pure (.boolConst dst true next, rest, adds)
      else if value == [102, 97, 108, 115, 101] then pure (.boolConst dst false next, rest, adds)
      else pure (.intConst dst (← intLiteral value) next, rest, adds)
    | [[99, 111, 110, 115, 116], dst, [61], lhs, [62], rhs] =>
      let dst ← reg dst
      let l ← reg lhs
      let r ← regEnd rhs
      let (next, rest, adds) ← sequence fuel finish tail
      pure (.gt dst l r next, rest, adds)
    | [[99, 111, 110, 115, 116], dst, [61], lhs, rhs] =>
      let dst ← reg dst
      let l ← reg (← unsuffix [44] (← unprefix [97, 100, 100, 40] lhs))
      let r ← reg (← unsuffix [41, 59] rhs)
      let (next, rest, _) ← sequence fuel finish tail
      pure (.add dst l r next, rest, true)
    | [[108, 101, 116], dst] =>
      let dst ← regEnd dst
      let ifLine :: afterIf := tail | none
      let [[105, 102], cond, [123]] := words ifLine | none
      let cond ← reg (← unsuffix [41] (← unprefix [40] cond))
      let (yes, afterYes, addYes) ← sequence fuel (.arm dst) afterIf
      let elseLine :: afterElse := afterYes | none
      if trimIndent elseLine != [125, 32, 101, 108, 115, 101, 32, 123] then none else do
        let (no, afterNo, addNo) ← sequence fuel (.arm dst) afterElse
        let close :: afterClose := afterNo | none
        if trimIndent close != [125] then none else do
          let (next, rest, addNext) ← sequence fuel finish afterClose
          pure (.branch dst cond yes no next, rest, addYes || addNo || addNext)
    | [dst, [61], token] =>
      match finish with
      | .root => none
      | .arm target =>
        let d ← reg dst
        if d != target then none
        else pure (.ret (← regEnd token), tail, false)
    | _ => none
termination_by structural fuel _ _ => fuel

def decode (component text : Bytes) : Option (Params × Code) := do
  let body ← unprefix ([47, 47, 32, 71, 101, 110, 101, 114, 97, 116, 101, 100, 32, 98, 121, 32, 112, 119, 58, 32, 112, 117, 114, 101, 32, 99, 111, 109, 112, 117, 116, 97, 116, 105, 111, 110, 32, 96] ++ component ++
    [96, 32, 40, 65, 68, 82, 45, 48, 48, 52, 52, 41, 46, 32, 68, 111, 32, 110, 111, 116, 32, 101, 100, 105, 116, 46, 10, 10]) text
  let (helper, body) := match unprefix helperPrelude body with
    | some after => (true, after)
    | none => (false, body)
  let declaration :: lines := splitByte 10 body | none
  let args ← unsuffix [41, 32, 123] (← unprefix [101, 120, 112, 111, 114, 116, 32, 102, 117, 110, 99, 116, 105, 111, 110, 32, 114, 117, 110, 40] declaration)
  let [a, bRaw, cRaw] := splitByte 44 args | none
  let b ← unprefix [32] bRaw
  let c ← unprefix [32] cRaw
  let p : Params := ⟨(← reg a), (← reg b), (← reg c)⟩
  let (code, rest, adds) ← sequence (lines.length + 1) .root lines
  if rest == [[125], []] && helper == adds then pure (p, code) else none

def matchesArtifact (component text : Bytes) (p : Params) (code : Code) : Bool :=
  match decode component text with
  | none => false
  | some pair => decide (pair = (p, code))

theorem matched (component text : Bytes) (p : Params) (code : Code)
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
def decodedExecution (component text : Bytes) (ρ : Env) :
    Option (Option Raw.Concrete) :=
  (decode component text).map (fun (p, code) => Register.execute p ρ code)

theorem artifactSound (component text : Bytes) (p : Params) (e : Expr)
    (code : Code) (ρ : Env)
    (h : matchesArtifact component text p code = true) (hv : validate p e code = true) :
    decodedExecution component text ρ = some ((eval ρ e).map Raw.Concrete.bool) := by
  unfold decodedExecution
  rw [matched component text p code h]
  change some (Register.execute p ρ code) = _
  rw [Register.admittedRegisterExecution p e code ρ hv]

end Pleris.Certificate.JsArtifact
