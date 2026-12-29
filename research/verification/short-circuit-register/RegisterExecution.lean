import RawExecution

/-! Register-file semantics for the projected structured SSA instructions.
    Unlike Raw, computation retains each assigned value, reads by ID in
    any order, and enters the chosen branch with the parent's register file.
    A branch's private assignments do not escape except for its yield. -/
namespace Pleris.Certificate.Register

open Raw (Concrete)

abbrev File := Nat → Option Concrete

def put (m : File) (dst : Nat) (v : Concrete) : File :=
  fun id => if id == dst then some v else m id

def write (dst : Nat) (v : Option Concrete) (s : Option File) : Option File := do
  let m ← s
  let v ← v
  pure (put m dst v)

def asInt (v : Option Concrete) : Option Int := do
  match ← v with
  | .int n => some n
  | .bool _ => none

def asBool (v : Option Concrete) : Option Bool := do
  match ← v with
  | .bool b => some b
  | .int _ => none

def binary (dst lhs rhs : Nat) (op : Int → Int → Option Concrete)
    (s : Option File) : Option File :=
  match s with
  | none => none
  | some m => write dst (do
      let l ← asInt (m lhs)
      let r ← asInt (m rhs)
      op l r) (some m)

def branchStep (dst cond : Nat) (yes no : File → Option Concrete)
    (s : Option File) : Option File :=
  match s with
  | none => none
  | some m => write dst (do
      let b ← asBool (m cond)
      let result ← asBool (if b then yes m else no m)
      pure (.bool result)) (some m)

-- No source terms, normalizer, stack or certificate are used here.
-- Each instruction is eager and any failed read/operator traps. The only
-- branch result retained in the parent file is the selected region's yield.
def exec (code : Code) (s : Option File) : Option Concrete :=
  match code with
  | .ret id => do
    let m ← s
    m id
  | .intConst dst n next => exec next (write dst ((checked n).map .int) s)
  | .boolConst dst b next => exec next (write dst (some (.bool b)) s)
  | .add dst lhs rhs next => exec next (binary dst lhs rhs Raw.addOp s)
  | .gt dst lhs rhs next => exec next (binary dst lhs rhs Raw.gtOp s)
  | .branch dst cond yes no next =>
    exec next (branchStep dst cond
      (fun m => exec yes (some m)) (fun m => exec no (some m)) s)
termination_by structural code

def execute (p : Params) (ρ : Env) (code : Code) : Option Concrete :=
  exec code (some (Raw.param p ρ))

theorem execNone (code : Code) : exec code none = none := by
  induction code with
  | ret id => rfl
  | intConst dst n next ih => exact ih
  | boolConst dst b next ih => exact ih
  | add dst l r next ih => exact ih
  | gt dst l r next ih => exact ih
  | branch dst cond yes no next ihy ihn ih => exact ih

theorem rawPushNone (dst : Nat) (v : Option Concrete) :
    Raw.push dst v none = none := by
  cases v <;> rfl

theorem rawExecNone (p : Params) (ρ : Env) (code : Code) :
    Raw.exec p ρ code none = none := by
  induction code with
  | ret id => rfl
  | intConst dst n next ih =>
    rw [Raw.exec, rawPushNone]
    exact ih
  | boolConst dst b next ih => exact ih
  | add dst l r next ih => exact ih
  | gt dst l r next ih => exact ih
  | branch dst cond yes no next ihy ihn ih => exact ih

-- The certificate reserves each parameter and each destination globally,
-- including both nested arms. None of the freshness facts below is trusted.
def Extends (a b : Seen) : Prop := ∀ id, id ∈ a → id ∈ b

theorem extendsRefl (s : Seen) : Extends s s := fun _ h => h

theorem extendsTrans {a b c : Seen} (h₁ : Extends a b) (h₂ : Extends b c) :
    Extends a c := fun id h => h₂ id (h₁ id h)

theorem reserveFacts {dst : Nat} {seen after : Seen}
    (h : reserve dst seen = some after) :
    dst ∉ seen ∧ after = dst :: seen := by
  unfold reserve at h
  split at h
  · contradiction
  · simp_all

