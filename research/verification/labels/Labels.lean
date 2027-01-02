/- ADR-0129 and "A label is followed to its fixed point, past an early
   return and through a function value". A small language with the checker's
   label rules, and the theorem that a program they accept logs the same
   thing whatever its secrets are. -/
namespace Pleris.Labels

/-! ## Programs -/

abbrev Var := Nat

inductive Expr where
  | lit (n : Int)
  | var (x : Var)
  | add (a b : Expr)
  /-- `if a == b { t } else { f }` -/
  | pick (a b t f : Expr)

inductive Stmt where
  | skip
  /-- `let mut x = e`, then the statements that see it. -/
  | bind (x : Var) (e : Expr) (s : Stmt)
  | assign (x : Var) (e : Expr)
  /-- `log.public("{e}")` -/
  | log (e : Expr)
  | seq (s t : Stmt)
  /-- `if a == b { s } else { t }` -/
  | ite (a b : Expr) (s t : Stmt)
  /-- `for x in List.range(0, n) { s }` -/
  | each (x : Var) (n : Expr) (s : Stmt)
  /-- `return ()` -/
  | leave
  /-- `same(a, b)?`, which leaves where they differ. -/
  | attempt (a b : Expr)

/-! ## What a program does -/

abbrev Store := Var → Int

def Store.set (σ : Store) (x : Var) (v : Int) : Store :=
  fun y => if y = x then v else σ y

def checked (n : Int) : Option Int :=
  if -9223372036854775808 ≤ n ∧ n ≤ 9223372036854775807 then some n else none

/-- `none` is an overflow, which stops the run. -/
def eval (σ : Store) : Expr → Option Int
  | .lit n => some n
  | .var x => some (σ x)
  | .add a b => (eval σ a).bind fun x => (eval σ b).bind fun y => checked (x + y)
  | .pick a b t f => (eval σ a).bind fun x => (eval σ b).bind fun y =>
    if x = y then eval σ t else eval σ f

/-- A run that came to an end: what it left in the store, what it logged,
    and whether it left early. -/
structure Ran where
  store : Store
  out : List Int
  left : Bool

/-- `x` is what it was before: a binding is gone after its block. -/
def Ran.close (r : Ran) (x : Var) (v : Int) : Ran :=
  ⟨r.store.set x v, r.out, r.left⟩

/-- What runs after `r`, where `r` did not leave. -/
def Ran.next (r : Ran) (f : Store → Option Ran) : Option Ran :=
  if r.left = true then some r else
    (f r.store).bind fun q => some ⟨q.store, r.out ++ q.out, q.left⟩

def turns (body : Store → Option Ran) (x : Var) : Nat → Int → Store → Option Ran
  | 0, _, σ => some ⟨σ, [], false⟩
  | k + 1, i, σ => (body (σ.set x i)).bind fun r =>
    (r.close x (σ x)).next (turns body x k (i + 1))

def exec : Stmt → Store → Option Ran
  | .skip, σ => some ⟨σ, [], false⟩
  | .bind x e s, σ => (eval σ e).bind fun v => (exec s (σ.set x v)).bind fun r =>
    some (r.close x (σ x))
  | .assign x e, σ => (eval σ e).bind fun v => some ⟨σ.set x v, [], false⟩
  | .log e, σ => (eval σ e).bind fun v => some ⟨σ, [v], false⟩
  | .seq s t, σ => (exec s σ).bind fun r => r.next (exec t)
  | .ite a b s t, σ => (eval σ a).bind fun v => (eval σ b).bind fun w =>
    if v = w then exec s σ else exec t σ
  | .each x n s, σ => (eval σ n).bind fun k => turns (exec s) x k.toNat 0 σ
  | .leave, σ => some ⟨σ, [], true⟩
  | .attempt a b, σ => (eval σ a).bind fun v => (eval σ b).bind fun w =>
    some ⟨σ, [], !decide (v = w)⟩

/-! ## The checker's rules

A label is a set of restrictions, joined by union. `R` is whatever a program
can name: `Secret<Payments>`, `Session<SessionId>`. -/

section Rules
variable {R : Type}

abbrev Label (R : Type) := List R
abbrev Labels (R : Type) := Var → Label R

/-- What a value carries: `labels.rs`, `label`. -/
def carries (Γ : Labels R) : Expr → Label R
  | .lit _ => []
  | .var x => Γ x
  | .add a b => carries Γ a ++ carries Γ b
  | .pick a b t f => (carries Γ a ++ carries Γ b) ++ (carries Γ t ++ carries Γ f)

/-- What `s` tells by coming to its end, where `pc` decided that it began:
    `labels.rs`, `under`. -/
def tells (Γ : Labels R) : Label R → Stmt → Label R
  | _, .skip => []
  | pc, .bind _ _ s => tells Γ pc s
  | _, .assign _ _ => []
  | _, .log _ => []
  | pc, .seq s t => tells Γ pc s ++ tells Γ (pc ++ tells Γ pc s) t
  | pc, .ite a b s t =>
    tells Γ (pc ++ (carries Γ a ++ carries Γ b)) s
      ++ tells Γ (pc ++ (carries Γ a ++ carries Γ b)) t
  | pc, .each _ n s => tells Γ (pc ++ carries Γ n) s
  | pc, .leave => pc
  | pc, .attempt a b => pc ++ (carries Γ a ++ carries Γ b)

/-- Does the label hold nothing that `blocked` keeps from the reader? A
    public log's reader is kept from every restriction. -/
def open_ (blocked : R → Bool) : Label R → Bool
  | [] => true
  | r :: l => !(blocked r) && open_ blocked l

def within [BEq R] (l m : Label R) : Bool := l.all fun r => m.contains r

