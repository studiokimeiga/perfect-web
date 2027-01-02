# ADR-0465: a program holds its own tests

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-27.
Milestone: E14. A first slice: pure functions. How it grows to data, readers and
pages is decided here, and built later.

## Context

- **An app's author has no way to test their code.** `pw check` says a program
  is well made. Nothing says it does what its author meant
  (`docs/vision/capabilities.md`, "Testing tools for app authors").
- The project's own tests run Pleris through Rust and through browsers. An
  author has neither.
- What an author wants first is small: a function, what it is given, and what
  it should answer. What they want next is not: that a reader never sees
  another's row. The first must not be written in a way the second has to undo.
- `pw` links no engine, on purpose: a compiler that could run what it compiles
  would be tempted to decide by running. `compiler/pw-conformance` is the one
  place the two meet, for the project's own tests.

## Decision

1. **A test is a declaration, beside the code it is about.**

   ```pw
   test "a name is trimmed" {
       expect tidy("  Ada ") == "Ada"
   }
   ```

   Its name is a sentence that says what should be so. Its body is a
   function's body, with one more statement: `expect`, and what should hold.
   A test sees what its module sees, so a `private` function has tests too. A
   module that only tests others is one like any other.

2. **`test` and `expect` stay names.** `test` begins a declaration only where a
   string follows it, and `expect` is a word of the language only between a
   test's braces. A function, a field or a value may have either name, on a
   clause's next line and before `as` too.

3. **`expect` takes one `Bool`, and the run reads how it was made.** Where it is
   `a == b`, or any other comparison, a miss says what came and what should
   have. Where it is anything else, a miss says `false`. There is no second set
   of words for comparing (`toBe`, `assertEquals`): the language's own are
   checked by types already.

4. **Six rules, each an error where it is written** (`pw check` says them too):
   - a test expects something (PW7101). One that expects nothing passes
     whatever the program does;
   - `expect` is in a test's own body (PW7102): not outside a test, and not in a
     function the test makes, which may run many times or never;
   - a test is named by a plain sentence, one no other test of its module has
     (PW7103). A run names each test, and `--only` picks by name;
   - a test is written at the top level of its file, and declares nothing
     (PW7104). A `fn` with a name, in a body, is a declaration of the whole
     module: one in a test would be in the build;
   - an `expect` says one thing, and ends with its line, or at a `;` (PW7105).
     `expect a == b, "why"` and `expect a == b, a == c` are refused, since what
     followed the comma was dropped and the test passed. So are the ways other languages
     write one, `expect a = b`, `expect(a, b)`, `expect(a).toBe(b)` and
     `expect { a }`, each with the comparison to write;
   - a test answers nothing (PW7106). A `Bool` it works out and drops is most
     likely an `expect` somebody forgot, so it is refused. `let _ =` says that
     it is meant. A `return` or a `?` would leave the test with what is after it
     untried, so it has neither.

5. **`pw test <app path>` runs them.** It checks the program first, whole: a
   test of a program that is refused would be of some other program. Then it
   compiles each test, and runs each.

6. **What each test did is told as what it is**, and only the first is a pass:

   | Told as | What happened |
   |---|---|
   | `ok` | it ran to its end, reached an `expect`, and missed none. An `expect` it did not reach is told beside it, by its line: this run says nothing of that one |
   | `FAILED` | an `expect` did not hold. Each that did not is told, not the first alone |
   | `STOPPED` | the program stopped: a division by zero, calls nested too deep, or no end within what an app's host lets one call do. What it had missed before is told too |
   | `NOTHING` | it ran to its end and reached no `expect`: a loop over nothing, a branch not taken |
   | `NOT RUN` | it could not be compiled, or it reaches what a test is not given yet (decision 12) |

7. **A run that checked nothing is no success.**

   | `pw test` ends with | When |
   |---|---|
   | 0 | every test it ran passed, and it ran at least one |
   | 1 | a test did not pass, the program is refused, or the runner did not finish |
   | 2 | nothing was run: no test in the app, no name with `--only`'s words in it, a command line it cannot follow, or no runner |

   A filter with a spelling mistake is the common way for a build machine to
   say "passed" of nothing. It ends with 2, and says how many tests there were.