theorem reserveExtends {dst : Nat} {seen after : Seen}
    (h : reserve dst seen = some after) : Extends seen after := by
  rw [(reserveFacts h).2]
  intro id hi
  exact List.mem_cons_of_mem _ hi

theorem normalizeExtends (p : Params) (code : Code) (s : Stack) (seen : Seen)
    (v : Value) (after : Seen) (h : normalize p code s seen = some (v, after)) :
    Extends seen after := by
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
        exact extendsRefl _
      | cons a xs => simp [ht] at h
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
        exact extendsTrans (reserveExtends hs) (ih _ _ _ _ step)
  | boolConst dst b next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      have step : normalize p next ((dst, .logic (.leaf (.lit b))) :: s) seen' = some (v, after) := by
        simpa [hs] using h
      exact extendsTrans (reserveExtends hs) (ih _ _ _ _ step)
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
          exact extendsTrans (reserveExtends hs) (ih _ _ _ _ step)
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
          exact extendsTrans (reserveExtends hs) (ih _ _ _ _ step)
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
            | num n => cases f <;> simp [hs, hc, hy, hn] at h
            | logic t =>
              cases f with
              | num n => simp [hs, hc, hy, hn] at h
              | logic f =>
                have step : normalize p next ((dst, .logic (.branch c t f)) :: rest) seenN = some (v, after) := by
                  simpa [hs, hc, hy, hn] using h
                exact extendsTrans (reserveExtends hs)
                  (extendsTrans (ihy _ _ _ _ hy)
                    (extendsTrans (ihn _ _ _ _ hn) (ihnext _ _ _ _ step)))

def paramIds (p : Params) : List Nat := [p.flag, p.x, p.y]

-- The register map may contain any additional (dead or parent) values.
-- Only values that the certificate can consume must be related to the
-- source semantics. The seen set protects those values against overwrites.
structure Good (p : Params) (ρ : Env) (s : Stack) (seen : Seen) (m : File) : Prop where
  params : ∀ id, id ∈ paramIds p → m id = Raw.param p ρ id
  paramSeen : ∀ id, id ∈ paramIds p → id ∈ seen
  live : ∀ a, a ∈ s → m a.1 = Raw.realize ρ a.2
  liveSeen : ∀ a, a ∈ s → a.1 ∈ seen

theorem Good.restrict {p ρ s seen m} (g : Good p ρ s seen m)
    {rest : Stack} (h : ∀ a, a ∈ rest → a ∈ s) : Good p ρ rest seen m :=
  ⟨g.params, g.paramSeen, fun a ha => g.live a (h a ha), fun a ha => g.liveSeen a (h a ha)⟩

theorem Good.empty {p ρ s seen m} (g : Good p ρ s seen m) :
    Good p ρ [] seen m :=
  g.restrict (by intro a h; cases h)

theorem Good.extend {p ρ s seen m} (g : Good p ρ s seen m)
    {after : Seen} (h : Extends seen after) : Good p ρ s after m :=
  ⟨g.params, fun id hi => h id (g.paramSeen id hi), g.live,
    fun a ha => h a.1 (g.liveSeen a ha)⟩

theorem putSame (m : File) (dst : Nat) (v : Concrete) :
    put m dst v dst = some v := by simp [put]

theorem putOther (m : File) (dst id : Nat) (v : Concrete) (h : id ≠ dst) :
    put m dst v id = m id := by simp [put, h]

theorem Good.push {p ρ s seen m} (g : Good p ρ s seen m)
    {dst : Nat} (fresh : dst ∉ seen) {v : Value} {c : Concrete}
    (hc : Raw.realize ρ v = some c) :
    Good p ρ ((dst, v) :: s) (dst :: seen) (put m dst c) := by
  constructor
  · intro id hi
    have hne : id ≠ dst := fun h => fresh (h ▸ g.paramSeen id hi)
    rw [putOther m dst id c hne]
    exact g.params id hi
  · intro id hi
    exact List.mem_cons_of_mem _ (g.paramSeen id hi)
  · intro a ha
    simp only [List.mem_cons] at ha
    rcases ha with rfl | ht
    · rw [putSame, hc]
    · have hne : a.1 ≠ dst := fun h => fresh (h ▸ g.liveSeen a ht)
      rw [putOther m dst a.1 c hne]
      exact g.live a ht
  · intro a ha
    simp only [List.mem_cons] at ha
    rcases ha with rfl | ht
    · simp
    · exact List.mem_cons_of_mem _ (g.liveSeen a ht)

