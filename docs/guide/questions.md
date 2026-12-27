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
catch once a program says whose its data is.

## Who makes it?

One person, with AI. Claude, Anthropic's model, writes most of the code, and
the commits it wrote say so. So the project trusts no code for how it looks:
each rule has tests, the tests are checked by breaking the rule on purpose,
and every decision is written down with its reasons. Nobody outside the
project has audited it.

It is free, under the MIT or the Apache-2.0 license, whichever suits you.

## What does it do that my framework does not?

It checks one thing everywhere. You say once that a note belongs to its
author. The compiler then holds every query, cache, page and form to that,
before anything runs.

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

With ordinary CSS, in a file of its own:

```pw
module Hello

page Home() {
    route "/"

    view {
        <title>Hello</title>
        <link rel="stylesheet" href="/app.css" />
        <main class="card">
            <h1 style="color: teal">Hello</h1>
        </main>
    }
}
```

Give the build the file, and the name the page asks for it by:

```sh
target/debug/pw build --dist dist --asset app.css=app.css hello
```

A `<style>` element cannot hold rules yet, since Pleris reads their braces as
its own.

## Where does my data live?

In the server's memory while you try things out, so it is gone when the
server stops. Or in PostgreSQL, which you name when you start the server. It
is kept in ordinary tables there, a column for each field, so you can read it
without Pleris. No other database works yet.

When you change a table that has data in it, give the compiler the record it
wrote of the tables you released. It compares the two, and a change that would
lose data does not compile until you say what becomes of it, on a line that
starts with `migrate` (PW0366).

## Can my app call another service, or send email?

Not yet. A program cannot name an address of its own to call, and nothing
sends email. There is a payment flow, against a stand-in for a payment
provider and not a real one.

## How do I test my app?

Pleris has no test runner yet. The compiler refuses a good deal of what tests
are written for, but it cannot know that your sums are right. Until there is
one, start the app and test it from outside with a browser tool.
[Playwright](https://playwright.dev) is what this project uses, on the app
from the lessons too.

## Why must I write `invalidates`, if the compiler knows what I left out?

So that you can read, in the command itself, what it makes out of date. The
compiler could fill in the simple cases and may do so one day (ADR-0007). For
now you write it, and it tells you when you forget.

## What happens if somebody clicks twice?

Two clicks are two presses, and both are run. What Pleris rules out is one
press counted twice, when a bad connection makes the browser send it again.
To refuse the second click as well, let the data say so. In the lessons a
note's text is its key, so adding it twice is answered with "You already have
that one."

## Does a page work without JavaScript?

You can read it. A page arrives as finished HTML. Its buttons need the
script, which is small and which Pleris writes for you.

## Where does it run?

On one Linux server, which the project has [scripts to set up](../../deploy/README.md).
Real sign-in does not work there yet, so today that means a site anyone can
read. It does not run on an edge network or as static files.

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
