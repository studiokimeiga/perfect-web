# Why Pleris

Pleris is a language for web apps, and a compiler and a server for it. You
write the data, the server's reads and writes, and the pages in one
language. The compiler then refuses programs with whole classes of bugs that
TypeScript, React, Next.js and Svelte let through to production.

This page shows what it refuses, with the decision records (ADRs) behind
each refusal, and then what it does not do yet. Every example on it is
compiled by a test, so what it says the compiler does is what it does.

## What the compiler refuses

### A user's data in a cache everyone shares

In Next.js, one wrong `revalidate` or a missing `cookies()` call can cache
one user's cart and serve it to the next visitor. In Pleris a query says
whose data it returns (`public`, `session` or `user`), and a session's data
cannot sit in a shared cache:

```pw fails=PW5001
module cart

import capability.{ Session, SessionId }

type Cart = Cart { items: Int }

fn cart_of(s: Session<SessionId>) -> Cart !{ database.read<Cart> }
    host "shop:data/carts#get"

session query MyCart(session: Session<SessionId>) -> Cart
    freshness     0.seconds
    consistency   read_your_writes
    cache         shared
    key           session
    concurrency   one_per_key
    on_key_change cancel
    timeout       2.seconds
{
    cart_of(session)
}
```

```text pw-check
error: [PW5001] `MyCart` is Session<SessionId> and declares a shared cache
  --> cart.pw:13:5
   |
10 | session query MyCart(session: Session<SessionId>) -> Cart
   |                      --------------------------- `session` is Session<SessionId>, so what `MyCart` makes from it is too
...
13 |     cache         shared
   |     ^^^^^^^^^^^^^^^^^^^^ `MyCart` is Session<SessionId> and declares a shared cache
   |
   = note: A shared cache may contain only `Public` values, because every user reads it. The cause chain: `MyCart` materializes its parameter `session`, which is labeled `Session<SessionId>`, and `Session<SessionId>` does not flow into `Public` — so one user's value would be served to another. A key naming the reader does not make it shareable: an entry only that reader can hit gains nothing from a shared cache, and puts their value where every reader's is held (ADR-0128).
   = help: make the cache private, which stores per session
```

The label follows the value through calls, branches and returns (ADR-0128,
ADR-0129, ADR-0252, ADR-0282).

### Rendering that reaches the database

A React component can fetch in its body, in an effect, or in a helper three
calls down. In Pleris a `view` declares an empty effect row, `!{}`, and the
compiler checks the claim through every call it makes:

```pw fails=PW0401
module menu

type Item = Item { name: String }

fn items() -> List<Item> !{ database.read<Item> }
    host "shop:data/items#all"

view Menu() !{} {
    let all = items()
    <ul>
        {#each all as item (item.name)}
            <li>{item.name}</li>
        {/each}
    </ul>
}
```

A page reads data only through a declared `query`, which has a key, a cache
policy and a timeout (charter §7.4, §7.5). The [tour](tour.md) shows how.
The check looks in an `{#each}` head too (ADR-0345).

### A function that says it is pure and is not

An effect row is a claim the compiler holds a function to. A helper that
reads the clock makes every caller that claims purity wrong:

```pw fails=PW0400
module stamp

import clock

fn stamp() -> Int {
    clock.now()
}

fn label() -> Int !{} {
    stamp()
}
```

### A case forgotten

A sum type's cases are checked in every `match`, as in Rust or Elm, and a
misspelt case is a case the type lacks, never a catch-all binding:

```pw fails=PW0305
module shapes

type Shape =
    | Circle(Int)
    | Square(Int)
    | Point

fn area(s: Shape) -> Int !{} {
    match s {
        Circle(r) => 3 * r * r,
        Square(side) => side * side,
    }
}
```

### A link to nowhere

Every internal link is matched against the program's routes (ADR-0160):

```pw fails=PW5009
module site

page Home() {
    route "/"

    view {
        <title>Home</title>
        <main>
            <a href="/abuot">About us</a>
        </main>
    }
}

page About() {
    route "/about"

    view {
        <title>About</title>
        <main>
            <h1>About us</h1>
        </main>
    }
}
```

### A form control nobody can name

A control a screen reader cannot announce is refused (ADR-0141), as are
invalid nesting, a duplicate `id` and a page without a `<title>`:

```pw fails=PW5014
module search

page Search() {
    route "/search"

    view {
        <title>Search</title>
        <main>
            <input type="text">
        </main>
    }
}
```

### A secret rendered into the page

A Next.js server component can hand any value to a client component, and
React writes it into the page every visitor of it downloads. In Pleris a
secret is labelled where it is made, and the label follows it to the page:

```pw fails=PW5003
module checkout

import secrets
import capability.{ Secret, Payments }

page Checkout() {
    route     "/checkout"
    placement origin

    let key: Secret<Payments> = secrets.payments()

    view {
        <title>Checkout</title>
        <pay-button api_key={key} />
    }
}
```

