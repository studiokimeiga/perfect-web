# Errors and diagnostics

The compiler's job is to refuse wrong programs, so you will read its
messages often. This page shows how to read one, and the mistakes a
TypeScript or React developer makes first, each with what `pw check`
prints for it. The output on this page is checked too: a test runs each
example and compares what the compiler prints with what the page shows.

## Reading a diagnostic

```pw fails=PW0606
module price

fn price(cents: Int) -> String !{} {
    cents
}
```

```text pw-check
error: [PW0606] `price.price` declares its result `String` and this produces `Int`
 --> price.pw:4:5
  |
3 | fn price(cents: Int) -> String !{} {
  |    ----- `price` declares its result here
4 |     cents
  |     ^^^^^ `price.price` declares its result `String` and this produces `Int`
  |
  = note: every value a body returns — its last expression, each branch of it, and each `return` — must have the result type its signature declares
  = help: produce a `String` here, or change the declared result
```

- `error: [PW0606]`: the code. [The codes](diagnostics.md) lists every one,
  with the rule it holds the program to.
- `--> price.pw:4:5`: the file, line and column.
- The `^^^^^` underline is where the rule is broken; a `-----` line points
  at what it was broken against.
- `= note` says why the rule exists; `= help` says how to repair it.

`pw check` exits 1 when it reports an error. `pw explain` prints each
declaration's type, effects, privacy and placement, as the compiler
derived them.

## Mistakes a TypeScript developer makes first

### What you write in React, by habit

Much of what a React or Svelte program is made of is written another way in
Pleris. The compiler refuses most of it where you write it, and its help says
what to write there:

```pw fails=PW0030
module counter

page Counter() {
    route "/counter"

    const [count, setCount] = useState(0)

    view {
        <title>Counter</title>
        <p>{count}</p>
    }
}
```

```text pw-check
error: [PW0030] two statements on one line are separated by `;`
 --> counter.pw:6:11
  |
6 |     const [count, setCount] = useState(0)
  |           ^ two statements on one line are separated by `;`
  |
  = help: write `signal count: Int = 0` in the page, and `count = count + 1` in a handler
```

The message is about the first thing the compiler could not read, so read the
help first. These are the ones you will meet soonest:

| You write | Pleris writes |
|---|---|
| `const x = 1` | `let x = 1` |
| `useState(0)` | `signal count: Int = 0` |
| `useEffect(..)` | nothing: what the view shows follows its signals |
| `function add(a, b) { .. }` | `fn add(a: Int, b: Int) -> Int { a + b }` |
| `function App() { return .. }` | `view App() { .. }` |
| `props.name` | a parameter, `view Card(name: String)` |
| `className="big"` | `class="big"` |
| `htmlFor="name"` | `for="name"` |
| `onClick={..}`, `@click`, `(click)` | `on:press={() => ..}` |
| `{open && <p>Hello</p>}` | `{#if open} .. {/if}` |
| `{names.map(..)}` | `{#each names as name (name)} .. {/each}` |
| `open ? 1 : 2` | `if open { 1 } else { 2 }` |
| `a === b` | `==` |
| a template literal | `"Hello {name}"` |
| `null` | `None` |
| `fetch(..)` | a `query` to read data, a `command` to change it |
| `string`, `number`, `boolean` | `String`, `Int`, `Bool` |

The help is an example, so it has names of its own. A name your program
declares is never taken for one of these: a function you call `fetch` is
yours.

An attribute is one HTML gives its element, whatever the framework it comes
from. So `className`, `key` and `v-if` are refused, and so is a name mistyped:
`<img scr="/a.png">` is told to write `src`. An attribute of your own begins
with `data-`, as `data-row="3"`. In an icon copied from a React program,
`strokeWidth` is told SVG's own name, `stroke-width`.

Markup is no value here. An `if` chooses between two texts, as
`<p>{if open { "Open" } else { "Shut" }}</p>`, and `{#if open} .. {:else} .. {/if}`
chooses between two pieces of markup. A line of a view that is no markup, such as
`"Hello"`, is refused too: write `<p>Hello</p>`.