/-- **The rules hold of `s`.** A binding carries what it is given, an
    assignment also what decided it, and a log takes a value and is reached
    under conditions that are open to its reader. -/
def holds [BEq R] (blocked : R → Bool) (Γ : Labels R) : Label R → Stmt → Bool
  | _, .skip => true
  | pc, .bind x e s => within (carries Γ e) (Γ x) && holds blocked Γ pc s
  | pc, .assign x e => within (carries Γ e ++ pc) (Γ x)
  | pc, .log e => open_ blocked (carries Γ e) && open_ blocked pc
  | pc, .seq s t =>
    holds blocked Γ pc s && holds blocked Γ (pc ++ tells Γ pc s) t
  | pc, .ite a b s t =>
    holds blocked Γ (pc ++ (carries Γ a ++ carries Γ b)) s
      && holds blocked Γ (pc ++ (carries Γ a ++ carries Γ b)) t
  | pc, .each x n s =>
    within (carries Γ n) (Γ x)
      && holds blocked Γ
        ((pc ++ carries Γ n) ++ tells Γ (pc ++ carries Γ n) s) s
  | _, .leave => true
  | _, .attempt _ _ => true

/-! ## Two runs a reader cannot tell apart -/

section Proof
variable {R : Type} {blocked : R → Bool} {Γ : Labels R}

/-- The stores agree wherever the reader may look. -/
def Alike (blocked : R → Bool) (Γ : Labels R) (σ τ : Store) : Prop :=
  ∀ x, open_ blocked (Γ x) = true → σ x = τ x

theorem Alike.symm {σ τ : Store} (h : Alike blocked Γ σ τ) : Alike blocked Γ τ σ :=
  fun x o => (h x o).symm

theorem Alike.trans {σ τ υ : Store} (h : Alike blocked Γ σ τ) (k : Alike blocked Γ τ υ) :
    Alike blocked Γ σ υ :=
  fun x o => (h x o).trans (k x o)

theorem Alike.refl (σ : Store) : Alike blocked Γ σ σ := fun _ _ => rfl

theorem and_left {a b : Bool} (h : (a && b) = true) : a = true := by
  cases a <;> first | rfl | exact h

theorem and_right {a b : Bool} (h : (a && b) = true) : b = true := by
  cases a <;> first | exact h | exact Bool.noConfusion h

theorem and_both {a b : Bool} (h : a = true) (k : b = true) : (a && b) = true := by
  cases h; cases k; rfl

/-- What a step that came to an end was made of. -/
theorem steps {α β : Type} {o : Option α} {f : α → Option β} {b : β}
    (h : o.bind f = some b) : ∃ a, o = some a ∧ f a = some b := by
  cases o with
  | none => exact Option.noConfusion h
  | some a => exact ⟨a, rfl, h⟩

theorem end_ {r q : Ran} (h : some r = some q) : r = q := Option.some.inj h

/-- The library's own proof of this rests on `propext`. -/
theorem nothing_after {α : Type} : ∀ l : List α, l ++ [] = l
  | [] => rfl
  | a :: l => congrArg (a :: ·) (nothing_after l)

theorem open_append (l m : Label R) :
    open_ blocked (l ++ m) = (open_ blocked l && open_ blocked m) := by
  induction l with
  | nil => rfl
  | cons r l ih =>
    show (!(blocked r) && open_ blocked (l ++ m))
      = ((!(blocked r) && open_ blocked l) && open_ blocked m)
    rw [ih]; cases blocked r <;> rfl

theorem open_left {l m : Label R} (h : open_ blocked (l ++ m) = true) :
    open_ blocked l = true := and_left ((open_append l m).symm.trans h)

theorem open_right {l m : Label R} (h : open_ blocked (l ++ m) = true) :
    open_ blocked m = true := and_right ((open_append l m).symm.trans h)

theorem open_join {l m : Label R} (h : open_ blocked l = true) (k : open_ blocked m = true) :
    open_ blocked (l ++ m) = true := (open_append l m).trans (and_both h k)

theorem Alike.set {σ τ : Store} (h : Alike blocked Γ σ τ) (x : Var) {v w : Int}
    (k : open_ blocked (Γ x) = true → v = w) :
    Alike blocked Γ (σ.set x v) (τ.set x w) := by
  intro y o
  show (if y = x then v else σ y) = (if y = x then w else τ y)
  by_cases e : y = x
  · rw [if_pos e, if_pos e]; exact k (e ▸ o)
  · rw [if_neg e, if_neg e]; exact h y o

/-- Changing what the reader may not look at changes nothing for the reader. -/
theorem Alike.hide {σ : Store} {x : Var} {v : Int}
    (k : open_ blocked (Γ x) = false) : Alike blocked Γ (σ.set x v) σ := by
  intro y o
  show (if y = x then v else σ y) = σ y
  by_cases e : y = x
  · rw [e, k] at o; exact Bool.noConfusion o
  · rw [if_neg e]

/-- A block's own binding is gone after it. -/
theorem Alike.close {σ τ : Store} {x : Var} {v : Int}
    (h : Alike blocked Γ τ (σ.set x v)) : Alike blocked Γ (τ.set x (σ x)) σ := by
  intro y o
  show (if y = x then σ x else τ y) = σ y
  by_cases e : y = x
  · rw [if_pos e, e]
  · rw [if_neg e, h y o]
    show (if y = x then v else σ y) = σ y
    rw [if_neg e]

/-- A value open to the reader is the same in both runs, and so is whether it
    overflows. -/
