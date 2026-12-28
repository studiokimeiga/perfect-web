# Learn Pleris

<!-- guide-program: examples/notes -->

You build one small app here, a page of notes, a step at a time. Each step
adds one idea, and all but the last then break it on purpose, because what
the compiler says of a mistake is most of what Pleris is for.

You need to know HTML, and to have built a web app in something. You do not
need to know Pleris.

## A page

A page is a route and a view. The view is HTML.

```pw
module Notes

page Home() {
    route "/"

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <a href="/about">About</a>
        </main>
    }
}

page About() {
    route "/about"

    view {
        <title>About</title>
        <main>
            <h1>About</h1>
            <p>A small place to keep notes.</p>
        </main>
    }
}
```

It arrives as HTML too: the words are there, and the link works, before any
script has run.

The compiler reads the whole app at once, so it knows every address the app
has. That is enough to check a link the way you would want a function call
checked.

### Mistype the link

```diff fails=PW5009
-            <a href="/about">About</a>
+            <a href="/abuot">About</a>
```

```text pw-check
error: [PW5009] internal link target `/abuot` matches no declared route
  --> Notes.pw:10:16
   |
 3 | / page Home() {
 4 | |     route "/"
 5 | |
 6 | |     view {
...  |
10 | |             <a href="/abuot">About</a>
   | |                ^^^^^^^^^^^^^ internal link target `/abuot` matches no declared route
...  |
13 | | }
   | |_- `Home` renders the link
   |
   = note: Internal links are checked against the route table, and this program declares `/`, `/about`. A link that matches none of them is broken at the moment it is written rather than the moment somebody clicks it.
   = help: declare a page with `route "/abuot"`, or link to a route that exists
```

A link is usually a string, and the first person to find the typo is a
visitor. Here the app does not build.

## Something that changes

A `signal` is a value the browser keeps. Assign it, and what shows it
follows. (The About page is left out from here on, to keep the program
short.)

```pw
module Notes

import String

page Home() {
    route "/"

    signal draft: String = ""

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <label>New note <input bind:value={draft} /></label>
            <p>{String.length(draft)} of 80 characters</p>
            <button type="button" on:press={() => draft = ""}>Clear</button>
        </main>
    }
}
```

- `bind:value={draft}` keeps the field and the signal the same, both ways.
- `{String.length(draft)}` reads the signal, so it is written again when the
  signal changes. There is no list of dependencies to keep.
- `on:press` is a handler. `draft = ""` is all it takes to clear the field.

### Use a placeholder for a label

```diff fails=PW5014
-            <label>New note <input bind:value={draft} /></label>
+            <input placeholder="New note" bind:value={draft} />
```

```text pw-check
error: [PW5014] `<input>` has no associated label
  --> Notes.pw:14:13
   |
 5 | / page Home() {
 6 | |     route "/"
 7 | |
 8 | |     signal draft: String = ""
...  |
14 | |             <input placeholder="New note" bind:value={draft} />
   | |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `<input>` has no associated label
...  |
19 | | }
   | |_- `Home` renders this control
   |
   = note: A control with no accessible name is announced as "edit text" and nothing else. `name` is submitted to the server; it is not read to the user. An `id` names nothing by itself: a label names the control when it is in the same declaration, has text, and its `for` is the control's `id` or it wraps the control. A placeholder is not a label: it disappears when someone types.
   = help: associate a `<label for=...>`, or supply `aria-label`/`aria-labelledby`
   = help: or wrap the control in a `<label>` with text
```

It looks the same on your screen. To someone using a screen reader it is a
field with no name, so it is an error like any other.

## Something that stays

A signal is gone when the tab closes. What should stay goes in a `table`,
and a `query` reads it.