### `&&` and `||`

Pleris writes `&` and `|`:

```pw fails=PW0009
module logic

fn both(open: Bool, staffed: Bool) -> Bool !{} {
    open && staffed
}
```

```text pw-check
error: [PW0009] expected an expression, found `&`
 --> logic.pw:4:11
  |
4 |     open && staffed
  |           ^ expected an expression, found `&`
  |
  = help: Pleris writes `&` for and and `|` for or; write one operator
```

The help names the spelling: write `open & staffed`. The same rule
applies to `|` for or.

### A module's functions, used without importing it

The type `List<String>` needs no import, but its functions do:

```pw fails=PW0021
module count

fn count(names: List<String>) -> Int !{} {
    List.length(names)
}
```

```text pw-check
error: [PW0021] `List.length` does not resolve
 --> count.pw:4:5
  |
3 | / fn count(names: List<String>) -> Int !{} {
4 | |     List.length(names)
  | |     ^^^^^^^^^^^^^^^^^^ `List.length` does not resolve
5 | | }
  | |_- used inside `count`
  |
  = note: `List` is not a module this file can see. Names are visible through lexical scope, module membership, or an explicit import — external implementation is allowed, a missing declaration is not.
  = help: add `import List`, or declare it
```

### Reading what a command returned

In React you might `await` a mutation and use its result. A Pleris handler
learns only whether the command committed; the new data reaches the page
through the query the command invalidates, so the page has one source of
truth:

```pw fails=PW0620
module answer

import context.{ current_session }
import capability.{ Session, SessionId }

opaque type InteractionId = String

type Post = Post { id: String, text: String }

type PostError =
    | Unavailable

fn publish(s: Session<SessionId>, text: String) -> Result<Post, PostError> !{ database.write<Post> }
    host "blog:data/posts#publish"

command post(text: String) -> Result<Post, PostError>
    requires      Anyone
    idempotent_by InteractionId
{
    publish(current_session(), text)
}

page Write() {
    route "/write"

    signal last: String = ""

    view {
        <title>Write</title>
        <button type="button" on:press={() => match post("Hello") {
            Ok(p) => last = "sent",
            Err(_) => (),
        }}>Post</button>
    }
}
```

```text pw-check
error: [PW0620] `post` answers whether it committed, not its value: `p` is bound to nothing
  --> answer.pw:31:16
   |
31 |             Ok(p) => last = "sent",
   |                ^ `post` answers whether it committed, not its value: `p` is bound to nothing
   |
   = note: A command's caller is answered `Ok`, or an error the command declares (ADR-0157). The value it produced reaches the page from the query it invalidates, so the page has one source for what it shows: a value read from the answer would be a second, which the query's next change would contradict.
   = help: write `Ok(_)`, and read the value from the page's query
```

An arm that does nothing is `()`, the unit value.

### A command a page can send twice

A browser can deliver a request twice. A command a page sends says how a
second delivery is answered:

```pw fails=PW0338
module twice

import context.{ current_session }
import capability.{ Session, SessionId }

opaque type InteractionId = String

type Post = Post { id: String, text: String }

type PostError =
    | Unavailable

fn publish(s: Session<SessionId>, text: String) -> Result<Post, PostError> !{ database.write<Post> }
    host "blog:data/posts#publish"

command post(text: String) -> Result<Post, PostError>
    requires Anyone
{
    publish(current_session(), text)
}

page Write() {
    route "/write"

    signal sent: Int = 0

    view {
        <title>Write</title>
        <button type="button" on:press={() => match post("Hello") {
            Ok(_) => sent = sent + 1,
            Err(_) => (),
        }}>Post</button>
    }
}
```