8. **A test runs on what production runs.** Each is compiled to a WebAssembly
   component by the lowering, the encoder and the audit that every component of
   the app goes through. It is run by the engine that serves the app
   (`pw-host`), admitted by a contract as every component is, and bounded by
   what the server gives one call. A function that is too slow for a page is
   too slow for its test.

9. **The engine is in a program of its own, `pw-test`**, a file beside `pw`.
   `pw test` compiles, writes the tests to a directory of the run's own, starts
   `pw-test` there, and removes the directory. `pw` still links no engine. Any
   end of `pw-test` that is not 0, 1 or 2 is a run that did not finish, and is
   never a pass.

10. **A test is in no build.** It is checked with its program. Then, in the one
    place where a program that checks becomes one that is built
    (`program::with_preparation`), every test is left out, with whatever is
    written in it: a signal, a query, a function value. So nothing that makes a
    page, a component or a contract is given a test to pass by, and no option
    puts one in. The `pw emit-..` commands that print a part of a build without going
    through that place read each file by `lower::lower_for_a_build`, which leaves
    the same out. A test's component also asks for a capability, `test.report`,
    that only `pw-test` grants, so the server's list of what it grants does not
    admit one.

11. **`expect` is a call to the host.** Each one hands the host both sides, and
    the host compares them, for `==` and `!=`, and writes them as the program
    does: `Card { title: "hi", shape: Box(2, 3) }`. An ordering is the program's
    own answer, since the host has no order for a type. So a component that
    stops half way has still said what it found before. What cannot be handed
    to a host cannot be compared by one (Limits).

12. **A test that performs an effect is not run.** The platform's functions are
    declared with a body that stands for the host's. Compiled into a test, that
    body answered: `clock.now()` was 0, and a line of the log went nowhere.
    So `pw test` asks what the checker inferred the test to perform. If that is
    anything, the test is `NOT RUN`, and says which effect and by what. A query
    and a predicate are not run either, called, read by `query` or reached
    through a function: the host asks things before it runs one, and a test's
    host would not have.

## What a run prints

From runs on 2026-12-27. The paths are as printed.

A failure and a stop (the end of the run was `5 of 7 tests did not pass`, exit
1):

```text
  FAILED  it loops
            greet.pw:53  expect n < 2
              came      2
              expected  < 2
              2 of the 3 times it was reached; the first is shown
  STOPPED it divides by nothing
            greet.pw:64  the program stopped: division by zero
              it had passed line 65's `expect`
```

No test by those words (exit 2):

```text
no test's name has "zzz" in it, of 7 tests, so nothing was checked
```

A pass that did not come to one of its `expect`s, and a function that calls what
does not compile (exit 1):

```text
  ok      one of two (line 23's `expect` not reached)
  NOT RUN same
            w.pw:17  in `same`, which the test reaches: `==` on `Option<Int>` does not compile outside an `expect` yet: `match` on it
```

A table, a query and the clock, each reached from a test (exit 1):

```text
  NOT RUN a table
            book.pw:147  it performs `database.read<Entries>`: `Entries.all` performs it. A test has no table, no signed-in user, no clock and no log: give a function the value it needs, and test that
  NOT RUN a query
            book.pw:155  it reads the query `Latest`, and a test runs none yet: move what it computes into a function, and test that
  NOT RUN the clock
            e.pw:12  it performs `clock.read`: `clock.now` performs it. A test has no table, no signed-in user, no clock and no log: give a function the value it needs, and test that
```

`pw test examples/tested`, whose tests all pass (exit 0):

```text
examples/tested/guests.pw
  ok      a name is trimmed
  ok      spaces alone are no name
  ok      a name that is too long says by how much
  ok      who brings nothing is found

4 tests passed
```

## How it grows, without changing what is written today

