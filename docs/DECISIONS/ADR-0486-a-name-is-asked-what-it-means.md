# ADR-0486: a name is asked what it means, never how it is spelled

**Date:** 2027-01-01. **Status:** accepted. Completes ADR-0063, ADR-0066 §1 and ADR-0310.

## Question

ADR-0063 gave each use of a name one binding, and ADR-0310 held every analysis to it. Each analysis
still decided for itself whether a name was a local. Is there one answer, and does each ask for it?

## What it was

Each place that looked a declaration up by how an expression was spelled had its own guard against
a local of that name, in one of several forms, or had none. So the name that an author gave a local could
change what the program did, or whether it compiled. This built, and showed the wrong thing:

```pw
let shop = "{shop}x"          // a page's parameter, bound again
let q = query ShopOf(shop)    // `{name}!`: `/p/one` showed `one!`, where it should show `onex!`
```

Each of these was run with the compiler before this change:

| a program | what it did |
|---|---|
| a query's key names a `let` that hides the page's parameter | built, and asked for the parameter |
| `fn seven(a) { a + m }` reads its module's `let m = 7`, and a handler of a page with a `signal m` calls it | built, and added the signal |
| `h` calls `g(1)`, and a `fn g` is written inside another function `k` | built, and called `k`'s |
| a file imports `g`, and declares a `g` of its own inside `k` | built, and called the one inside `k` |
| `let add = ..` in a handler, and `match add(1)`, where the module has a `command add` | refused, as a command's answer |
| `fn f(todo: Int) -> Int { todo }`, or `let todo = a + 1` and then `todo` | refused, as a body not written yet |
| a page with a `signal a`, then `let a = query X()` | built, and showed the signal |
| a page's parameter `theme`, beside a view that reads a `signal theme` the device keeps | built, and showed the signal in both places |
| a view that is given `a`, and provides a module's `signal a` to the views in it | built, and showed what it provides in both places |
| `let who = query Me(..)` in a page with the parameter `who`, and `<stream query={Orders(who)}>` | built, and asked for the orders of the `who` in the address |
| a page whose view reads `let worded = "{slug}!"` | built, and answered 404 to every request |
| `fn outer(k: Int, Placed: Status)`, and a function inside it that matches on `Placed`, where `Status` has a case of that name | built, and read the case: 1, where 5 is right |
| `let None = 4`, or an `Ok` or an `Err`, and then a `match` whose arm is `None =>` | refused: "`None(..)` is not a case of the scrutinee" |
| `optimistic Cart() as now => with_one(now)`, on a command with the parameter `now` | built, and showed what it makes of the parameter, until the server answered |
| `let id = query Which(id)` and then `query Item(id)`, in a cached document with the parameter `id` | built, and was not made again when the item that it shows changed |
| a view that shows its module's `let docs`, or hands it to a query or another view, in a page with the parameter `docs` | built, and showed the parameter |
| a view that loops over its module's `let docs: List<String>`, in such a page | built, and answered 404 to every request |
| a button that reads its module's `let m` and calls a `fn g(a) { a + m }` of the page, whose `signal m` stands after the markup | built, and read the signal for both |
| `fn on(a) { a + step }`, which reads its module's `let step = 7`, and a handler calls it that reads a page's `step` | built, and added the page's |
| a view with a `signal n`, and a `fn g(a) { a + n }` in it that its button calls | built, and a press read nothing |
| `{#if s == Placed}`, where `Placed` is a parameter, and `{#if s == r.Placed}`, where it is a field | refused, as a test of the case |

## Decision

1. **A body knows which of its names are locals.** They are marked once, when a file is lowered, from
   the one scope walk that ADR-0063 wrote (`Body::is_local`). No analysis walks scopes to ask it.
2. **A declaration is looked up through one question**, `Body::declared_path(e)`: the path that an
   expression is, or none where a local holds its first name. `Body::is_a_placeholder(e)` is the
   same question of `todo`. Nothing else turns an expression's spelling into a declaration. So is a
   case: `Placed` of `fn outer(Placed: Status)` is its value, and a pattern names a case always, since
   no local is one.
3. **What is declared inside a declaration is named inside it alone.** ADR-0066 said what such a
   declaration sees. Who sees it was left to the file's flat table of names, so the whole file did,
   and any file that imported it. Another declaration that names it is told PW0021, "`g` is declared
   inside `k`, and nothing outside it names it". A function is a member of its first parameter's type
   there alone too: `n.bump` outside `k` is PW0610. Two of one name in a file are still PW0024.
4. **A nested declaration sees the names in scope where it is written**, and no longer every name
   that the one around it binds anywhere.
5. **A function that a handler calls reads nothing of the page because it is spelled so.** What it
   names, its own module means. One that is written in the page, or in a function there, means what
   the page's own code means where it stands. A signal that it means is carried by the button, whether
   or not the handler reads it itself, and whichever function calls this one: a function that stands
   before a signal may call one that stands after it, which reads it. But one that calls itself, one
   that returns before its last line and a function value (`n => g(n)`) are given nothing of the page
   yet, nor is what they call: each such read is refused as "not bound here". So is a read of an
   answer or a parameter that the handler does not read itself. What a function around it binds is
   not handed to it yet: that is refused. A handler's own code means what stands before its markup,
   so it can mean its module's `m` and call a function that means the page's: each is read as its
   own, or is refused.
6. **A later binding does not keep an earlier one's `mut`**: `let mut x`, then `use x = 5`, then
   `x = 4` is PW0611.