```text pw-check
error: [PW0338] `post` is called by a page's handler, and declares no `idempotent_by`
  --> twice.pw:16:1
   |
16 | / command post(text: String) -> Result<Post, PostError>
17 | |     requires Anyone
18 | | {
19 | |     publish(current_session(), text)
20 | | }
   | |_^ `post` is called by a page's handler, and declares no `idempotent_by`
...
29 |           <button type="button" on:press={() => match post("Hello") {
   |                                                       ------------- a press sends it from here
   |
   = note: A browser's request can reach the server twice: a retrying proxy, a flaky network or a client's own retry sends it again after the first arrived (RFC 9110 lets a client retry only a request it knows to be idempotent). Each press carries an interaction, and `idempotent_by InteractionId` runs the command once for it (ADR-0121).
   = help: declare `idempotent_by InteractionId`, and `opaque type InteractionId = String` if the program has none
```

`InteractionId` is a type the program declares, as this one does at its
top: `opaque type InteractionId = String`. Each press carries one, and
the command runs once for it.

### A button its reader may not press

A command that `requires SignedIn` is refused for a signed-out reader. A
page must not show its button to one:

```pw fails=PW5048
module guard

import context.{ current_session }
import capability.{ Session, SessionId }

opaque type InteractionId = String

type Post = Post { id: String, text: String }

type PostError =
    | Unavailable

predicate SignedIn
    says "Sign in to post."

fn publish(s: Session<SessionId>, text: String) -> Result<Post, PostError> !{ database.write<Post> }
    host "blog:data/posts#publish"

command post(text: String) -> Result<Post, PostError>
    requires      SignedIn
    idempotent_by InteractionId
{
    publish(current_session(), text)
}

page Write() {
    route "/write"

    signal sent: Int = 0

    view {
        <title>Write</title>
        <button type="button" on:press={() => match post("Hello") {
            Ok(_) => sent = sent + 1,
            Err(_) => (),
        }}>Post</button>
    }
}
```