theorem eval_alike {σ τ : Store} (h : Alike blocked Γ σ τ) (e : Expr)
    (o : open_ blocked (carries Γ e) = true) : eval σ e = eval τ e := by
  induction e with
  | lit n => rfl
  | var x => exact congrArg some (h x o)
  | add a b iha ihb =>
    show (eval σ a).bind (fun x => (eval σ b).bind fun y => checked (x + y)) = _
    rw [iha (open_left o), ihb (open_right o)]; rfl
  | pick a b t f iha ihb iht ihf =>
    show (eval σ a).bind (fun x => (eval σ b).bind fun y =>
      if x = y then eval σ t else eval σ f) = _
    rw [iha (open_left (open_left o)), ihb (open_right (open_left o)),
      iht (open_left (open_right o)), ihf (open_right (open_right o))]; rfl

/-! ### What leaving early tells -/

/-- What `s` tells is open to the reader or not as what decided it is. -/
theorem tells_same (s : Stmt) : ∀ {p q : Label R}, open_ blocked p = open_ blocked q →
    open_ blocked (tells Γ p s) = open_ blocked (tells Γ q s) := by
  have more : ∀ {p q l m : Label R}, open_ blocked p = open_ blocked q →
      open_ blocked l = open_ blocked m → open_ blocked (p ++ l) = open_ blocked (q ++ m) := by
    intro p q l m h k; rw [open_append, open_append, h, k]
  induction s with
  | skip => intros; rfl
  | assign => intros; rfl
  | log => intros; rfl
  | bind _ _ _ ih => intro p q h; exact ih h
  | seq s t ihs iht => intro p q h; exact more (ihs h) (iht (more h (ihs h)))
  | ite a b s t ihs iht => intro p q h; exact more (ihs (more h rfl)) (iht (more h rfl))
  | each _ _ _ ih => intro p q h; exact ih (more h rfl)
  | leave => intro p q h; exact h
  | attempt => intro p q h; exact more h rfl

/-- What follows a step: the step's own end, or the next one's after it. -/
theorem next_ends {r q : Ran} {f : Store → Option Ran} (h : r.next f = some q) :
    (r.left = true ∧ q = r) ∨
      (r.left = false ∧ ∃ p, f r.store = some p ∧ q = ⟨p.store, r.out ++ p.out, p.left⟩) := by
  unfold Ran.next at h
  cases e : r.left with
  | true => rw [if_pos e] at h; exact .inl ⟨rfl, (end_ h).symm⟩
  | false =>
    rw [if_neg (fun k => Bool.noConfusion (e.symm.trans k))] at h
    have ⟨p, k, l⟩ := steps h
    exact .inr ⟨rfl, p, k, (end_ l).symm⟩

theorem ite_ends {a b : Expr} {s t : Stmt} {σ r} (h : exec (.ite a b s t) σ = some r) :
    ∃ v w, eval σ a = some v ∧ eval σ b = some w ∧
      ((v = w ∧ exec s σ = some r) ∨ (v ≠ w ∧ exec t σ = some r)) := by
  have ⟨v, i, h⟩ := steps h
  have ⟨w, j, h⟩ := steps h
  by_cases e : v = w
  · exact ⟨v, w, i, j, .inl ⟨e, (if_pos e).symm.trans h⟩⟩
  · exact ⟨v, w, i, j, .inr ⟨e, (if_neg e).symm.trans h⟩⟩

theorem turns_left {body : Store → Option Ran} {x : Var} : ∀ {k : Nat} {i : Int} {σ q},
    turns body x k i σ = some q → q.left = true → ∃ τ r, body τ = some r ∧ r.left = true
  | 0, _, _, _, h, l => by rw [← end_ h] at l; exact Bool.noConfusion l
  | k + 1, i, σ, q, h, l => by
    have ⟨r, e, h⟩ := steps h
    cases next_ends h with
    | inl m => exact ⟨_, r, e, m.1⟩
    | inr m =>
      have ⟨_, p, a, b⟩ := m
      exact turns_left a (by rw [b] at l; exact l)

/-- A run that left early did so where what decided it is told. -/
theorem stays (s : Stmt) : ∀ {pc : Label R} {σ r}, exec s σ = some r → r.left = true →
    open_ blocked (tells Γ pc s) = true → open_ blocked pc = true := by
  induction s with
  | skip => intro pc σ r h l _; rw [← end_ h] at l; exact Bool.noConfusion l
  | assign x e =>
    intro pc σ r h l _
    have ⟨_, _, h⟩ := steps h
    rw [← end_ h] at l; exact Bool.noConfusion l
  | log e =>
    intro pc σ r h l _
    have ⟨_, _, h⟩ := steps h
    rw [← end_ h] at l; exact Bool.noConfusion l
  | bind x e s ih =>
    intro pc σ r h l o
    have ⟨_, _, h⟩ := steps h
    have ⟨q, k, h⟩ := steps h
    exact ih k (by rw [← end_ h] at l; exact l) o
  | seq s t ihs iht =>
    intro pc σ r h l o
    have ⟨q, k, h⟩ := steps h
    cases next_ends h with
    | inl m => exact ihs k m.1 (open_left o)
    | inr m =>
      have ⟨_, p, a, b⟩ := m
      exact open_left (iht a (by rw [b] at l; exact l) (open_right o))
  | ite a b s t ihs iht =>
    intro pc σ r h l o
    have ⟨_, _, _, _, k⟩ := ite_ends h
    cases k with
    | inl k => exact open_left (ihs k.2 l (open_left o))
    | inr k => exact open_left (iht k.2 l (open_right o))
  | each x n s ih =>
    intro pc σ r h l o
    have ⟨_, _, h⟩ := steps h
    have ⟨_, _, a, b⟩ := turns_left h l
    exact open_left (ih a b o)
  | leave => intro pc σ r _ _ o; exact o
  | attempt a b => intro pc σ r _ _ o; exact open_left o