7. **A page holds each of its values under a name of its own.** Its plan, its templates, its handlers'
   captures and the browser all find a value by name: what a query answers, a signal, one that it
   provides, one that the device keeps. The name is the one written. Where another value of the page is
   held under that one already, or its parameter has it, it is one that no source can write,
   `shop~own2`, as a view's signal has (ADR-0144) and a layout's query has (ADR-0303). What markup means by a name is the last that the body
   around it gave the name to **before the markup**, and what its module declares where there is none. A
   handler in it reads and changes the same one, and a `<stream>` in it is asked with the same one: a
   parameter, or an answer, which is refused (PW6601), since a host asks a stream with neither an
   answer nor a signal yet. What a command shows before the server answers
   (ADR-0122) is told to the value under the name that the page holds it by. `page_names.rs` is the one
   place that decides this. A name that none of the body's own code bound is its module's, in a view
   and a layout too, and markup that shows one is refused until ADR-0484 reads it.
8. **A page's view reads no value that the page computes** in a `let` or a `use`, and none that is a
   function value (PW5058), and is told where it does. A host runs a page's queries and no code of its
   body, so nothing held that value. To build it is a decision of its own. **The build tells it, and not the language's rules**: the examples of
   right programs in `examples/generality` have such a page, which means what it says. `pw check`
   tells both, as it does of everything that is not built.
9. **A refusal tells a name as its author wrote it**, `shop` and not `shop~own2`. A text that it
   quotes stands as it is.
10. **A `provide` names its module's signal**, whatever the body calls a value: `provide theme = theme`
   gives that signal the body's own `theme`.
11. **The name in `optimistic Cart() as now => ..` is the value shown**, whatever the command's
   parameters are called.
12. **The dependency graph names a parameter in a key, and says of a local what its `let` makes it
   of**: `let a = query Which(id)` and then `query Item(a)` is there as `Item(Which(id))`. A host finds
   which entries a change reaches by the parameters in those keys, and takes what it does not know for
   any of them. So a local's name is in no key, and two locals are two keys, which `pw diff` tells a
   reviewer of (ADR-0149). Of a signal, a `let mut`, and what a function is given or an arm binds, a
   key says `_`, any, as `invalidates_on` says it, and so it does of a `let` that takes more than 160
   characters to say.

### Considered

- **Refusing two values of one name in a page.** A page's parameter would then depend on what every
  view it uses reads from every module. Who writes the view could break the page by adding a signal.

## How it is held

`tests/spelled_otherwise.rs` gives the locals of whole programs other names: each other's, the names
of the file's own declarations, and the words the language reads somewhere. It then compares what the
compiler tells, and what it builds: the components, the templates, the handlers, each page's plan, what
it computes and what it speculates, the modules, the contracts and the graph. In what is told, nothing but
the name may differ. A place that is written tomorrow is asked too, without the test being told of it.

What is built is compared by which value each name is, and not by the name (`tests/told_apart`): the
page's first parameter, its second signal, the row of the loop at part 5, the payload of an arm. Each
handler is written into the element that it is on, with what it captures, reads and sets told so too. Two
values that swap their names must come to the same page, and a handler that sets the other signal, or a
part that reads the other loop's row, does not. Every program written for the test must build, or be one
of the two that are refused on purpose.

At first each name was left out of what was compared, wherever it stood. Three reviews found faults
behind that, which the test called the same. So what is compared is tested too:
`tests/everything_built_is_compared.rs` changes each value in what is built of those programs, one at a
time, over 18,000 times: a name to each other that stands in such a place, a number, a word of a module, an
entry left out. Each must be told otherwise. A fourth review found a fault that no one change shows: two
values of a page that a host computes by one path, where the name that tells them apart was not made. So
each name that the compiler made for a plan is taken back too, in all that is built at once. A fifth
found that two locals of one name had each kept the other from being asked, and that no small program had
a view, or a called function, naming its own module's value.

These are not told as they are written: a local's name, which is what the test is about; a handler's
identity, a hash of its source, which is told by the handler that it finds; the order of what has none,
such as the rows that a plan lists; and a template's `schema`, a hash of the template as it is written,
which is compared.

`tests/fixtures/spelled_pairs` has a small program for each place that the larger ones do not reach, with
what it is told.

`scripts/name_places_mutations.py` makes each call of the three questions answer, in turn, as if no local
had the name, and a test must fail. It reads the calls from the source. The first time that it was asked,
48 of them were noticed by nothing, and the programs written for them found the last three rows above.

`tests/each_value_under_its_own_name.rs` builds a page for each pair of values that can have one name,
and renders it as a host does.

## Not claimed

- **A file that imports `g` and declares its own `g` at its top is told nothing**: its own is meant.
- **A name in a clause or in a stylesheet's text** is not tried by that test, and neither is a page's or a
  view's parameter: an address, or each use of the view, names it too. Locals are given the names of those.
- **A query keyed by a computed `let` does not compile.** It is refused now, by name (PW6601), where
  it was keyed by another value.
- **A module's constant in a function that a handler calls does not compile yet** (PW6601, "`m` is a
  constant that its module declares"). ADR-0484 is what reads one.

## Evidence

- `spelled_otherwise.rs`, `each_value_under_its_own_name.rs`, `names_mean_their_binding.rs` and
  `nested_scope.rs` in `pw-core`.
- Planted bugs in `name_binding_mutations.py`, `name_places_mutations.py` and
  `nested_scope_mutations.py`, and in the scripts of each analysis that asks.
- `docs/evidence/E14/name-bindings.txt` and `docs/evidence/E10/nested.txt`.
