# Questions

What people ask about Pleris before they try it. The answers are for today,
2026-12-27, and some of them are no.

## What is it?

A language for web apps, with a compiler and a server for it. You write the
data, what the server reads and writes, and the pages, all in Pleris. It is
not a library for JavaScript or TypeScript. It is a new language, and you
would have to learn it: [ten short lessons](learn.md) are the place to start,
and they need nothing installed.

## Should I use it for my project?

Not for one that people depend on. There is no release, you would be among
the first to meet its bugs, and [things you may count on](why.md#what-it-does-not-do-yet)
are missing. It is worth your time if you want to see what a compiler can
catch once a program says whose data it holds.

## Who makes it?

One person, with AI. Claude, Anthropic's model, writes most of the code, and
most commits name the model that wrote them. So no code is trusted because it
looks right: the rules have tests, scripts break the compiler on purpose to
see that the tests notice, and decisions are written down with their reasons.
Nobody outside the project has audited it.

It is free, under the MIT or the Apache-2.0 license, whichever suits you.

## What does it do that my framework does not?

You say once that a note belongs to its author. The compiler then checks the
queries, caches, pages and forms that use it, all against that one line. It
does not follow a note that a command copies into another table
([what is missing](why.md#what-it-does-not-do-yet)).

Others do parts of it, and do them well:

- [Convex](https://docs.convex.dev/realtime) keeps open pages up to date, and
  you never say what a change made out of date.
- [Supabase](https://supabase.com/docs/guides/database/postgres/row-level-security)
  keeps each person's rows to themselves, by rules in the database.
- [Next.js](https://nextjs.org/docs/app/api-reference/config/next-config-js/typedRoutes)
  can check your links, if you turn that on.

If one of those is what you need, use it. They are released, and people run
real products on them.

## Can I use npm packages, or my React components?

No. Nothing from npm runs in a Pleris page, and a page cannot load a script.
You cannot add Pleris to a site you already have, one page at a time, either.
It is a whole app or none.

## How do I style a page?

With ordinary CSS, in the page or in a file of its own:

```pw
module Hello

page Home() {
    route "/"

    view {
        <title>Hello</title>
        <link rel="stylesheet" href="/app.css" />
        <style>
            h1 { color: teal }
        </style>
        <main class="card">
            <h1>Hello</h1>
        </main>
    }
}
```

Give the build the file, and the name the page asks for it by. A font of your
own is given the same way:

```sh
target/debug/pw build --dist dist --asset app.css=app.css hello
```

A value of your program cannot go into a stylesheet. Give an element a class
that depends on the value, and write a rule for each class
([Styling a page](tour-pages.md#styling-a-page)).

## Where does my data live?

In the server's memory while you try things out, so it is gone when the
server stops. Or in PostgreSQL, which you name when you start the server. It
is kept in ordinary tables there, a column for each field, so you can read it
without Pleris. No other database works yet.

Each build writes down its tables, in the file `build/schema.lock` of the
folder it builds into. Keep a copy of the one you released, and give it to the
next check with `--schema-lock schema.lock`. A change that would lose data is then refused until you say what becomes of it,
on a line that starts with `migrate` (PW0366).

## Can my app call another service, or send email?

Not yet. A program cannot name an address of its own to call, and nothing
sends email. There is a payment flow, against a stand-in for a payment
provider and not a real one.

## How do I test my app?

Write a `test` beside the function it is about, and `pw test` runs it
([Tests](tour.md#tests), in the tour). A test calls your functions. It cannot
reach a table, the signed-in reader, the clock or a page yet. For those, start
the app and test it from outside with a browser tool.
[Playwright](https://playwright.dev) is what this project uses, on the app from
the lessons too.

## Why must I write `invalidates`, if the compiler knows what I left out?

So that you can read, in the command itself, what it makes out of date. The
compiler tells you when you forget (ADR-0007).

## What happens if somebody clicks twice?

Two clicks are two presses, and both are run. What Pleris rules out is one
press counted twice, when a bad connection makes the browser send it again.
To refuse the second click as well, let the data say so. In the lessons a
note's text is its key, so adding it twice is answered with "You already have
that one."

## Does a page work without JavaScript?

You can read it, since a page arrives as finished HTML, and a plain search
form works. A button that changes something needs the script, which Pleris
writes for you.

## Where does it run?

On one Linux server, which the project has [scripts to set up](../../deploy/README.md).
It does not run on an edge network or as static files.

## Can people sign in?

Yes, through a provider that speaks OpenID Connect, as Google does (ADR-0450).
You register your app with the provider and put
[four settings](../../deploy/README.md) on the server. This is new, and no
one has signed in through Google with it yet.
Anyone with an account there can sign in. Your app decides what they may do.
On your own machine `PW_IDENTITY=dev-accounts` signs in made-up people, with
nothing to register.

## When will it be released?

There is no date. [What is worked on next](../NEXT.md) is public, and so is
[what is missing](why.md#what-it-does-not-do-yet).

## How do I report a bug, or a security hole?

Open [an issue on GitHub](https://github.com/studiokimeiga/perfect-web/issues).
There is no private address for security holes yet. Nothing is released, so an
issue is the place for those too.

## What is an ADR?

A record of one decision, with its reasons and what else was considered. The
numbers in these pages, such as ADR-0007, are files in
[docs/DECISIONS](https://github.com/studiokimeiga/perfect-web/tree/master/docs/DECISIONS).
[The glossary](../GLOSSARY.md) explains the project's other words.