```text pw-check
error: [PW5003] `key` is Secret<Payments> and is rendered into markup
  --> checkout.pw:14:30
   |
10 |     let key: Secret<Payments> = secrets.payments()
   |     ---------------------------------------------- `key` becomes Secret<Payments> here
...
14 |         <pay-button api_key={key} />
   |                              ^^^ `key` is Secret<Payments> and is rendered into markup
   |
   = note: Markup is sent to the browser. Secret<Payments> may exist only in the origin world, so rendering it moves it across a boundary it may not cross — the value is in the HTML whether or not anything reads it.
   = help: perform the privileged operation on the origin and render only its result
```

### An old answer shown for a new question

A search box that fetches as its reader types can show the answer to an
earlier word, when that answer arrives last. In Pleris a page's signal
can key a query, which the page reads again whenever the signal changes,
and the query must say what happens to the read for the old key:

```pw fails=PW5309
module find

type Item = Item { id: String, name: String }

fn matching(term: String) -> List<Item> !{ database.read<Item> }
    host "shop:data/items#search"

public query Search(term: String) -> List<Item>
    freshness   30.seconds
    consistency snapshot
    cache       shared
    key         term
    timeout     2.seconds
{
    matching(term)
}

page Find() {
    route "/find"
    cache private

    signal term: String = ""

    let found = query Search(term)

    view {
        <title>Find</title>
        <main>
            <input type="search" aria-label="Search" bind:value={term} />
            <ul>
                {#each found as item (item.id)}
                    <li>{item.name}</li>
                {/each}
            </ul>
        </main>
    }
}
```

```text pw-check
error: [PW5309] `term` keys `found`, and `find.Search` declares no `on_key_change`
  --> find.pw:24:30
   |
22 |     signal term: String = ""
   |     ------------------------ `term` is declared a signal here
23 |
24 |     let found = query Search(term)
   |                              ^^^^ `term` keys `found`, and `find.Search` declares no `on_key_change`
   |
   = note: When the signal changes while the old key's read is in flight, that read is stale work. The query says what it does: `cancel` stops it, `supersede` lets it finish and drops its answer, and `keep` lets it finish and asks for the new key after it. In none is an old key's answer shown for the new one (ADR-0152).
   = help: declare `on_key_change cancel | supersede | keep` on `find.Search`
```

Whichever it declares, the server applies only a page's latest read, so
an old key's answer is never shown for the new one (ADR-0152).

### And more, each with a code

A button that sends a command its reader may not run (ADR-0307), a command
a page can send twice without saying how a repeat is answered (ADR-0154),
both shown in [errors](errors.md); an unchecked cast of outside data; a
failure left unhandled. The [diagnostic codes](diagnostics.md) list all of
them, from the compiler's own registry.

## What it does not do yet

Pleris is a research project, and these are true today (2026-12-27):

- **Your app's tables live in memory unless you name a database.** The
  development server serves the tables a program declares, and their rows
  are gone when it stops. Given a PostgreSQL database
  (`PW_TABLES_DATABASE_URL`), it keeps them there (ADR-0397). No other
  database is behind them yet. The reference apps' feed and store still
  read and write through data layers written in Rust
  (`host "feed:data/posts#timeline"`, ADR-0218), until their data is
  declared too.
- **A page can ask only the server's predicates.** A predicate you give a
  body, in Pleris, can be required by a command or a query (ADR-0395), and a
  page cannot ask it yet (PW6925), nor one with parameters (PW0629). One
  without a body, such as `SignedIn`, is answered by the server, and the
  development server knows that one and three of the reference apps' by name
  (ADR-0302).
- **Whose a value is, is not followed through a table.** A command can copy
  one reader's row into a table that everybody reads, and the compiler does
  not object: each table says for itself whose its rows are (ADR-0129). A
  table only the platform writes, such as a payment provider's, is not asked
  who may read it either (ADR-0462).
- **Sign-in through a real provider is new.** On your machine it is a
  development provider (ADR-0258). A deployment names an OpenID Connect
  provider (ADR-0450), and no one has signed in through Google with it yet.
- **One server in production.** Two servers on one database do tell each
  other's open pages of a change (ADR-0369, ADR-0440), and tests hold them to
  it, but the production setup is one machine (ADR-0447).
- **Little project tooling.** `pw new` writes an app to start from. Through
  `pw lsp` an editor shows what `pw check` says, says what a name is, goes to
  where it is declared and formats a file. It completes nothing yet, and no
  editor has been tried with it (ADR-0459).
- **Some programs that make sense cannot be built.** A `<title>` that reads
  a signal and a computed list in an `{#each}` are two. The compiler says so
  (PW6601) and does not guess. [The tour's last section](tour-pages.md#what-cannot-be-built-yet)
  shows more, in programs the guide's test compiles.
- **Missing features**: offline and real-time collaboration, i18n,
  background jobs beyond a scheduled command (ADR-0334), and charts.
  `docs/vision/capabilities.md` keeps the full matrix.

## Where to go next

- The [language tour](tour.md): the language, one topic at a time.
- The [tutorial](tutorial.md): a guestbook with sign-in, built end to end
  and run on the development server.
- The [diagnostic codes](diagnostics.md).
