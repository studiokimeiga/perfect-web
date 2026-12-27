# ADR-0467: a record is opened by its type's name, and a type's name is no value

Status: accepted 2026-12-27. Milestone E14 (the language). Builds ruling 1 of
[ADR-0195](ADR-0195-the-owners-rulings-on-fifteen-open-questions.md); amends
[ADR-0063](ADR-0063-every-name-means-one-binding.md),
[ADR-0087](ADR-0087-a-call-names-a-term.md) and
[ADR-0197](ADR-0197-a-pattern-tells-a-case-from-a-binding-by-its-capital.md).

## Context

A newcomer's reading of the language on 2026-12-27 tried what a person types by habit and
by mistake. Four kinds of wrong program checked clean:

- **What stood before braces was dropped.** The parser read `{ }` and `{ name:` after *any*
  expression as a record, and kept its head only where that was one name. `foo(nosuch) { }`,
  `[nosuch] { }`, `if g(nosuch) { } else { }` and `store.Dog { age: 1 }` were records of no
  type. Nothing asked what `foo`, `nosuch` or `store.Dog` were. A command that ran one was
  refused only by the build, as "a record with no type name".
- **A record of a type nothing declares**, `Nte { text: t }`, was a value of no known type.
  Only the build refused it, over the whole declaration: "did not lower", with the help "use
  a supported construct".
- **`Point { x }` was the name `Point` and then a block**, the limitation ADR-0063 recorded and
  ADR-0195 ruled on.
- **A type written where a value is.** With `fn h(d: Dog)`, `h(Dog)` checked. The name check
  asked only that a name be declared, in any namespace, and counted every declaration of the
  file as bound.

## Decision

1. **A record is opened by its type's name**, or by a path to it: `Dog { .. }`,
   `store.Dog { .. }`. The name begins with a capital letter. After anything else a `{`
   opens a block, so what stands before it is read and checked as any expression is. A
   page's `{#match m}` is its own; and on a later line only braces that can hold nothing but
   a record's fields, `{ age: 1 }` or `{ age, name }`, are the record's.
2. **A field given alone is the value of its name**: `Dog { age, name }`, `Dog { age }`. In
   the compiler too: such a field had no value of its own, and nine places that read a
   record's values each had a case for it. The label check and the resource check had none, so
   `log.public(Told { n: 1, token })` logged a secret. It is now that name, everywhere.
3. **In the head of an `if`, a `for` and a `match`, a `{` opens the body**, so
   `if mood == Calm { .. }` compares with a case. A record there is written in parentheses.
   One that is not, `if d == Dog { age: 1 } { .. }`, is told so once, at its name, and the
   rest is read as it was meant (PW0032). What comes after its `}` tells it from a body,
   which may begin as a record does: `if mode == Fast { opacity: 1.0 -> 0.85 }` in an
   animation. Such a body with a bare block on the next line is read as a record and the
   body. Inside parentheses, brackets or a call's arguments the head's rule does not hold.
   The language has no `while`, which the ruling also named.
4. **A type is named with a capital letter** (PW0625, which held cases to it). The parser
   decides by that letter alone, so a record of a type named `dog` could not be built.
5. **A record's type is one that is declared, with fields.** One that is not is told at the
   name: PW0026 for a type nothing declares; PW0612 for one with no fields, and for a case,
   with how the case is written. A path to a module that is there and does not declare the
   type, `store.Dgo`, was silent, in a record and in a written type.
6. **A name written where a value is names one** (PW0027, which held a call to it): a
   parameter, a binding, a function, a case, or a predicate, which is whether it holds. A
   type, a view, a page, a table or an event is told as what it is, and a type's help says
   how one is built. What a page shows (PW0629) and what a press calls (PW0614) are told by
   their own rules, once.
7. **What is wrong inside a record is told once.** A comma left out between two fields was
   "unclosed record literal", and then an error for each line after it. A record is taken
   apart by no pattern of a `match` or a `for`, no `let`, and no parameter written without
   parentheses: `Dog { age } =>` was six errors, and `let Dog { age } = d` was none.

## Alternatives

- **Let the checker decide whether `Name {` is a record**, by whether `Name` is a type. The
  parser would need every module's declarations before it could read one file, and a tool that
  reads one file, as an editor's does, could not.
- **Allow the record where the head is not ambiguous.** Rust's rule is the simpler one to
  learn: its reference gives an `if`'s condition as any expression "except StructExpression"
  (read for ADR-0195). The message writes the parentheses.
- **Keep lowercase type names, and give them no record.** The rule would then be met first
  where a value is built, away from the declaration that causes it.
- **Open a record only on the type's own line**, as a call's `(` must be. Tried, and
  dropped: `let d = Dog` with its braces on the next line became the type's name and a block.
  It still does for `{ }` and for one field alone, `{ age }`, which a page and a block write
  on a line of their own.

## Acceptance

- `compiler/pw-core/tests/record_heads.rs`, `names_alone.rs` and `case_names.rs`: each shape
  above refused at the text that is wrong, with its control. `fields_alone.rs` writes a
  program with a field alone and with its value named, and holds both to say the same.
  `scripts/record_head_mutations.py`: 52 mutants, run by `just e14-record-heads`.
- **Every program in the repository, and every example in the guide, before and after**: 800
  files parse to the same tree, but for the one changed below. Checked alone, with the files beside them, and by app, 1,006
  sets have the same diagnostics.
- That comparison found two errors in the change itself: a predicate read by a page was
  refused, and a platform function's body, `{ Element }`, was the one type written as a
  value. The body is now `{ todo }`, as its neighbours' are.
- **An independent review found what no program there writes**: a page whose `{#match}` came
  after `= Calm` was refused, and a secret given by its field's name alone was not seen. The
  repair of a third refused an `if` in an animation. Each is a test.

## Not claimed

- A generic type's name with its arguments, `Pair<Int> { .. }`, opens no record, as before.
- A function named alone is a value, whatever it takes (KNOWN_LIMITATIONS, "Named function
  values are not instantiated").
- A labelled statement, `age: 2`, outside an animation is read and does nothing, as before.
  So `let d = dog { age: 2 }`, where `dog` is a value, checks.
- A `let` of a module, outside any function, is not asked whether the names in its value are
  declared, as before.