/-! ### What a secret decided is not seen -/

theorem shut_left {l m : Label R} (h : open_ blocked l = false) :
    open_ blocked (l ++ m) = false := by rw [open_append, h]; rfl

theorem shut_right {l m : Label R} (h : open_ blocked m = false) :
    open_ blocked (l ++ m) = false := by
  rw [open_append, h]; cases open_ blocked l <;> rfl

/-- Nothing was logged, and no store the reader may look at changed. -/
def Unseen (blocked : R → Bool) (Γ : Labels R) (r : Ran) (σ : Store) : Prop :=
  r.out = [] ∧ Alike blocked Γ r.store σ

theorem next_unseen {r q : Ran} {f : Store → Option Ran}
    (k : ∀ {τ p}, f τ = some p → Unseen blocked Γ p τ) (h : r.next f = some q) :
    q.out = r.out ∧ Alike blocked Γ q.store r.store := by
  cases next_ends h with
  | inl m => rw [m.2]; exact ⟨rfl, .refl _⟩
  | inr m =>
    have ⟨_, p, a, b⟩ := m
    rw [b]
    exact ⟨(congrArg (r.out ++ ·) (k a).1).trans (nothing_after _), (k a).2⟩

theorem turns_unseen {body : Store → Option Ran} {x : Var}
    (h : ∀ {τ p}, body τ = some p → Unseen blocked Γ p τ) : ∀ {k : Nat} {i : Int} {σ q},
    turns body x k i σ = some q → Unseen blocked Γ q σ
  | 0, _, _, _, e => by rw [← end_ e]; exact ⟨rfl, .refl _⟩
  | k + 1, i, σ, q, e => by
    have ⟨r, m, e⟩ := steps e
    have n := next_unseen (turns_unseen h) e
    exact ⟨n.1.trans (h m).1, n.2.trans (h m).2.close⟩

end Proof

section Main
variable {R : Type} [BEq R] [LawfulBEq R] {blocked : R → Bool} {Γ : Labels R}