-- The identical fallback clauses of take, factored only for the proof.
def fallback (p : Params) (id : Nat) (s : Stack) : Option (Value × Stack) :=
  if id == p.flag then some (.logic (.leaf .flag), s)
  else if id == p.x then some (.num .x, s)
  else if id == p.y then some (.num .y, s)
  else none

theorem fallbackFacts {p ρ s seen m} (g : Good p ρ s seen m)
    {id : Nat} {v : Value} {rest : Stack}
    (h : fallback p id s = some (v, rest)) :
    m id = Raw.realize ρ v ∧ Good p ρ rest seen m := by
  by_cases hf : (id == p.flag) = true
  · simp [fallback, hf] at h
    rcases h with ⟨rfl, rfl⟩
    have hid : id = p.flag := by simpa using hf
    have hm := g.params id (by simp [paramIds, hid])
    exact ⟨by simpa [Raw.param, Raw.realizeFlag, hf] using hm, g⟩
  · by_cases hx : (id == p.x) = true
    · simp [fallback, hf, hx] at h
      rcases h with ⟨rfl, rfl⟩
      have hid : id = p.x := by simpa using hx
      have hm := g.params id (by simp [paramIds, hid])
      exact ⟨by simpa [Raw.param, Raw.realizeX, hf, hx] using hm, g⟩
    · by_cases hy : (id == p.y) = true
      · simp [fallback, hf, hx, hy] at h
        rcases h with ⟨rfl, rfl⟩
        have hid : id = p.y := by simpa using hy
        have hm := g.params id (by simp [paramIds, hid])
        exact ⟨by simpa [Raw.param, Raw.realizeY, hf, hx, hy] using hm, g⟩
      · simp [fallback, hf, hx, hy] at h

theorem takeFacts {p ρ s seen m} (g : Good p ρ s seen m)
    {id : Nat} {v : Value} {rest : Stack}
    (h : take p id s = some (v, rest)) :
    m id = Raw.realize ρ v ∧ Good p ρ rest seen m := by
  cases s with
  | nil => exact fallbackFacts g h
  | cons a tail =>
    rcases a with ⟨dst, val⟩
    by_cases hd : (id == dst) = true
    · simp [take, hd] at h
      rcases h with ⟨rfl, rfl⟩
      have hid : id = dst := by simpa using hd
      have hm := g.live (dst, val) (by simp)
      exact ⟨by simpa [hid] using hm, g.restrict (by
        intro a ha
        exact List.mem_cons_of_mem _ ha)⟩
    · have hf : fallback p id ((dst, val) :: tail) = some (v, rest) := by
        simpa [take, hd, fallback] using h
      exact fallbackFacts g hf

theorem takeNumFacts {p ρ s seen m} (g : Good p ρ s seen m)
    {id : Nat} {e : NumExpr} {rest : Stack}
    (h : takeNum p id s = some (e, rest)) :
    m id = (number ρ e).map Concrete.int ∧ Good p ρ rest seen m := by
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
      exact takeFacts g ht

theorem takeLogicFacts {p ρ s seen m} (g : Good p ρ s seen m)
    {id : Nat} {r : Region} {rest : Stack}
    (h : takeLogic p id s = some (r, rest)) :
    m id = (run ρ r).map Concrete.bool ∧ Good p ρ rest seen m := by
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
      exact takeFacts g ht

theorem asIntMap (n : Option Int) : asInt (n.map Concrete.int) = n := by
  cases n <;> rfl

theorem asBoolMap (b : Option Bool) : asBool (b.map Concrete.bool) = b := by
  cases b <;> rfl