```pw
module Notes

type Note = Note { text: String }

table Notes
    row     Note
    key     text
    bounded 100
    written by anyone

query AllNotes() -> List<Note> {
    Notes.all()
}

page Home() {
    route "/"

    let notes = query AllNotes()

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <ul>
                {#each notes as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

- `key text` says what makes two notes the same note.
- `bounded 100` is the most rows it holds. A table that is read whole has to
  say.
- Where the rows are kept is the server's business, and not the program's.
  While you try things out it keeps them in memory, and they are gone when it
  stops. Give it a PostgreSQL database and they stay.
- `written by anyone` is who may write them. A table has to say that too, as
  soon as something writes to it, which is the next step.
- `Notes.all()` comes with the table. There is no API route between the page
  and its data, and nothing to fetch.
- `(note.text)`, in the `#each`, tells one row from another.

### Leave out what tells rows apart

```diff fails=PW5011
-                {#each notes as note (note.text)}
+                {#each notes as note}
```

```text pw-check
error: [PW5011] `#each` over a mutable collection requires a key expression
  --> Notes.pw:25:17
   |
15 | /  page Home() {
16 | |      route "/"
17 | |
18 | |      let notes = query AllNotes()
...  |
25 | |/                 {#each notes as note}
26 | ||                     <li>{note.text}</li>
27 | ||                 {/each}
   | ||_______________________^ `#each` over a mutable collection requires a key expression
...  |
31 | |  }
   | |__- `Home` renders this list
   |
   = note: Without a stable key, reordering cannot preserve element identity, focus, or state: the renderer matches by position, so the third row keeps the second row's open menu and cursor.
   = help: add a key: `{#each items as item (item.id)}`
```

React says this in the console, if you have it open. It is worth more than
that: get it wrong and the cursor jumps to another row.

## Something you can add to

A `command` writes. The page calls it like a function, and it runs on the
server.

```pw
module Notes

type Note = Note { text: String }

table Notes
    row     Note
    key     text
    bounded 100
    written by anyone

query AllNotes() -> List<Note> {
    Notes.all()
}

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      Anyone
    idempotent_by PressId
    invalidates   AllNotes()
{
    Notes.insert(Note { text: text })
}

page Home() {
    route "/"

    signal draft: String = ""
    let notes = query AllNotes()

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <form on:submit|prevent={() => match add(draft) {
                Ok(_) => draft = "",
                Err(_) => (),
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <ul>
                {#each notes as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

Its three clauses are three questions every write has to answer:

- `requires`: who may send it?
- `idempotent_by`: what if it arrives twice?
- `invalidates`: what is out of date once it has run?

In most stacks nothing asks. You find out later, from the person it happened
to. Here the compiler asks.

### Forget what it changes

```diff fails=PW5106
-    invalidates   AllNotes()
```

```text pw-check
error: [PW5106] `add` writes `Notes` and does not invalidate `AllNotes`, which reads it
  --> Notes.pw:21:5
   |
11 | / query AllNotes() -> List<Note> {
12 | |     Notes.all()
13 | | }
   | |_- `AllNotes` reads `Notes`
...
17 | / command add(text: String) -> Result<(), Note>
18 | |     requires      Anyone
19 | |     idempotent_by PressId
20 | | {
21 | |     Notes.insert(Note { text: text })
   | |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `add` writes `Notes` and does not invalidate `AllNotes`, which reads it
22 | | }
   | |_- `add` is the command
   |
   = note: Invalidation is explicit (ADR-0007): the platform learns that an entry changed only from what a command declares. `invalidates` names a resource whose entries it drops, and `emits` a typed event, which drops the entries of each resource listening for it with `invalidates_on`. `AllNotes` reads what `add` writes and declares no staleness window, so after the write its entries, the page bindings they fill and the fragments built from them keep the value from before, and nothing refreshes them.
   = help: declare `invalidates AllNotes(..)` on `add`
   = help: or emit an event, and have `AllNotes` listen for it with `invalidates_on`
```

You would add a note and not see it, then reload and there it is. The
compiler read `AllNotes`, saw that it reads the table `add` writes, and
noticed that nobody said so.

### Forget that it can arrive twice

```diff fails=PW0338
-    idempotent_by PressId
```

```text pw-check
error: [PW0338] `add` is called by a page's handler, and declares no `idempotent_by`
  --> Notes.pw:17:1
   |
17 | / command add(text: String) -> Result<(), Note>
18 | |     requires      Anyone
19 | |     invalidates   AllNotes()
...  |
22 | | }
   | |_^ `add` is called by a page's handler, and declares no `idempotent_by`
...
34 |               <form on:submit|prevent={() => match add(draft) {
   |                                                    ---------- a press sends it from here
   |
   = note: A browser's request can reach the server twice: a retrying proxy, a flaky network or a client's own retry sends it again after the first arrived (RFC 9110 lets a client retry only a request it knows to be idempotent). Each press carries an interaction, and `idempotent_by InteractionId` runs the command once for it (ADR-0121).
   = help: declare `idempotent_by InteractionId`, and `opaque type InteractionId = String` if the program has none
```

A phone on a bad connection sends a request again when no answer comes, even
if the first one arrived. With this clause each press carries its own id,
and the server runs a press once.

### Forget who may send it

```diff fails=PW0367
-    requires      Anyone
```

```text pw-check
error: [PW0367] `add` runs for any reader's request, and says nothing of who may run it
  --> Notes.pw:17:9
   |
17 | command add(text: String) -> Result<(), Note>
   |         ^^^ `add` runs for any reader's request, and says nothing of who may run it
...
34 |             <form on:submit|prevent={() => match add(draft) {
   |                                                  ---------- a press sends it from here
   |
   = note: The server runs a command for any request that names it, whether or not a page shows its button: a request is an address and a body, and anyone can send one. So who may run a command is the command's to say. `requires` names what every request must hold, as `requires SignedIn, OwnsPost(post)`; `requires Anyone` says anyone may, and stands alone. A command the platform runs says `invoked_by` instead.
   = help: declare `requires` with what a reader must hold, such as `requires SignedIn`
   = help: or `requires Anyone`, if anyone may run it
```

Hiding a button stops nobody: a request can be sent without the page.
`Anyone` is a fine answer. Not having thought about it is not.

## When the answer is no

`add` answers with a `Result`: `Ok`, or `Err` with the note that was already
there. The page has something to say for each.

```pw
module Notes

type Note = Note { text: String }

table Notes
    row     Note
    key     text
    bounded 100
    written by anyone

query AllNotes() -> List<Note> {
    Notes.all()
}

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      Anyone
    idempotent_by PressId
    invalidates   AllNotes()
{
    Notes.insert(Note { text: text })
}

page Home() {
    route "/"

    signal draft: String = ""
    signal said: String = ""
    let notes = query AllNotes()

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <form on:submit|prevent={() => match add(draft) {
                Ok(_) => {
                    draft = ""
                    said = "Saved."
                },
                Err(note) => said = "You already have that one.",
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <p role="status">{said}</p>
            <ul>
                {#each notes as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

`match` takes each answer in turn. `role="status"` is plain HTML: a screen
reader says what appears there.

### Forget the failure

```diff fails=PW0305
-                Err(note) => said = "You already have that one.",
```

```text pw-check
error: [PW0305] match on `Result<Unit, Notes.Note>` is not exhaustive
  --> Notes.pw:36:44
   |
36 |               <form on:submit|prevent={() => match add(draft) {
   |                                              ^     ---------- this has type `Result<Unit, Notes.Note>`
   |  ____________________________________________|
   | |
37 | |                 Ok(_) => {
38 | |                     draft = ""
39 | |                     said = "Saved."
40 | |                 },
41 | |             }}>
   | |_____________^ match on `Result<Unit, Notes.Note>` is not exhaustive
   |
   = note: `Result<Unit, Notes.Note>` has 2 constructor(s), and 1 value(s) no arm takes. Adding a variant to a type must break every match on it at compile time, which is why a wildcard arm is not the default repair.
   = help: add an arm for `Err(Note)`
   = help: or add `_ =>` if the remaining cases are genuinely interchangeable — this silences future variants too
```

This is the form that does nothing when you press the button. In the last
step the arm was there and said nothing, `Err(_) => ()`. That is allowed, but
somebody has to write it, and somebody else can see that they did.

## Who may add

A `predicate` is a question about the reader, with the words to say when the
answer is no. The command requires it, and the page asks it.

```pw
module Notes

type Note = Note { text: String }

table Notes
    row     Note
    key     text
    bounded 100
    written by anyone

query AllNotes() -> List<Note> {
    Notes.all()
}

predicate SignedIn
    says "Sign in to add a note."

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      SignedIn
    idempotent_by PressId
    invalidates   AllNotes()
{
    Notes.insert(Note { text: text })
}

page Home() {
    route "/"
    cache private

    signal draft: String = ""
    signal said: String = ""
    let notes = query AllNotes()

    view {
        <title>Notes</title>
        <main>
            <h1>Notes</h1>
            <form hidden={!SignedIn} on:submit|prevent={() => match add(draft) {
                Ok(_) => {
                    draft = ""
                    said = "Saved."
                },
                Err(note) => said = "You already have that one.",
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <p role="status">{said}</p>
            <ul>
                {#each notes as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

The server asks `requires` of every request, whatever the page showed. The
page asks the same question so that nobody is offered a form that can only
be refused. And because the page now differs from reader to reader, it says
`cache private`.

### Show the form to everyone

```diff fails=PW5048
-            <form hidden={!SignedIn} on:submit|prevent={() => match add(draft) {
+            <form on:submit|prevent={() => match add(draft) {
```

```text pw-check
error: [PW5048] this control sends `add`, which `requires SignedIn`, and is shown where the page does not ask `SignedIn`
  --> Notes.pw:40:13
   |
28 | /  page Home() {
29 | |      route "/"
30 | |      cache private
...  |
40 | |/             <form on:submit|prevent={() => match add(draft) {
41 | ||                 Ok(_) => {
42 | ||                     draft = ""
43 | ||                     said = "Saved."
...  ||
48 | ||                 <button type="submit">Add</button>
49 | ||             </form>
   | ||___________________^ this control sends `add`, which `requires SignedIn`, and is shown where the page does not ask `SignedIn`
...  |
58 | |  }
   | |__- `Home`
   |
   = note: A control the server refuses is a dead control: shown to a reader for whom `SignedIn` does not hold, it offers a press that can only be refused. A page asks a predicate of its reader by naming it, and the deployment answers it as it answers `requires`, so a control shown under it is refused only if the reader changed since the page was rendered, and then told where the press was (ADR-0302). `SignedIn` is the program's to declare (`predicate SignedIn says "…"`) where only the deployment knows it.
   = help: show it where `SignedIn` holds: `{#if SignedIn}` around it, or `hidden={!SignedIn}` on it; where no reader's answer can decide it, as in a part served to everyone, mark its event `|refusable`
```

The rule lives in two places in most apps, the server and the page, and one
day they stop agreeing. Here a form whose command requires `SignedIn` does
not compile where the page does not ask it, unless it says that the press may
be refused. A page cannot ask every predicate yet: not one with parameters,
nor one you write a body for. A form whose command requires one of those is
not checked ([what Pleris does not do yet](why.md#what-it-does-not-do-yet)).

It does not work the other way round. `requires` is the guard, and hiding a
form is not one: a command that says `requires Anyone` lets anyone in,
whatever the page hides.

## Whose notes they are

So far everyone shares one list. `owned by author` makes each row somebody's.

```pw
module Notes

import capability.{ User, UserId, id_of }
import context.{ current_user }

type Note = Note { author: UserId, text: String }

table Notes
    row   Note
    key   author, text
    owned by author

user query MyNotes(me: User<UserId>) -> List<Note>
    cache private
    key   me
{
    Notes.of_author(me)
}

predicate SignedIn
    says "Sign in to add a note."

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      SignedIn
    idempotent_by PressId
    invalidates   MyNotes(current_user())
{
    let me = current_user()
    Notes.insert(me, Note { author: id_of(me), text: text })
}

user page Home() {
    route "/"
    cache private

    signal draft: String = ""
    signal said: String = ""
    let notes = query MyNotes(current_user())

    view {
        <title>Notes</title>
        <main>
            <h1>My notes</h1>
            <form hidden={!SignedIn} on:submit|prevent={() => match add(draft) {
                Ok(_) => {
                    draft = ""
                    said = "Saved."
                },
                Err(note) => said = "You already have that one.",
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <p role="status">{said}</p>
            <ul>
                {#each notes as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

- `User<UserId>` is a value that belongs to one reader. Whatever is made from
  it belongs to them too, through every call. A table is where that stops: it
  says for itself whose its rows are, which is what `owned by` is for.
- `Notes.of_author(me)` takes that value, not a name anyone could type in. So
  asking for another person's notes is not a check you might forget: this
  table has no read that gives them. An owned table whose rows everybody may
  read says so, `public table`.
- A table with no owner, like the one before this lesson, is everybody's to
  read. Nothing was wrong with that while a note named nobody. Now that it has
  an `author`, write `written by anyone` in the place of `owned by author` and
  the compiler asks who may read it.
- `user query` and `user page` say the same of the data and of the page.

This is the step to stop on. In most stacks, whose data a value is lives in
somebody's head.

### Put it in a cache everyone shares

```diff fails=PW5001
-    cache private
+    cache shared
     key   me
```

```text pw-check
error: [PW5001] `MyNotes` is User<UserId> and declares a shared cache
  --> Notes.pw:14:5
   |
13 | user query MyNotes(me: User<UserId>) -> List<Note>
   |                    ---------------- `me` is User<UserId>, so what `MyNotes` makes from it is too
14 |     cache shared
   |     ^^^^^^^^^^^^ `MyNotes` is User<UserId> and declares a shared cache
   |
   = note: A shared cache may contain only `Public` values, because every user reads it. The cause chain: `MyNotes` materializes its parameter `me`, which is labeled `User<UserId>`, and `User<UserId>` does not flow into `Public` — so one user's value would be served to another. A key naming the reader does not make it shareable: an entry only that reader can hit gains nothing from a shared cache, and puts their value where every reader's is held (ADR-0128).
   = help: make the cache private, which stores per session
```

Put one person's data in the cache that answers everybody, and one day a
customer is shown another customer's account. The tests pass, because the
tests have one user.

### Read everybody's

```diff fails=PW0368
-    Notes.of_author(me)
+    Notes.all()
```

```text pw-check
error: [PW0368] `Notes.all()` reads every row of `Notes`, whose rows are each their owner's
  --> Notes.pw:17:5
   |
 8 | table Notes
   |       ----- `Notes` is owned by `author` here
...
17 |     Notes.all()
   |     ^^^^^^^^^^^ `Notes.all()` reads every row of `Notes`, whose rows are each their owner's
   |
   = note: An owned table is read by its reader alone (ADR-0384): each read takes the reader's handle in the place of the field it leads with, its owner or one it shares with, so a read that leads with any other field, or reads it whole, would answer other owners' rows. A unique value is held across the table, so a unique index holds the owner: a write refused by another owner's row would answer it. A bound counts the rows of every owner, so an owned table states none: a write refused by it would tell one owner how many rows the others hold.
   = help: read the reader's own rows by a read `Notes` gives that leads with `author`, given their handle, `current_user()`
```

## At once

Adding a note waits for the server. `optimistic` says what the list is going
to be, so the page can show it first. If the server says no, the page goes
back to what it had.

```pw
module Notes

import List
import capability.{ User, UserId, id_of }
import context.{ current_user }

type Note = Note { author: UserId, text: String }

table Notes
    row   Note
    key   author, text
    owned by author

user query MyNotes(me: User<UserId>) -> List<String>
    cache private
    key   me
{
    List.map(Notes.of_author(me), note => note.text)
}

predicate SignedIn
    says "Sign in to add a note."

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      SignedIn
    idempotent_by PressId
    invalidates   MyNotes(current_user())
    optimistic    MyNotes(current_user()) as notes => List.concat(notes, [text])
{
    let me = current_user()
    Notes.insert(me, Note { author: id_of(me), text: text })
}

user page Home() {
    route "/"
    cache private

    signal draft: String = ""
    signal said: String = ""
    let notes = query MyNotes(current_user())

    view {
        <title>Notes</title>
        <main>
            <h1>My notes</h1>
            <form hidden={!SignedIn} on:submit|prevent={() => match add(draft) {
                Ok(_) => {
                    draft = ""
                    said = "Saved."
                },
                Err(note) => said = "You already have that one.",
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <p role="status">{said}</p>
            <ul>
                {#each notes as note (note)}
                    <li>{note}</li>
                {/each}
            </ul>
        </main>
    }
}
```

The `optimistic` line is the whole feature. There is no copy of the list to
keep, and nothing to undo by hand. The query now returns only the text, which is all
the page shows and all the guess is made of.

<!-- measured: T01 -->

### Read the table in the guess

```diff fails=PW0330
-    optimistic    MyNotes(current_user()) as notes => List.concat(notes, [text])
+    optimistic    MyNotes(current_user()) as notes => List.map(Notes.of_author(current_user()), (note: Note) => note.text)
```

```text pw-check
error: [PW0330] `add`'s optimistic transition performs database.read<Notes>, session.read
  --> Notes.pw:30:55
   |
30 |     optimistic    MyNotes(current_user()) as notes => List.map(Notes.of_author(current_user()), (note: Note) => note.text)
   |     --------------------------------------------------^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |     |                                                 |
   |     |                                                 `add`'s optimistic transition performs database.read<Notes>, session.read
   |     declared here
   |
   = note: An optimistic transition is a pure function from a resource's current value to its speculative one. It runs on the client, before the round trip, and is discarded if the command fails — and the platform discards it by restoring the value it held. An externally visible effect cannot be undone that way, so a transition that performs one has no defined behaviour on rejection.
   = help: move the effect into the command's body, which runs once and authoritatively
```

It is tempting to read the list again and add to it. But the guess is made
in the browser, before the server has been asked, so it may use only what
the page already has.

## A question that changes

A search asks a new question at every key. This page has one and nothing
else, so it is beside the app and not in it.

```pw
module Notes

import List
import String
import capability.{ User, UserId }
import context.{ current_user }

type Note = Note { author: UserId, text: String }

table Notes
    row   Note
    key   author, text
    owned by author

user query Find(me: User<UserId>, term: String) -> List<Note>
    cache         private
    key           me, term
    on_key_change cancel
{
    List.filter(Notes.of_author(me), note => String.contains(note.text, term))
}

user page Search() {
    route "/search"
    cache private

    signal term: String = ""
    let found = query Find(current_user(), term)

    view {
        <title>Search</title>
        <main>
            <h1>Search my notes</h1>
            <label>Find <input type="search" bind:value={term} /></label>
            <ul>
                {#each found as note (note.text)}
                    <li>{note.text}</li>
                {/each}
            </ul>
        </main>
    }
}
```

`query Find(current_user(), term)` reads a signal, so it is asked again when
the signal changes. `on_key_change` says what becomes of the question that
was already on its way.

### Leave the old question running

```diff fails=PW5309
-    on_key_change cancel
```

```text pw-check
error: [PW5309] `term` keys `found`, and `Notes.Find` declares no `on_key_change`
  --> Notes.pw:27:44
   |
26 |     signal term: String = ""
   |     ------------------------ `term` is declared a signal here
27 |     let found = query Find(current_user(), term)
   |                                            ^^^^ `term` keys `found`, and `Notes.Find` declares no `on_key_change`
   |
   = note: When the signal changes while the old key's read is in flight, that read is stale work. The query says what it does: `cancel` stops it, `supersede` lets it finish and drops its answer, and `keep` lets it finish and asks for the new key after it. In none is an old key's answer shown for the new one (ADR-0152).
   = help: declare `on_key_change cancel | supersede | keep` on `Notes.Find`
```

You type `mil`, then `milk`. If the answer for `mil` is the slower of the
two, it arrives last, and the page shows the wrong list for the right word.
It is a bug you see once a month and cannot repeat.

## The whole app

Here is all of it but the search, with a way to sign in and a way to take a
note away.

```pw file=Notes.pw
module Notes

import List
import capability.{ User, UserId, id_of }
import context.{ current_user }

type Note = Note { author: UserId, text: String }

table Notes
    row   Note
    key   author, text
    owned by author

user query MyNotes(me: User<UserId>) -> List<String>
    cache private
    key   me
{
    List.map(Notes.of_author(me), note => note.text)
}

predicate SignedIn
    says "Sign in to keep notes."

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      SignedIn
    idempotent_by PressId
    invalidates   MyNotes(current_user())
    optimistic    MyNotes(current_user()) as notes => List.concat(notes, [text])
{
    let me = current_user()
    Notes.insert(me, Note { author: id_of(me), text: text })
}

command remove(text: String) -> ()
    requires      SignedIn
    idempotent_by PressId
    invalidates   MyNotes(current_user())
    optimistic    MyNotes(current_user()) as notes => List.filter(notes, note => note != text)
{
    Notes.delete(current_user(), text)
}

user page Home() {
    route "/"
    cache private

    signal draft: String = ""
    signal said: String = ""
    let notes = query MyNotes(current_user())

    view {
        <title>Notes</title>
        <main>
            <h1>My notes</h1>
            <form method="get" action="/sign-in" hidden={SignedIn}>
                <button type="submit">Sign in</button>
            </form>
            <form hidden={!SignedIn} on:submit|prevent={() => match add(draft) {
                Ok(_) => {
                    draft = ""
                    said = "Saved."
                },
                Err(note) => said = "You already have that one.",
            }}>
                <label>New note <input bind:value={draft} /></label>
                <button type="submit">Add</button>
            </form>
            <p role="status">{said}</p>
            <ul>
                {#each notes as note (note)}
                    <li>
                        {note}
                        {#if SignedIn}<button type="button" on:press={() => remove(note)}>Remove</button>{/if}
                    </li>
                {/each}
            </ul>
        </main>
    }
}
```

That is one file, and it is the app: a test runs it in Chromium, Firefox and
WebKit. Read down it once more for what it does.

- Your notes are yours. Nobody else is sent them, and no cache holds them
  for anyone but you.
- A note is on the page before the server has answered, and leaves again if
  the answer is no.
- Open it in two tabs, and each follows the other without a reload.
- A press that arrives twice counts once.
- Signed out, you are not offered the form, and the server would refuse it
  if you sent it anyway.

Now for what is not in it: an API route, a fetch, a call to refetch, a copy
of the list to roll back, a socket. Each is code that somebody writes, and
then keeps in step with everything else by remembering to.

What is in it is mostly what only you could know: whose data it is, who may
change it, and what to say when the answer is no. What is not in it was
worked out from that. Where your program goes against what it says, you have seen what
happens: one reader's notes in everybody's cache, a form the server would
refuse and a list left out of date did not compile.

Where to go from here:

- [Why Pleris](why.md) has more of what the compiler refuses, and what
  Pleris does not do yet. Read it before you decide anything.
- [The tour](tour.md) goes through the language in order.
- [The tutorial](tutorial.md) builds and runs an app on your own machine.
