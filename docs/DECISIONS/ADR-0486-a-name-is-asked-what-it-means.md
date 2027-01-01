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

## Decision

1. **A body knows which of its names are locals.** They are marked once, when a file is lowered, from
   the one scope walk that ADR-0063 wrote (`Body::is_local`). No analysis walks scopes to ask it.
2. **A declaration is looked up through one question**, `Body::declared_path(e)`: the path that an
   expression is, or none where a local holds its first name. `Body::is_a_placeholder(e)` is the
   same question of `todo`. Nothing else turns an expression's spelling into a declaration.
3. **What is declared inside a declaration is named inside it alone.** ADR-0066 said what such a
   declaration sees. Who sees it was left to the file's flat table of names, so the whole file did,
   and any file that imported it. Another declaration that names it is told PW0021, "`g` is declared
   inside `k`, and nothing outside it names it". Two of one name in a file are still PW0024.
4. **A nested declaration sees the names in scope where it is written**, and no longer every name
   that the one around it binds anywhere.
5. **A function that a handler calls reads no signal of the page.** What it names, its own module
   means.
6. **A later binding does not keep an earlier one's `mut`**: `let mut x`, then `use x = 5`, then
   `x = 4` is PW0611.

## How it is held

`tests/spelled_otherwise.rs` gives the locals of whole programs other names: each other's, the names
of the file's own declarations, and the words the language reads somewhere. It then asks the compiler
for everything it says and builds. Nothing but the name may differ. A place that is written tomorrow is
asked too, without the test being told of it.

## Not claimed

- **A file that imports `g` and declares its own `g` at its top is told nothing**: its own is meant.
- **A name in a clause or in a stylesheet's text** is not tried by that test.
- **A query keyed by a computed `let` does not compile.** It is refused now, by name (PW6601), where
  it was keyed by another value.
- **A module's constant in a function that a handler calls does not compile yet** (PW6601, "`m` is a
  constant that its module declares"). ADR-0484 is what reads one.

## Evidence

- `spelled_otherwise.rs`, `names_mean_their_binding.rs` and `nested_scope.rs` in `pw-core`.
- Planted bugs in `name_binding_mutations.py` and `nested_scope_mutations.py`, and in the scripts of
  each analysis that asks.
- `docs/evidence/E14/name-bindings.txt` and `docs/evidence/E10/nested.txt`.