theorem binaryEq (m : File) (ρ : Env) (dst lhs rhs : Nat) (l r : NumExpr)
    (op : Int → Int → Option Concrete)
    (hl : m lhs = (number ρ l).map Concrete.int)
    (hr : m rhs = (number ρ r).map Concrete.int) :
    binary dst lhs rhs op (some m) =
      write dst (do let a ← number ρ l; let b ← number ρ r; op a b) (some m) := by
  simp only [binary, hl, hr, asIntMap]

theorem branchEq (m : File) (ρ : Env) (dst cond : Nat) (c t f : Region)
    (yes no : File → Option Concrete)
    (hc : m cond = (run ρ c).map Concrete.bool)
    (hy : yes m = (run ρ t).map Concrete.bool)
    (hn : no m = (run ρ f).map Concrete.bool) :
    branchStep dst cond yes no (some m) =
      write dst (Raw.realize ρ (.logic (.branch c t f))) (some m) := by
  simp only [branchStep, hc, asBoolMap, Raw.realize, run]
  cases hb : run ρ c with
  | none => rfl
  | some b =>
    cases b
    · cases hf : run ρ f <;> simp_all [asBoolMap]
    · cases ht : run ρ t <;> simp_all [asBoolMap]

-- A freshly computed trap cannot be hidden by a later instruction: the
-- linear certificate forces its value to be consumed along the execution.
-- Reuse the previously proven concrete stack semantics for this case.
theorem failedTop {p ρ code dst v s seen out after}
    (hn : normalize p code ((dst, v) :: s) seen = some (out, after))
    (hv : Raw.realize ρ v = none) :
    Raw.realize ρ out = none := by
  have h := Raw.normalizationSound p ρ code ((dst, v) :: s) seen out after hn
  have hs : Raw.realizeStack ρ ((dst, v) :: s) = none := by
    simp [Raw.realizeStack, Raw.push, hv]
  rw [hs, rawExecNone] at h
  exact h.symm

-- Shared continuation lemma: either the fresh value is successfully
-- installed without clobbering live registers, or evaluation traps.
theorem advance {p ρ s seen m dst v code nextSeen out after}
    (g : Good p ρ s seen m) (fresh : dst ∉ seen)
    (ext : Extends (dst :: seen) nextSeen)
    (hn : normalize p code ((dst, v) :: s) nextSeen = some (out, after))
    (ih : ∀ m, Good p ρ ((dst, v) :: s) nextSeen m →
      exec code (some m) = Raw.realize ρ out) :
    exec code (write dst (Raw.realize ρ v) (some m)) = Raw.realize ρ out := by
  cases hv : Raw.realize ρ v with
  | none =>
    try rw [hv]
    change exec code none = Raw.realize ρ out
    rw [execNone, failedTop hn hv]
  | some c =>
    try rw [hv]
    change exec code (some (put m dst c)) = Raw.realize ρ out
    exact ih _ ((g.push fresh hv).extend ext)