A test that reaches a table, a reader or a query is `NOT RUN` today, and never
passes. So giving a test more can turn a `NOT RUN` into a run, and cannot change
what a test that passes says.

What grows is what the host of tests answers, and what a test may ask it for.
The declaration, `expect`, the five outcomes and the exit codes stay. The names
below are a sketch, to be ruled on with the slice that builds them:

```text
test "an entry is its author's to remove" {
    let ada = reader("ada")
    let ben = reader("ben")
    let number = ada.runs(sign("hello"))
    expect ben.runs(remove(1)) == Err(NotYours)
    expect List.length(ben.reads(Latest(10))) == 1
}
```

- **Tables.** `pw-test` gives each test the in-memory tables of
  `runtime/pw-table-memory`, through the gate the server's go through (ADR-0385,
  ADR-0386). Each test starts with them empty and no test sees another's. The
  program's own commands fill them, so no second way to write a row is needed.
- **A reader, and another.** The host already takes the caller of each call, as
  a value (`tables::Caller::User`). A test names two, and runs the same command
  as each. That is how it proves a row is not the other's: by the gate that
  holds it in production, not by a copy of its rule.
- **Queries, commands and predicates** are components of the app's own build.
  A test asks the host to run one, and the host does what it does for a
  request: it asks the command's predicates first (`engine::Predicates`), and
  gives the component its own contract, not the test's. So a refusal in a test
  is the refusal a reader would get.
- **The clock** is the test's to set. A test that has not set it is not given
  one.
