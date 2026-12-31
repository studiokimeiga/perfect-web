# ADR-0458: an operation of the platform's is the platform's to bind

Status: proposed, 2026-12-27. Builds on ADR-0026 (an operation is a callable, and a
capability authorizes it), ADR-0262 (what a binding is) and ADR-0263 (a handle is the
platform's to make).

## Context

`pw:host` is the platform's own package. Its modules bind its operations and say what each
takes, answers and does: `current_session()` is `host "pw:host/session#read"`, answers a
`Session<SessionId>` and performs `session.read`.

Any module could bind one. A program's own function over `pw:host/session#read` checked
clean, and so the program could say something else of the same operation: that it performs
nothing, or that it answers something else. PW5038 refuses a handle answered by an operation
outside the platform's, and it took such a binding for the platform's, by its namespace.
It takes all of `pw:` so, and `pw:anything/x#y` too. A `pw:uploads/post-image#claim` bound
by hand escaped the effects of a claim, and the rule that asks its command for
`idempotent_by` (PW5605).

The compiler had no notion of a module of the platform's. It is given each source as a path
and a text, the platform's beside the application's.

No program in the repository bound an operation of `pw:`: not the store's and the
feed's, whose hand-written layers are in packages of their own (`store:data`, `feed:data`),
nor the site, the benchmarks or the playground's. Tests of the compiler did, as controls.

## Decision

1. **A function that binds an operation of any package of `pw:` is refused (PW0373)**, at
   its `host` clause, where its module is not the platform's and the compiler did not write
   it for an `upload`. A table's operation bound by hand is refused already (PW0362), and is
   told by that rule alone.
   - The message names the platform's function that binds the same operation, to call,
     whether or not the program was given the platform's sources. For the outbox it says to
     declare an `event`, and for an upload's operation an `upload`. Otherwise it says to
     bind one in a package of the program's own, or to declare the data as a table.
2. **A module is the platform's by its text.** The compiler is built with the three sources
   that bind such operations (`clock.pw`, `context.pw`, `payments.pw`), and a source is one
   of them where it is the same, whole, line by line, whether its lines end in `\n` or
   `\r\n`. A path and a module's name are an application's to take. A copy, word for word,
   is allowed: its functions are written as the platform's are.
3. **What binds nothing is not held.** An event is an operation of the platform's outbox and
   has no `host` clause; an effect's clause is PW0332's; a binding that is no operation is
   PW0335's alone.

## Alternatives

- **By the path, or the module's name.** Either is an application's to write.
- **A mark that whoever gives the compiler its sources puts on the platform's.** It says the
  same thing without the text, but every caller has to put it there, and one that marks too
  much is as if there were no rule. It is what to do if the platform's sources are ever not
  the compiler's own.

## Consequences

- A change to one of the three sources needs the compiler built again, which Cargo does. A
  compiler given another version's platform refuses its bindings.
- A new source of the platform's that binds an operation is added to the list in
  `backend/mod.rs`. A test fails until it is.

## Not covered

- **What the platform's functions name.** `context.pw` names types that `capability.pw`
  declares and effects that `effects.pw` does, and those two are not held. Whoever lists
  every source to the compiler by hand can give the true `context.pw` beside an altered one
  of them, and its functions then mean what that one says. Effects and types are found in
  the whole program, so to hold two files would not close it. The commands that add the
  platform's sources themselves add the true ones.
- **The host.** It supplies an operation by its name and does not ask who bound it. This
  holds what the compiler compiles, and not a component made without it.

## Tests

`tests/host_bindings.rs`, three cases, and a control of `tests/handles.rs` turned round;
corpus C36 (R-126, and two witnesses in `examples/generality/platform_operation_bound`).
`scripts/host_binding_mutations.py` undoes eight parts of it, one at a time.