theorem contains_open {r : R} {m : Label R} (h : m.contains r = true)
    (o : open_ blocked m = true) : blocked r = false := by
  induction m with
  | nil => exact Bool.noConfusion h
  | cons a m ih =>
    have o' : (!(blocked a) && open_ blocked m) = true := o
    have h' : (r == a || m.contains r) = true := h
    cases e : (r == a) with
    | true =>
      cases eq_of_beq e
      have n := and_left o'
      cases b : blocked r with
      | false => rfl
      | true => rw [b] at n; exact Bool.noConfusion n
    | false => rw [e] at h'; exact ih h' (and_right o')

theorem within_open {l m : Label R} (h : within l m = true) (o : open_ blocked m = true) :
    open_ blocked l = true := by
  induction l with
  | nil => rfl
  | cons r l ih =>
    have h' : (m.contains r && within l m) = true := h
    show (!(blocked r) && open_ blocked l) = true
    rw [contains_open (and_left h') o]
    exact ih (and_right h')

theorem unseen (s : Stmt) : ∀ {pc : Label R} {σ r}, holds blocked Γ pc s = true →
    open_ blocked pc = false → exec s σ = some r → Unseen blocked Γ r σ := by
  induction s with
  | skip => intro pc σ r _ _ h; rw [← end_ h]; exact ⟨rfl, .refl _⟩
  | assign x e =>
    intro pc σ r g o h
    have ⟨_, _, h⟩ := steps h
    rw [← end_ h]
    refine ⟨rfl, .hide ?_⟩
    cases m : open_ blocked (Γ x) with
    | false => rfl
    | true => rw [open_right (within_open g m)] at o; exact Bool.noConfusion o
  | log e =>
    intro pc σ r g o _
    rw [and_right g] at o; exact Bool.noConfusion o
  | bind x e s ih =>
    intro pc σ r g o h
    have ⟨_, _, h⟩ := steps h
    have ⟨q, m, h⟩ := steps h
    have n := ih (and_right g) o m
    rw [← end_ h]
    exact ⟨n.1, n.2.close⟩
  | seq s t ihs iht =>
    intro pc σ r g o h
    have ⟨q, k, h⟩ := steps h
    have m := ihs (and_left g) o k
    have n := next_unseen (iht (and_right g) (shut_left o)) h
    exact ⟨n.1.trans m.1, n.2.trans m.2⟩
  | ite a b s t ihs iht =>
    intro pc σ r g o h
    have ⟨_, _, _, _, k⟩ := ite_ends h
    cases k with
    | inl k => exact ihs (and_left g) (shut_left o) k.2
    | inr k => exact iht (and_right g) (shut_left o) k.2
  | each x n s ih =>
    intro pc σ r g o h
    have ⟨_, _, h⟩ := steps h
    exact turns_unseen (ih (and_right g) (shut_left (shut_left o))) h
  | leave => intro pc σ r _ _ h; rw [← end_ h]; exact ⟨rfl, .refl _⟩
  | attempt a b =>
    intro pc σ r _ _ h
    have ⟨_, _, h⟩ := steps h
    have ⟨_, _, h⟩ := steps h
    rw [← end_ h]; exact ⟨rfl, .refl _⟩

/-! ### Two runs log the same -/

/-- Two runs the reader cannot tell apart, and that both left or both did
    not, where `l` says whether the reader may know. -/
structure Same (blocked : R → Bool) (Γ : Labels R) (l : Label R) (r q : Ran) : Prop where
  out : r.out = q.out
  store : Alike blocked Γ r.store q.store
  left : open_ blocked l = true → r.left = q.left

omit [BEq R] [LawfulBEq R] in
/-- Two runs of what a secret decided are the same to the reader. -/
theorem Same.unseen {l : Label R} {r q : Ran} {σ τ : Store} (h : Alike blocked Γ σ τ)
    (m : Unseen blocked Γ r σ) (n : Unseen blocked Γ q τ)
    (j : open_ blocked l = true → r.left = false) (k : open_ blocked l = true → q.left = false) :
    Same blocked Γ l r q :=
  ⟨m.1.trans n.1.symm, (m.2.trans h).trans n.2.symm, fun o => (j o).trans (k o).symm⟩

theorem not_left {b : Bool} (h : b = true → False) : b = false := by
  cases b with
  | false => rfl
  | true => exact (h rfl).elim

omit [BEq R] [LawfulBEq R] in
/-- One step after another, where the reader may know whether the first left. -/
theorem next_same {l : Label R} {r₁ q₁ r q : Ran} {f : Store → Option Ran}
    (s : r₁.out = q₁.out ∧ Alike blocked Γ r₁.store q₁.store ∧ r₁.left = q₁.left)
    (k : ∀ {r₂ q₂}, f r₁.store = some r₂ → f q₁.store = some q₂ → Same blocked Γ l r₂ q₂)
    (d : r₁.next f = some r) (e : q₁.next f = some q) : Same blocked Γ l r q := by
  cases next_ends d with
  | inl m =>
    cases next_ends e with
    | inl n => rw [m.2, n.2]; exact ⟨s.1, s.2.1, fun _ => s.2.2⟩
    | inr n => exact Bool.noConfusion (m.1.symm.trans (s.2.2.trans n.1))
  | inr m =>
    cases next_ends e with
    | inl n => exact Bool.noConfusion (n.1.symm.trans (s.2.2.symm.trans m.1))
    | inr n =>
      have ⟨_, r₂, u, x⟩ := m
      have ⟨_, q₂, w, y⟩ := n
      have t := k u w
      rw [x, y]
      refine ⟨?_, t.store, t.left⟩
      show r₁.out ++ r₂.out = q₁.out ++ q₂.out
      rw [s.1, t.out]

omit [BEq R] [LawfulBEq R] in
theorem turns_same {body : Store → Option Ran} {x : Var} {l : Label R}
    (o : open_ blocked l = true)
    (h : ∀ {σ τ r q}, Alike blocked Γ σ τ → body σ = some r → body τ = some q →
      Same blocked Γ l r q) : ∀ {k : Nat} {i : Int} {σ τ r q}, Alike blocked Γ σ τ →
    turns body x k i σ = some r → turns body x k i τ = some q → Same blocked Γ l r q
  | 0, _, _, _, _, _, a, d, e => by
    rw [← end_ d, ← end_ e]; exact ⟨rfl, a, fun _ => rfl⟩
  | k + 1, i, σ, τ, r, q, a, d, e => by
    have ⟨r₁, m, d⟩ := steps d
    have ⟨q₁, n, e⟩ := steps e
    have s := h (a.set x fun _ => rfl) m n
    have c : Alike blocked Γ (r₁.close x (σ x)).store (q₁.close x (τ x)).store :=
      s.store.set x fun o => a x o
    exact next_same (r₁ := r₁.close x (σ x)) (q₁ := q₁.close x (τ x))
      ⟨s.out, c, s.left o⟩ (turns_same o h c) d e

/-- **Two runs whose stores the reader cannot tell apart stay so**, whatever
    the reader may not look at. -/
theorem same (s : Stmt) : ∀ {pc : Label R} {σ τ r q}, holds blocked Γ pc s = true →
    Alike blocked Γ σ τ → exec s σ = some r → exec s τ = some q →
    Same blocked Γ (tells Γ pc s) r q := by
  induction s with
  | skip =>
    intro pc σ τ r q _ a d e
    rw [← end_ d, ← end_ e]; exact ⟨rfl, a, fun _ => rfl⟩
  | assign x v =>
    intro pc σ τ r q g a d e
    have ⟨i, m, d⟩ := steps d
    have ⟨j, n, e⟩ := steps e
    rw [← end_ d, ← end_ e]
    refine ⟨rfl, a.set x fun o => ?_, fun _ => rfl⟩
    have t := eval_alike a v (open_left (within_open g o))
    rw [m, n] at t; exact Option.some.inj t
  | log v =>
    intro pc σ τ r q g a d e
    have ⟨i, m, d⟩ := steps d
    have ⟨j, n, e⟩ := steps e
    have t := eval_alike a v (and_left g)
    rw [m, n] at t
    rw [← end_ d, ← end_ e, Option.some.inj t]
    exact ⟨rfl, a, fun _ => rfl⟩
  | bind x v s ih =>
    intro pc σ τ r q g a d e
    have ⟨i, m, d⟩ := steps d
    have ⟨j, n, e⟩ := steps e
    have ⟨r₁, u, d⟩ := steps d
    have ⟨q₁, w, e⟩ := steps e
    have t : Same blocked Γ (tells Γ pc s) r₁ q₁ := by
      refine ih (and_right g) (a.set x fun o => ?_) u w
      have t := eval_alike a v (within_open (and_left g) o)
      rw [m, n] at t; exact Option.some.inj t
    rw [← end_ d, ← end_ e]
    exact ⟨t.out, t.store.set x fun o => a x o, t.left⟩
  | seq s t ihs iht =>
    intro pc σ τ r q g a d e
    have ⟨r₁, m, d⟩ := steps d
    have ⟨q₁, n, e⟩ := steps e
    have f := ihs (and_left g) a m n
    cases o : open_ blocked (tells Γ pc s) with
    | false =>
      -- Whether it left is a secret, so what follows is not seen.
      have u := next_unseen (unseen t (and_right g) (shut_right o)) d
      have w := next_unseen (unseen t (and_right g) (shut_right o)) e
      refine ⟨u.1.trans (f.out.trans w.1.symm), (u.2.trans f.store).trans w.2.symm,
        fun z => ?_⟩
      rw [open_left z] at o; exact Bool.noConfusion o
    | true =>
      have z := next_same ⟨f.out, f.store, f.left o⟩ (iht (and_right g) f.store) d e
      exact ⟨z.out, z.store, fun o => z.left (open_right o)⟩
  | ite c b s t ihs iht =>
    intro pc σ τ r q g a d e
    cases o : open_ blocked (carries Γ c ++ carries Γ b) with
    | false =>
      have i : open_ blocked (pc ++ (carries Γ c ++ carries Γ b)) = false := shut_right o
      have hide : ∀ {υ p}, exec (.ite c b s t) υ = some p → Unseen blocked Γ p υ ∧
          (open_ blocked (tells Γ pc (.ite c b s t)) = true → p.left = false) := by
        intro υ p h
        have ⟨_, _, _, _, k⟩ := ite_ends h
        cases k with
        | inl k =>
          refine ⟨unseen s (and_left g) i k.2, fun z => not_left fun l => ?_⟩
          rw [stays s k.2 l (open_left z)] at i; exact Bool.noConfusion i
        | inr k =>
          refine ⟨unseen t (and_right g) i k.2, fun z => not_left fun l => ?_⟩
          rw [stays t k.2 l (open_right z)] at i; exact Bool.noConfusion i
      exact .unseen a (hide d).1 (hide e).1 (hide d).2 (hide e).2
    | true =>
      have ⟨v, w, h₁, h₂, k⟩ := ite_ends d
      have ⟨v', w', h₃, h₄, k'⟩ := ite_ends e
      have x := eval_alike a c (open_left o)
      have y := eval_alike a b (open_right o)
      rw [h₁, h₃] at x; rw [h₂, h₄] at y
      cases x; cases y
      cases k with
      | inl k =>
        cases k' with
        | inl k' =>
          have z := ihs (and_left g) a k.2 k'.2
          exact ⟨z.out, z.store, fun o => z.left (open_left o)⟩
        | inr k' => exact absurd k.1 k'.1
      | inr k =>
        cases k' with
        | inl k' => exact absurd k'.1 k.1
        | inr k' =>
          have z := iht (and_right g) a k.2 k'.2
          exact ⟨z.out, z.store, fun o => z.left (open_right o)⟩
  | each x n s ih =>
    intro pc σ τ r q g a d e
    have ⟨v, h₁, d⟩ := steps d
    have ⟨w, h₂, e⟩ := steps e
    cases i : open_ blocked ((pc ++ carries Γ n) ++ tells Γ (pc ++ carries Γ n) s) with
    | false =>
      have hide : ∀ {υ p} {k : Nat} {j : Int}, turns (exec s) x k j υ = some p →
          Unseen blocked Γ p υ ∧
          (open_ blocked (tells Γ pc (.each x n s)) = true → p.left = false) := by
        intro υ p k j h
        refine ⟨turns_unseen (unseen s (and_right g) i) h, fun z => not_left fun l => ?_⟩
        have ⟨_, _, y, l⟩ := turns_left h l
        exact Bool.noConfusion (i.symm.trans (open_join (stays s y l z) z))
      exact .unseen a (hide d).1 (hide e).1 (hide d).2 (hide e).2
    | true =>
      have o := open_left i
      have t := eval_alike a n (open_right o)
      rw [h₁, h₂] at t; cases t
      have z := (tells_same (Γ := Γ) s (o.trans i.symm)).symm.trans (open_right i)
      have t := turns_same z (ih (and_right g)) a d e
      exact ⟨t.out, t.store, fun _ => t.left z⟩
  | leave =>
    intro pc σ τ r q _ a d e
    rw [← end_ d, ← end_ e]; exact ⟨rfl, a, fun _ => rfl⟩
  | attempt c b =>
    intro pc σ τ r q _ a d e
    have ⟨v, h₁, d⟩ := steps d
    have ⟨w, h₂, d⟩ := steps d
    have ⟨v', h₃, e⟩ := steps e
    have ⟨w', h₄, e⟩ := steps e
    rw [← end_ d, ← end_ e]
    refine ⟨rfl, a, fun o => ?_⟩
    have t := eval_alike a c (open_left (open_right o))
    have u := eval_alike a b (open_right (open_right o))
    rw [h₁, h₃] at t; rw [h₂, h₄] at u; cases t; cases u; rfl

/-! ## The checker

It finds what each binding carries, in rounds from what the inputs declare,
until a round adds nothing. -/

abbrev Table (R : Type) := List (Var × Label R)

omit [BEq R] [LawfulBEq R] in
def look (t : Table R) : Labels R := fun x =>
  t.foldr (fun d l => if d.1 = x then d.2 ++ l else l) []

/-- What each binding and assignment of `s` puts where. -/
def gives (Γ : Labels R) : Label R → Stmt → Table R
  | pc, .bind x e s => (x, carries Γ e) :: gives Γ pc s
  | pc, .assign x e => [(x, carries Γ e ++ pc)]
  | pc, .seq s t => gives Γ pc s ++ gives Γ (pc ++ tells Γ pc s) t
  | pc, .ite a b s t =>
    gives Γ (pc ++ (carries Γ a ++ carries Γ b)) s
      ++ gives Γ (pc ++ (carries Γ a ++ carries Γ b)) t
  | pc, .each x n s =>
    (x, carries Γ n)
      :: gives Γ ((pc ++ carries Γ n) ++ tells Γ (pc ++ carries Γ n) s) s
  | _, _ => []

def put : Table R → Var → R → Table R
  | [], x, r => [(x, [r])]
  | (y, l) :: t, x, r =>
    if y = x then (y, if l.contains r then l else l ++ [r]) :: t else (y, l) :: put t x r

def round (p : Stmt) (t : Table R) : Table R :=
  (gives (look t) [] p).foldl (fun t d => d.2.foldl (fun t r => put t d.1 r) t) t

/-- At most `n` rounds. -/
def rounds (p : Stmt) : Nat → Table R → Table R
  | 0, t => t
  | n + 1, t => let u := round p t; if u == t then t else rounds p n u

/-- **The checker**: what each binding carries, and then the rules over it,
    the inputs' own labels among them. Were `n` too few rounds, a rule would
    fail: the answer is never "accepted" for want of them. -/
def accepts (blocked : R → Bool) (n : Nat) (inputs : Table R) (p : Stmt) : Bool :=
  let Γ := look (rounds p n inputs)
  inputs.all (fun d => within d.2 (Γ d.1)) && holds blocked Γ [] p

omit [BEq R] [LawfulBEq R] in
theorem all_inputs {t : Table R} {f : Var × Label R → Bool} (h : t.all f = true) :
    ∀ d, d ∈ t → f d = true := by
  induction t with
  | nil => intro d m; cases m
  | cons a t ih =>
    intro d m
    have h' : (f a && t.all f) = true := h
    cases m with
    | head => exact and_left h'
    | tail _ m => exact ih (and_right h') d m

/-- **An accepted program tells its reader nothing of what the reader may not
    read.** Start it twice, from stores that agree on every variable but the
    inputs whose declared label keeps them from this reader. If both runs come
    to an end, they log the same. -/
theorem accepted (blocked : R → Bool) (n : Nat) (inputs : Table R) (p : Stmt)
    (h : accepts blocked n inputs p = true) (σ τ : Store)
    (agree : ∀ x, (∀ l, (x, l) ∈ inputs → open_ blocked l = true) → σ x = τ x)
    (r q : Ran) (d : exec p σ = some r) (e : exec p τ = some q) : r.out = q.out := by
  have a : Alike blocked (look (rounds p n inputs)) σ τ := fun x o =>
    agree x fun l m => within_open (all_inputs (and_left h) (x, l) m) o
  exact (same p (and_right h) a d e).out

end Main
end Rules

/-! ## What the theorem needs, and what it does not say -/

inductive Restriction where
  | secret | session
  deriving DecidableEq

/-- A public log is read by anyone: every restriction keeps its reader out. -/
def anyone : Restriction → Bool := fun _ => true

def a : Var := 0
def k : Var := 1
def m : Var := 2
def n : Var := 3

/-- `a` is public and `k` is a secret. -/
def inputs : Table Restriction := [(k, [.secret])]

def start (x y : Int) : Store := fun v => if v = a then x else if v = k then y else 0

def logs (p : Stmt) (x y : Int) : Option (List Int) := (exec p (start x y)).map (·.out)

/-- What a checker answers that stops after `n` rounds and asks the logs
    alone, as the compiler's did with eight until 2026-12-28. -/
def logsOnly {R : Type} (blocked : R → Bool) (Γ : Labels R) : Label R → Stmt → Bool
  | pc, .log e => open_ blocked (carries Γ e) && open_ blocked pc
  | pc, .bind _ _ s => logsOnly blocked Γ pc s
  | pc, .seq s t => logsOnly blocked Γ pc s && logsOnly blocked Γ (pc ++ tells Γ pc s) t
  | pc, .ite c b s t =>
    logsOnly blocked Γ (pc ++ (carries Γ c ++ carries Γ b)) s
      && logsOnly blocked Γ (pc ++ (carries Γ c ++ carries Γ b)) t
  | pc, .each _ n s =>
    logsOnly blocked Γ ((pc ++ carries Γ n) ++ tells Γ (pc ++ carries Γ n) s) s
  | _, _ => true

/-- In a loop: `log v9`, then each of `v9 … v1` takes the one before it, and
    `v0` takes the secret. -/
def relay : Stmt :=
  let v (i : Nat) : Var := 10 + i
  let moves := (List.range 9).foldr (fun i s => .seq s (.assign (v (i + 1)) (.var (v i)))) .skip
  .each 9 (.lit 11) (.seq (.log (.var (v 9))) (.seq moves (.assign (v 0) (.var k))))

/-- Eight rounds are not enough, whatever the logs say of what they found. -/
example : logsOnly anyone (look (rounds relay 8 inputs)) [] relay = true := by
  decide +kernel
example : (logs relay 0 1 == logs relay 0 2) = false := by decide +kernel
example : accepts anyone 32 inputs relay = false := by decide +kernel

/-- `if k == 0 { return () }`, then a log of a constant. -/
def quits : Stmt := .seq (.ite (.var k) (.lit 0) .leave .skip) (.log (.lit 7))
example : (logs quits 0 0 == logs quits 0 1) = false := by decide
example : accepts anyone 32 inputs quits = false := by decide

/-- **An overflow is told by nothing.** `accepted` speaks of two runs that
    come to an end. This one stops on an overflow or does not, as a secret
    says, and is accepted: the reader of the log learns it from the line that
    is missing. -/
def overflows : Stmt :=
  .seq (.assign m (.add (.var k) (.lit 1))) (.log (.lit 7))
example : accepts anyone 32 inputs overflows = true := by decide
example : logs overflows 0 0 = some [7] := by decide
example : logs overflows 0 9223372036854775807 = none := by decide +kernel

/-! ## The corpus

Every program of three statements from this list, in order, alone and as the
body of a loop. The compiler must answer of each what `accepts` does. Every
program of two statements is run too, on nine pairs of inputs. -/

structure Form where
  /-- As the compiler checks it, and as it is run: what it logs is then a
      `String` it answers. -/
  checked : String
  run : String
  meaning : Nat → Stmt

def logText (e : String) : String × String :=
  ("log.public(\"{" ++ e ++ "}\")", "out = \"{out}{" ++ e ++ "},\"")

def leaveText : String × String := ("return Ok(())", "return Ok(\"{out}!\")")

def attemptText (x y : String) : String × String :=
  (s!"let u = same({x}, {y})?", "let u = same(" ++ x ++ ", " ++ y ++ ", \"{out}!\")?")

/-- One text for both, around what differs. -/
def form (text : (String × String → String) → String) (meaning : Nat → Stmt) : Form :=
  ⟨text (·.1), text (·.2), meaning⟩

/-- A loop's name and a block's are their own in each place they stand:
    `slot` tells one from another here, as the block does in the source. -/
def forms : List Form :=
  let i (slot : Nat) : Var := 100 + slot
  [ form (fun _ => "m = a") fun _ => .assign m (.var a),
    form (fun _ => "m = k") fun _ => .assign m (.var k),
    form (fun _ => "n = m") fun _ => .assign n (.var m),
    form (fun _ => "m = if k == 0 { 1 } else { 2 }") fun _ =>
      .assign m (.pick (.var k) (.lit 0) (.lit 1) (.lit 2)),
    form (fun t => t (logText "m")) fun _ => .log (.var m),
    form (fun t => t (logText "n")) fun _ => .log (.var n),
    form (fun t => t (logText "7")) fun _ => .log (.lit 7),
    form (fun t => "if k == 0 { " ++ t leaveText ++ " }") fun _ =>
      .ite (.var k) (.lit 0) .leave .skip,
    form (fun t => "if a == 0 { " ++ t leaveText ++ " }") fun _ =>
      .ite (.var a) (.lit 0) .leave .skip,
    form (fun _ => "if k == 0 { m = 1 } else { n = 1 }") fun _ =>
      .ite (.var k) (.lit 0) (.assign m (.lit 1)) (.assign n (.lit 1)),
    form (fun t => t (attemptText "k" "0")) fun _ => .attempt (.var k) (.lit 0),
    form (fun t => "if a == 0 { " ++ t (attemptText "m" "1") ++ " }") fun _ =>
      .ite (.var a) (.lit 0) (.attempt (.var m) (.lit 1)) .skip,
    form (fun _ => "for i in List.range(0, k) { n = n + 1 }") fun s =>
      .each (i s) (.var k) (.assign n (.add (.var n) (.lit 1))),
    form (fun t => "for i in List.range(0, a) { " ++ t (logText "i") ++ " }") fun s =>
      .each (i s) (.var a) (.log (.var (i s))),
    form (fun t => "for i in List.range(0, 2) { " ++ t (logText "n") ++ "; n = m; m = k }") fun s =>
      .each (i s) (.lit 2) (.seq (.log (.var n)) (.seq (.assign n (.var m)) (.assign m (.var k)))),
    form (fun _ => "if k == 0 { let b = a; m = b }") fun s =>
      .ite (.var k) (.lit 0) (.bind (i s) (.var a) (.assign m (.var (i s)))) .skip ]

/-- `let mut m = 0`, `let mut n = 0`, then the statements: alone, or as the
    body of `for t in List.range(0, 3)`. -/
def program (loop : Bool) (chosen : List Form) : Stmt :=
  let body := chosen.zipIdx.foldr (fun f s => .seq (f.1.meaning f.2) s) .skip
  .bind m (.lit 0) (.bind n (.lit 0) (if loop then .each 99 (.lit 3) body else body))

def values : List Int := [0, 1, 2]

/-- `A`: accepted. `L`: refused, and two of the values the secret is given
    here are told apart by what is logged. `-`: refused, and none are. -/
def verdict (p : Stmt) : Except String Char :=
  let leaks := values.any fun x =>
    values.any fun y => values.any fun z => logs p x y != logs p x z
  match accepts anyone 64 inputs p, leaks with
  | true, false => .ok 'A'
  | true, true => .error "an accepted program leaks: the theorem says there is none"
  | false, true => .ok 'L'
  | false, false => .ok '-'

/-- What a run logs, then `!` where it left early and `.` where it did not. -/
def trace (p : Stmt) (x y : Int) : String :=
  match exec p (start x y) with
  | none => "overflow"
  | some r => String.join (r.out.map fun v => s!"{v},") ++ if r.left then "!" else "."

end Pleris.Labels

open Pleris.Labels in
def main : IO Unit := do
  for f in forms do
    IO.println s!"form\t{f.checked}\t{f.run}"
  for loop in [false, true] do
    let place := if loop then "loop" else "alone"
    for (f, i) in forms.zipIdx do
      for (g, j) in forms.zipIdx do
        let marks ← forms.mapM fun h =>
          IO.ofExcept (verdict (program loop [f, g, h]))
        IO.println s!"checked\t{place}\t{i}\t{j}\t{String.mk marks}"
  for loop in [false, true] do
    let place := if loop then "loop" else "alone"
    for (f, i) in forms.zipIdx do
      for (g, j) in forms.zipIdx do
        let p := program loop [f, g]
        let traces := values.flatMap fun x => values.map fun y => trace p x y
        IO.println s!"run\t{place}\t{i}\t{j}\t{" ".intercalate traces}"