```text pw-check
error: [PW5048] this control sends `post`, which `requires SignedIn`, and is shown where the page does not ask `SignedIn`
  --> guard.pw:33:9
   |
26 | /  page Write() {
27 | |      route "/write"
28 | |
29 | |      signal sent: Int = 0
...  |
33 | |/         <button type="button" on:press={() => match post("Hello") {
34 | ||             Ok(_) => sent = sent + 1,
35 | ||             Err(_) => (),
36 | ||         }}>Post</button>
   | ||________________________^ this control sends `post`, which `requires SignedIn`, and is shown where the page does not ask `SignedIn`
37 | |      }
38 | |  }
   | |__- `Write`
   |
   = note: A control the server refuses is a dead control: shown to a reader for whom `SignedIn` does not hold, it offers a press that can only be refused. A page asks a predicate of its reader by naming it, and the deployment answers it as it answers `requires`, so a control shown under it is refused only if the reader changed since the page was rendered, and then told where the press was (ADR-0302). `SignedIn` is the program's to declare (`predicate SignedIn says "…"`) where only the deployment knows it.
   = help: show it where `SignedIn` holds: `{#if SignedIn}` around it, or `hidden={!SignedIn}` on it; where no reader's answer can decide it, as in a part served to everyone, mark its event `|refusable`
```

Wrapping the button in `{#if SignedIn} .. {/if}` repairs it, and the page
must then be a `session page`: a page that asks something of its reader is
not the same for every reader.

### An image with no `alt`

An `<img>` says what it shows, to a reader who cannot see it and to every
reader when it does not load:

```pw fails=PW5053
module front

page Front() {
    route "/"

    view {
        <title>Blue Bottle</title>
        <main>
            <h1>Blue Bottle</h1>
            <img src="/front.jpg" width="640" height="480">
        </main>
    }
}
```

```text pw-check
error: [PW5053] `<img>` has no `alt`
  --> front.pw:10:13
   |
 3 | / page Front() {
 4 | |     route "/"
 5 | |
 6 | |     view {
...  |
10 | |             <img src="/front.jpg" width="640" height="480">
   | |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `<img>` has no `alt`
...  |
13 | | }
   | |_- `Front` renders this image
   |
   = note: Nothing stands for an image with no `alt`: a screen reader announces it as an image, often by its file name, and where it does not load the page shows no text in its place. HTML requires `alt` of every `<img>`: what the image shows, or `""` for one that shows nothing a reader needs, such as decoration or what the text beside it already says, which a screen reader then passes over. An `aria-label` or a `title` is not shown where the image fails to load.
   = help: write `alt="…"` saying what the image shows
   = help: or `alt=""` if it shows nothing a reader needs
```

### A command anyone can run, by saying nothing

No page sends `delete_post`, and that protects nothing: the server runs a
command for any request that names it. So every command says who may:

```pw fails=PW0367
module admin

opaque type PostId = String

type Post = Post { id: PostId, text: String }

type PostError =
    | Missing

fn remove(post: PostId) -> Result<(), PostError> !{ database.write<Post> }
    host "blog:data/posts#remove"

command delete_post(post: PostId) -> Result<(), PostError> {
    remove(post)
}
```

```text pw-check
error: [PW0367] `delete_post` runs for any reader's request, and says nothing of who may run it
  --> admin.pw:13:9
   |
13 |   command delete_post(post: PostId) -> Result<(), PostError> {
   |   -       ^^^^^^^^^^^ `delete_post` runs for any reader's request, and says nothing of who may run it
   |  _|
   | |
14 | |     remove(post)
15 | | }
   | |_- a request that names `delete_post` runs it, with or without a page
   |
   = note: The server runs a command for any request that names it, whether or not a page shows its button: a request is an address and a body, and anyone can send one. So who may run a command is the command's to say. `requires` names what every request must hold, as `requires SignedIn, OwnsPost(post)`; `requires Anyone` says anyone may, and stands alone. A command the platform runs says `invoked_by` instead.
   = help: declare `requires` with what a reader must hold, such as `requires SignedIn`
   = help: or `requires Anyone`, if anyone may run it
```

`requires Anyone` is how a command says anyone may run it, where a reviewer
reads it.

## When it cannot be built yet

PW6601 says that nothing can build the program yet. Most often that is a limit
of the compiler, and not a mistake of yours. It is also what you see where a
body is still `todo`. `pw check` and `pw build` both say so (ADR-0361). The last section of
[part 3](tour-pages.md#what-cannot-be-built-yet) shows what they refuse
today.

## When the browser refuses a handler

A page's browser asks one question before it attaches a handler: may this
build's code read what this document captured? The decision answers it in
the browser, against the build that served the page, and a handler it
refuses is never downloaded. The usual cause is a document from another
build, which a cache kept or a redeploy outdated.

A refused button recovers when it is pressed:
- it reads the page again, never replaying the press;
- it asks first, where what the reader typed would be lost;
- where nothing safe is possible, it says the page is out of date.

The browser's console names the refusal by a code, and the code's page says
what it means:

```text
Pleris: handler 5 not attached: PWR04, https://pleris.dev/e/PWR04, recovery reload
```

| Code | Refusal | What it means |
|---|---|---|
| PWR02 | Hash scheme | The document's identities came from a hash scheme this build does not implement, so they cannot be compared at all. |
| PWR03 | Runtime ABI | The document was written for a runtime ABI this build does not support. |
| PWR04 | Unknown handler | This build has no code with the handler's identity. The page came from another build, or the handler changed since. |
| PWR05 | Privacy widened | The document's captures are scoped more narrowly than this page: a session's may not be resumed into a public page, nor one reader's into another's. |
| PWR06 | Document schema | The part of the document the handler belongs to has another shape in this build. |
| PWR07 | No migration | The handler reads another capture schema than the document holds, and the program declares no migration between them. |
| PWR08 | Migration failed | The declared migration between the two capture schemas failed on these captures. |
| PWR09 | Malformed | The document declares captures for the handler and carries none. |
| PWR10 | Mixed build | A streamed patch came from another build than the document. |

A document that carries no resume manifest gives the decision nothing to
read. The console then says `no decision` instead of a code, and the handler
stays unattached. That is the closed side: a page that does nothing, never
one that attaches anyway.

## Every code

[The diagnostic codes](diagnostics.md) lists all of them, generated from the
compiler's registry.
