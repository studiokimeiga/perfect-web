# A tour of Pleris, part 3: pages

[Part 1](tour.md) covered the language and [part 2](tour-server.md) data
on the server. This part puts them on pages: routes, markup, state in the
browser, forms, layouts and navigation.

Markup is HTML with blocks, as in Svelte. A page is rendered on the server
as plain HTML, readable with JavaScript off, and then *resumed* in the
browser: the browser attaches the page's handlers without running the page
again (charter §8.5).

## Pages and routes

```pw
module shop.pages

opaque type StoreId = String

page Home() {
    route "/"

    view {
        <title>Stores</title>
        <main>
            <h1>Stores</h1>
            <a href="/stores/blue-bottle">Blue Bottle</a>
        </main>
    }
}

page StorePage(id: StoreId) {
    route "/stores/{id}"

    view {
        <title>Store</title>
        <main>
            <h1>Store {id}</h1>
            <a href="/">All stores</a>
        </main>
    }
}
```

- A page's parameters come from its route: `{id}` names `id`. A route
  names each parameter once (PW0340), and a path parameter is text: a
  `String`, or an opaque type over one (PW0621).
- Every link is matched against the program's routes (PW5009).
- A page with a route has a `<title>`, first in its view (PW5029).
- An `<img>` has an `alt`: what it shows, or `alt=""` if it shows nothing
  a reader needs (PW5053, [errors](errors.md#an-image-with-no-alt)).

**Query parameters** are declared in the route, after `?`, and are optional
by type (ADR-0309):

```pw
module shop.search

page Search(q: Option<String>) {
    route "/search{?q}"
    cache private

    view {
        <title>Search</title>
        <main>
            <form method="get" action="/search">
                <label>Find <input type="search" name="q" /></label>
                <button>Search</button>
            </form>
            {#match q}
                {:Some(text)}
                    <p>You searched for {text}.</p>
                {:None}
                    <p>Nothing searched yet.</p>
            {/match}
        </main>
    }
}
```

A link or a `GET` form may give only the parameters the route declares
(PW5050).

The way markup is laid out in your source is not part of the page. A run of
white space with a line break in it is one space, and nothing at all where text
can never be shown, such as between the rows of a table. Inside `<pre>` and
`<textarea>` every character is kept, and so is a value: text that has to keep
its line breaks under `white-space: pre-line` is written as one,
`{"first\nsecond"}`.

## Markup blocks

```pw
module shop.menu

type Item = Item { id: String, name: String, price: Int, sold_out: Bool }

type Panel =
    | Shut
    | Menu
    | Help

view Row(item: Item) {
    <li>
        <span>{item.name}</span>
        {#if item.sold_out}
            <span class="sold-out">Sold out</span>
        {:else}
            <span>{item.price} cents</span>
        {/if}
    </li>
}

page MenuPage() {
    route "/menu"
    cache private

    signal panel: Panel = Panel.Menu
    signal items: List<Item> = [Item { id: "1", name: "Espresso", price: 350, sold_out: false }]

    view {
        <title>Menu</title>
        <main>
            {#match panel}
                {:Shut}
                    <p>Closed.</p>
                {:Menu}
                    <ul>
                        {#each items as item (item.id)}
                            <Row item={item} />
                        {/each}
                    </ul>
                {:Help}
                    <p>Ask at the counter.</p>
            {/match}
        </main>
    }
}
```

- `{#if c} .. {:else} .. {/if}`: `c` is a `Bool`, or a list or a string
  tested for being non-empty. A number is not a condition (PW0609): write
  `count > 0`.
- `{#each items as item (item.id)}`: every list is keyed by a field of its
  rows (PW5011), so a row keeps its place as rows come and go. There is no
  index variable (PW0016). The list is read by path (a signal, a query's
  result, a field): a computed list [cannot be built yet](#what-cannot-be-built-yet).
- `{#match v} {:Case} .. {/match}`: one arm a case, every case handled.
- `view Row(item: Item)`: a view takes props and renders markup. It is
  used as an element, `<Row item={item} />`, and composed in place.
- `<Price label="Tea" cents={350} sale />`: a prop is given a value by its
  name, as `item={item}` is, or one written there: text, a whole number,
  `true` or `false`. `sale` alone is `sale={true}`.

## State in the browser: signals and handlers

```pw
module shop.counter

page Counter() {
    route "/counter"
    cache private

    signal count: Int = 0

    view {
        <title>Counter</title>
        <main>
            <p>Pressed {count} times.</p>
            <button type="button" on:press={() => count = count + 1}>Press</button>
            <button type="button" on:press={() => count = 0}>Reset</button>
        </main>
    }
}
```

- `signal count: Int = 0` is the page's own state. Only a handler changes
  it (PW5300), and the parts of the page that read it are rendered again.
- `on:press` is a click, a tap or Enter on the button. The events are
  `press`, `submit`, `input`, `keydown`, `change` and `close`; `on:click`
  does not exist:

```pw fails=PW5022
module shop.click

page Clicker() {
    route "/clicker"
    cache private

    signal count: Int = 0

    view {
        <title>Clicker</title>
        <button type="button" on:click={() => count = count + 1}>Press</button>
    }
}
```

A handler that calls a command matches on its answer, as the
[tutorial](tutorial.md) shows: `match post(text) { Ok(_) => draft = "",
Err(_) => () }`. The answer says whether the command committed; the new
data comes through the page's queries.

A signal can be read in a part of the page, but not in a `<title>`: `pw
check` and `pw build` both refuse it
([what cannot be built yet](#what-cannot-be-built-yet)). A part may compute a value
from two signals, as in `{a + b}`, which the section below shows.

## Forms and `bind:value`

```pw
module shop.note

import String

page Note() {
    route "/note"
    cache private

    signal note: String = ""

    view {
        <title>Note</title>
        <main>
            <label>Your note <textarea bind:value={note}></textarea></label>
            <p>{280 - String.length(note)} characters left</p>
            <button type="button" disabled={String.length(note) == 0} on:press={() => note = ""}>Clear</button>
        </main>
    }
}
```

- `bind:value={note}` keeps a `String` signal and an `<input>` or a
  `<textarea>` equal. It binds strings only: there is no checkbox binding
  yet, and a `<select>` marks its `selected` option instead (PW5036).
- Every control has a label (PW5014).
- A form that changes data submits through a handler,
  `<form on:submit|prevent={() => ..}>`. A plain `<form method action>`
  must go where something answers that method (PW5041): a page answers
  `GET`.

## Styling a page

A `<style>` holds CSS, written as in any HTML page (ADR-0464). What changes
with a value is a class, and the stylesheet has a rule for each:

```pw
module shop.opening

page Opening() {
    route "/opening"
    cache private

    signal open: Bool = true

    view {
        <title>Opening hours</title>
        <style>
            main > p { color: dimgray }
            .open { color: darkgreen; font-weight: 700 }
            @media (min-width: 40rem) { main { padding: 2rem } }
        </style>
        <main>
            <p class={if open { "open" } else { "shut" }}>9 to 5</p>
            <button type="button" on:press={() => open = !open}>Change</button>
        </main>
    }
}
```

No value goes into the stylesheet itself: one could restyle the page and
read out what it shows, and no escaping prevents it. Braces that are no CSS
are refused:

```pw fails=PW5023
module shop.accent

page Accent(color: String) {
    route "/accent/{color}"
    cache private

    view {
        <title>Accent</title>
        <style>
            h1 { color: {color} }
        </style>
        <main>
            <h1>Accent</h1>
        </main>
    }
}
```

- An element can be given whole declarations as its `style`, `style={css}`,
  which is escaped as one. A signal chooses a class, and no `style`.
- A `<style>` in a view applies to the whole page, not to the view alone.
- What a stylesheet loads, with `url(..)` or `@import`, is at a path of your
  own site (PW5052).

Styles that pages share go in a file, and so does a font. A build puts each
beside the pages under the name you give it:

```sh
pw build --dist dist --asset styles/shop.css=shop.css --asset fonts/shop.woff2=shop.woff2 examples/shop/app.pw
```

A page links to the stylesheet by its name, and a stylesheet, that one or a
`<style>`, to the font by its own:

```text
<link rel="stylesheet" href="/shop.css" />

@font-face { font-family: Shop; src: url(/shop.woff2) format("woff2") }
```

A font is a `.woff2` or a `.woff` (ADR-0466). A page loads one its own build
ships, and none from another site.

## Reading data on a page

A page reads queries with `let`. A query that answers a `Result` gives its
`Ok` value, and `not_found_on` names the case that means the address names
nothing, answered 404 (ADR-0163); any other error is a 503:

```pw
module feed.thread

opaque type PostId = String

type Post = Post { id: PostId, text: String, likes: Int }

type FeedError =
    | Unavailable
    | NotFound

fn thread(id: PostId) -> Result<Post, FeedError> !{ database.read<Post> }
    host "feed:data/posts#thread"

public query Thread(id: PostId) -> Result<Post, FeedError>
    freshness   5.seconds
    consistency snapshot
    cache       shared
    key         id
{
    thread(id)
}

page PostPage(id: PostId) {
    route        "/post/{id}"
    not_found_on FeedError.NotFound
    placement    origin
    cache        private

    let post = query Thread(id)

    view {
        <title>Post</title>
        <main>
            <p>{post.text}</p>
            <p>{post.likes} likes</p>
        </main>
    }
}
```

`session page` and `user page` say whose data a page shows, as a query
does (part 2). A page that asks a predicate of its reader
(`{#if SignedIn}`) is not the same for everyone, so it cannot be public
(PW5049).

## Layouts and navigation

A layout is the markup pages share, with a `<slot />` where each page goes
(ADR-0303):

```pw
module site.layout

layout Shell {
    view {
        <header>
            <nav aria-label="Site">
                <a href="/">Home</a>
                <a href="/about">About</a>
            </nav>
        </header>
        <slot />
    }
}

page Home() {
    route  "/"
    layout Shell

    view {
        <title>Home</title>
        <main>
            <h1>Home</h1>
        </main>
    }
}

page About() {
    route  "/about"
    layout Shell

    view {
        <title>About</title>
        <main>
            <h1>About</h1>
        </main>
    }
}
```

- A link between two pages of one layout keeps the layout in place: the
  browser fetches the next page, swaps the slot, moves the focus to its
  heading, and keeps the history (ADR-0306). Any other link is a normal
  page load.
- A handler goes to a page after its command commits:
  `Ok(_) => navigate OrderPage()` (ADR-0280). `navigate` is only allowed
  there (PW5043).
- A layout has one slot (PW5044) and no parameters (PW0353). Layouts do
  not nest yet.

## What cannot be built yet

A program can break no rule and still ask for something the compiler does
not know how to build. `pw check` says so with PW6601, and so does
`pw build`: both ask the same questions of a program, so one that checks
clean builds (ADR-0361). Here is what they refuse today. Beside it are
one that builds, and one that is refused for a rule it does break.

A `<title>` cannot read a signal, because the browser does not render the
title again (ADR-0137):

```pw fails=PW6601
module shop.titled

page Counter() {
    route "/counter"
    cache private

    signal count: Int = 0

    view {
        <title>Pressed {count}</title>
        <button type="button" on:press={() => count = count + 1}>Press</button>
    }
}
```


A part of a page may compute a value from two signals, or from any of the
values the browser holds: the browser computes it again when either changes,
and the server computes the first from their first values:

```pw
module shop.sum

page Sum() {
    route "/sum"
    cache private

    signal a: Int = 1
    signal b: Int = 2

    view {
        <title>Sum</title>
        <main>
            <p>{a + b}</p>
            <button type="button" on:press={() => a = a + 1}>Add to a</button>
            <button type="button" on:press={() => b = b + 1}>Add to b</button>
        </main>
    }
}
```

Effects in an `{#each}` head are checked just as they are elsewhere in
the view (ADR-0345). This view claims `!{}` and calls a database read in its
list, so `pw check` refuses it with PW0401:

```pw fails=PW0401
module shop.head

type Item = Item { name: String }

fn items() -> List<Item> !{ database.read<Item> }
    host "shop:data/items#all"

view Menu() !{} {
    <ul>
        {#each items() as item (item.name)}
            <li>{item.name}</li>
        {/each}
    </ul>
}
```

A pure call in the list passes semantic analysis, but the renderer reads
the list by path. Both `pw check` and `pw build` refuse it with PW6601:

```pw fails=PW6601
module shop.computed_head

type Item = Item { name: String }

fn items() -> List<Item> !{} {
    [Item { name: "Tea" }]
}

view Menu() !{} {
    <ul>
        {#each items() as item (item.name)}
            <li>{item.name}</li>
        {/each}
    </ul>
}
```