- **A page.** The host renders the page for a reader, as the server does, and a
  test expects something of the document: a heading's text, a control that is
  there or not. A press goes by the handler the page names. What needs a real
  browser (focus, layout, a script's own timing) stays out, and is said to be.

What a test needs of the program's build is then the build. `pw-test` reads one
beside the tests, which is why the runner takes a directory and not a file.

## Why not

- **The compiler's JavaScript backend under node** (`backend/js_pure.rs`). It is
  there today, needs no engine, and `pw` could call it. But a server's functions
  do not run on it, it covers pure functions alone, and an author would need
  node. It would be thrown away at the first table. In the long run the engine
  is right, so it is what the first slice uses. A function the browser runs is
  the exception, under Limits.
- **The engine inside `pw`.** One file less to ship. It makes every `pw check`
  carry an engine, and it ends the rule that the compiler does not run what it
  builds.
- **`expect(a).toBe(b)`, or `assert_eq(a, b)`.** A second vocabulary, and one
  that is easy to call with its sides the wrong way round. `expect a == b` is
  checked as the comparison it is.
- **An attribute on a function, or a name in place of a sentence.** A test is
  called by nothing, so its name need not be one a program can write.
- **Tests only in files of their own.** A private function could then have none,
  since `private` is not importable (ADR-0324). Whoever wants a file of tests
  can write one.
- **Tests in a build, with an option that takes them out.** The option is then
  what stands between a test and a reader.
- **Ends with 0 when there is nothing to run**, as many runners do. It cannot be
  told from a pass by whatever reads the exit code, and that is what reads it.
- **Stop at the first miss.** The second is often what explains the first.

## Limits

- **Pure functions only.** No table, reader, query, resource, subscription,
  predicate, clock or log: each is `NOT RUN`, by name. A command, a view, a page
  or a query that `requires` a predicate, called in a test, is refused by
  `pw check` as it is in any function, and then no test of the program runs.
  A test that holds markup, `<Counter />` too, is refused by `pw check`, as a
  function that holds some is (ADR-0472): PW5055 where the markup stands, or
  PW5047 where it is compared.
- **A function the browser runs is tested as the server would run it.** The two
  backends share one lowering, and the project holds them to the same answers
  (`pw-conformance/tests/javascript.rs`). An author's test does not run the
  JavaScript.
- **A test cannot expect a stop.** That a function divides by zero is told as
  `STOPPED`, and there is no way to say it should.
- **The backend's own gaps are a test's too**: what `pw build` cannot compile, a
  test cannot run. It says which construct.
- **The left side of an `expect` is read first, and typed on its own.** So
  `expect None == found(x)` is `NOT RUN`, as is one with `[]`, `Ok(..)` or
  `Err(..)` on its left, and the run says to write that side on the right.
  `expect found(x) == None` runs.
- **`==` compares more in an `expect` than in a function.** The host compares
  records, cases, lists and options, which the backend does not (ADR-0043). So
  `found(x) == None` in a function's own body does not compile yet, and an
  author who moves a comparison out of a test meets that. The run names the
  function and its line, in its own file.
- **Some values cannot be compared at all yet**: a function; a `()`, but for
  one a result holds, as in `Ok(())` (ADR-0485, 2026-12-31); a record of no fields; and a record or a case of a type
  that is given another, `Held<Int>`. An `expect` of one is `NOT RUN`, and says
  which. An opaque type is compared as what it is made of, `Money<USD>` too,
  where that is one value: one made of a list or a set, `opaque type Ids =
  List<Int>`, is `NOT RUN`, as is one made of its own argument.
- **An `expect` that was not reached does not fail a test** that reached
  another. The `ok` line says it, and the count of passes does not. An arm of
  two cases, `Box(1, _) | Dot => expect ..`, holds one `expect`, which either
  case reaches.
- **The checker reads a test with the program.** What is written in one is held
  to every rule, and a test can so refuse a program that would build without it.
- **A long value that differs in one place is shown whole.** Nothing points at
  the place. Characters that take no room, a zero-width space among them, are
  printed as they are, so two strings may look the same and differ. A control
  character, in a value or in a test's name, is printed escaped: no name prints
  a line of its own.
- Tests run one after another, in one process. No time is told. What a call may
  use is one amount for the whole test, not for each `expect`.
- The limits of a call are written twice, in the server and in `pw-test`. A test
  holds them equal.
- `pw-test` must be a file beside `pw`. Where it is not, the run says how to
  build it, and ends with 2. Nothing packages the two together yet.
- **`pw test` knows no project file yet.** ADR-0459 gives an app one, which
  names its sources, and is not merged as this is written. `pw test` has no
  second way to find them: `files` in `test_command.rs` is one line, which asks
  the function `pw build --dist` asks. When that function reads a project file,
  this line takes its list, and `pw test DIR` tests the program that
  `pw check DIR` checks. A project may also name the schema its tables were
  released with. `pw test` holds a program to none today, and is to be given
  that one in the same change, so that the two commands refuse the same
  programs.

## Next

1. In-memory tables, a reader and a second reader; then queries, commands and
   predicates.
2. What a page shows a reader.
3. A test that expects a stop, and where two long values differ.

## Acceptance

- `compiler/pw-syntax/src/grammar.rs`'s tests: what is a test, and what stays a
  name.
- `compiler/pw-core/tests/author_tests.rs`: each rule, and beside it a program
  it leaves alone.
- `runtime/pw-test`'s own tests: when two values are the same, how each is
  written, that a test is given what the server gives a call, and that a node
  with the server's grants does not admit a test's component.
- `compiler/pw-cli/tests/author_tests.rs`, through the two binaries: every
  outcome and every exit code, with what it prints; a build of the guestbook,
  and what each `pw emit-..` makes of it, byte for byte the same with tests and
  without, the tests holding a signal, a query, a loop and a function value,
  and, for the commands that print a program that does not check, a handler and
  markup; and that a run leaves nothing behind.
- `scripts/author_tests_mutations.py`: 71 mutants, among them "a failing test is
  reported as passing", "no tests ran is a success" and "a build is made of the
  program with its tests".
- `examples/tested`, an app with tests beside its code.

`just e14-author-tests` runs all of it and records it in
`docs/evidence/E14/author-tests.txt`.

Recorded on 2026-12-27: every test passes, and 71 of 71 mutants are killed. The
whole suites of the parser, the compiler, `pw`, `pw-test` and `pw-conformance`
were a run of their own on the same code, which passed and is not in that file.