-- Relational invariant: arbitrary dead registers and parent-scope registers
-- are allowed. Successful normalization needs only the live values and the
-- parameter bindings; unique destinations preserve them.
theorem normalizationRegisterSound (p : Params) (ρ : Env) (code : Code)
    (s : Stack) (seen : Seen) (v : Value) (after : Seen) (m : File)
    (h : normalize p code s seen = some (v, after)) (g : Good p ρ s seen m) :
    exec code (some m) = Raw.realize ρ v := by
  induction code generalizing s seen v after m with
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
        exact (takeFacts g ht).1
      | cons a xs => simp [ht] at h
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
        have rf := reserveFacts hs
        have ext : Extends (dst :: seen) seen' := by rw [rf.2]; exact extendsRefl _
        change exec next (write dst (Raw.realize ρ (.num (.lit n))) (some m)) = _
        exact advance g rf.1 ext step (fun m' gm => ih _ _ _ _ _ step gm)
  | boolConst dst b next ih =>
    simp only [normalize] at h
    cases hs : reserve dst seen with
    | none => simp [hs] at h
    | some seen' =>
      have step : normalize p next ((dst, .logic (.leaf (.lit b))) :: s) seen' = some (v, after) := by
        simpa [hs] using h
      have rf := reserveFacts hs
      have ext : Extends (dst :: seen) seen' := by rw [rf.2]; exact extendsRefl _
      change exec next (write dst (Raw.realize ρ (.logic (.leaf (.lit b)))) (some m)) = _
      exact advance g rf.1 ext step (fun m' gm => ih _ _ _ _ _ step gm)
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
          have rr := takeNumFacts g hr
          have ll := takeNumFacts rr.2 hl
          have rf := reserveFacts hs
          have ext : Extends (dst :: seen) seen' := by rw [rf.2]; exact extendsRefl _
          rw [exec, binaryEq m ρ dst lhs rhs l r Raw.addOp ll.1 rr.1, Raw.addRealize]
          exact advance ll.2 rf.1 ext step (fun m' gm => ih _ _ _ _ _ step gm)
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
          have rr := takeNumFacts g hr
          have ll := takeNumFacts rr.2 hl
          have rf := reserveFacts hs
          have ext : Extends (dst :: seen) seen' := by rw [rf.2]; exact extendsRefl _
          rw [exec, binaryEq m ρ dst lhs rhs l r Raw.gtOp ll.1 rr.1, Raw.gtRealize]
          exact advance ll.2 rf.1 ext step (fun m' gm => ih _ _ _ _ _ step gm)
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
            | num n => cases f <;> simp [hs, hc, hy, hn] at h
            | logic t =>
              cases f with
              | num n => simp [hs, hc, hy, hn] at h
              | logic f =>
                have step : normalize p next ((dst, .logic (.branch c t f)) :: rest) seenN = some (v, after) := by
                  simpa [hs, hc, hy, hn] using h
                have cc := takeLogicFacts g hc
                have rf := reserveFacts hs
                have exY := normalizeExtends p yes [] seen' (.logic t) seenY hy
                have exN := normalizeExtends p no [] seenY (.logic f) seenN hn
                have gy : Good p ρ [] seen' m := g.empty.extend (reserveExtends hs)
                have gn : Good p ρ [] seenY m := gy.extend exY
                have ey := ihy _ _ _ _ _ hy gy
                have en := ihn _ _ _ _ _ hn gn
                have ext : Extends (dst :: seen) seenN := by
                  rw [rf.2]
                  exact extendsTrans exY exN
                rw [exec, branchEq m ρ dst cond c t f _ _ cc.1 ey en]
                exact advance cc.2 rf.1 ext step (fun m' gm => ihnext _ _ _ _ _ step gm)

theorem initialGood (p : Params) (ρ : Env) (seen : Seen)
    (h : ∀ id, id ∈ paramIds p → id ∈ seen) :
    Good p ρ [] seen (Raw.param p ρ) :=
  ⟨fun _ _ => rfl, h, (by intro a ha; cases ha), (by intro a ha; cases ha)⟩

theorem projectRegisterSound (p : Params) (ρ : Env) (code : Code) (r : Region)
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
          have hknown : ∀ id, id ∈ paramIds p → id ∈ seen' := by
            intro id hi
            rw [(reserveFacts hy).2, (reserveFacts hx).2]
            simp [paramIds] at hi
            rcases hi with h | h | h <;> simp [h]
          exact normalizationRegisterSound p ρ code [] seen' (.logic r') after
            (Raw.param p ρ) hn (initialGood p ρ seen' hknown)

-- No stack restriction in the target semantics; the restriction is a
-- conservative admission criterion only. Every modeled environment is covered.
theorem admittedRegisterExecution (p : Params) (e : Expr) (code : Code) (ρ : Env)
    (h : validate p e code = true) :
    execute p ρ code = (eval ρ e).map Concrete.bool := by
  rw [projectRegisterSound p ρ code (lower e) (accepted p e code h), preserves]

theorem admittedAgreesWithLinear (p : Params) (e : Expr) (code : Code) (ρ : Env)
    (h : validate p e code = true) :
    execute p ρ code = Raw.execute p ρ code := by
  rw [admittedRegisterExecution p e code ρ h, Raw.admittedExecution p e code ρ h]

end Pleris.Certificate.Register
