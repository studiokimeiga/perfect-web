# ADR-0396: a production host refuses what production may not run, and serves its program alone

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14, L6. Builds on ADR-0285 (kiokun.com is the production target,
served first at a preview address), ADR-0311 (`PW_ORIGIN`), ADR-0399 (a
versioned build), ADR-0401 (kept connections) and ADR-0258 (signed sessions).
It takes from the track of 2026-11-02 (`wip/deploy`), which `master` had
outgrown, what `master` still lacked.

## Context

- **`PW_DEPLOYMENT=production` changed the cookies, and little else.** The
  server still answered a test's controls to anyone: `/bench/clock` moves the
  clock of every reader, `/bench/order` sets an order, `/metrics` says how much
  the site is used.
- **It named what it sends with keys this repository publishes**: a resource
  entry's address and a document's rows could be worked out by anyone.
- **It started without a database**, and lost every reader's writes when it
  stopped. It spoke to a database across a network in the clear.
- **There was no way to run a program that signs no one in.** `guest` signs
  every session in, and is refused in production; the other choice was the
  development provider.
- **A program could declare a page the server never shows**, at `/metrics` or
  under `/command/`.

## Decision

1. **One binary.** A production deployment is the server that every test runs,
   told what it is. It listens on this machine alone. A proxy in front of it
   ends TLS, and says `Strict-Transport-Security`.
2. **It is refused at start, before it opens anything, with every reason at
   once**, where:
   - its origin is not `https`, or nothing signs its sessions;
   - a database is on another machine, as the driver has no TLS. The address is
     not said, since it may hold a password;
   - a setting is a measurement's (`PW_FEED_TRANSACTIONS`), a test's
     (`PW_FEED_SCHEMA`, `PW_TABLES_SCHEMA`), or one it cannot read or run
     (`PW_IDENTITY`, `PW_PAYMENTS`, a session's life, the render seats, an
     upload's limits), or is no text, which had counted as one not said;
   - its program keeps something and its place is not said. That is a database
     for its declared tables, `PW_TABLES_DATABASE_URL`. The adapters written by
     hand for the feed and the store are refused, and so is a program that
     needs one (ADR-0460, 2026-12-27). It is a directory that exists for uploads (`PW_BLOB_DIR`) and
     for the dictionary (`KIOKUN_DATA`, `KIOKUN_APP`, `KIOKUN_CACHE`);
   - it takes uploads and signs no one in. Only a reader who is signed in may
     send one, so none would ever be taken;
   - its build was made for development, with files named by no version.

   What it reads to know what it is (`PORT`, `PW_DEPLOYMENT`, `PW_ORIGIN`,
   `PW_SESSION_KEYS`) is refused first and alone where it cannot be read. An
   empty `PW_DEPLOYMENT` is refused too: it was to be said, and was not.

   A development server is refused at an origin that is not this machine's,
   whoever may sign in, `none` too. It is what a deployment is when
   `PW_DEPLOYMENT` is forgotten, and it serves a test's controls to anyone.
3. **It serves its program's routes, the files its build sends a browser and the
   platform's own routes**, each by the method it is asked for with. Everything
   else is 404, for no session and kept by no cache. What it serves is listed. A
   new control of the development server is therefore not served until someone
   lists it.
   - A page at `/{slug}` is at every path of one part but the host's own. It is
     not at `/metrics`, in production or in development. Nor is it at
     `/app.css` where the build has that file: its own pages ask for it.
   - A file is sent where its name says a type a browser is sent: scripts,
     styles, images, fonts, plain text, a web manifest. What the compiler says to
     the host (`contracts.json`) is not.
4. **`GET /_pw/health` says that it serves**, for whoever watches it, and makes
   no session. The server does not listen until its databases have answered.
5. **It names what it sends with its own key**, made from the one that signs its
   sessions by HMAC, one for each use. There is no second secret to keep, and
   every host of a deployment names a thing alike.
6. **`PW_IDENTITY=none`: no sign-in.** Every session is no one's, `requires
   SignedIn` refuses, and `/sign-in` says that there is none. A session that its
   database still keeps, from a deployment that signed its readers in, is no
   one's either: it is not read. A command is then its program's to refuse, on
   every data layer: one that keeps sessions has none to hold its transaction to.
7. **A reader is told what failed and not why, and so is the log**, on one line. A
   page, a region that did not come, a query that was not read again, a command
   that did not commit, a sign-in and a sign-out are each logged. The words of a failure may hold what a reader
   wrote, or what a database keeps, and no log line holds either (the rule traces
   have had since 2026-10-27). Where the database failed, the log says how, in
   words of the server's own: not reached, out of room, stopped. A reader may
   write what such a failure looks like, so it says so only where the database
   has failed that way within a minute. So does every
   line a server writes once it serves, of its scheduled runs, uploads and
   outboxes too: each goes through the one function that keeps this rule. A
   development server tells a page's reader why, as before.
8. **A program may declare no page or upload at a route the server answers
   itself** (PW7001): `/stream` is the server's, and `/stream/{id}` is not. The
   development server's own pages, `/menu`, `/menu-entry` and `/page/…`, give way
   to the program's instead.

## Where it will run

One small rented Linux server, with PostgreSQL on it and Cloudflare in front,
first at a preview address beside the live kiokun.com. One machine is what
rules 1 and 2 assume, and is enough for the traffic there is: a second host is
possible (ADR-0369) and needs a private network with TLS to its database first.
Nothing is rented, no address is made and nothing is moved without the owner's
word for each.

This is the first of three parts. The second keeps it up (ADR-0446): a bound on
open connections, an end that finishes what is under way, and a log of requests. The
third packages it (ADR-0447): the proxy, the service, the database's backups, a
release and its way back.

## Why not

- **A server of its own for production.** What is tested would not be what runs.
- **Refuse the development server's routes by name.** The next one added would
  be served until someone remembered.
- **A second key for names.** One more secret to make, keep and rotate, which
  protects nothing the first does not.
- **`/_pw/ready`, which asks the database.** One machine has nowhere else to
  send a reader, so the answer would change nothing.
- **`/metrics` behind a token.** Nothing reads it yet.
- **Secrets read from files.** The service manager hands a process its
  environment from a file that only it can read.

## Limits

- **A new signing key renames everything.** Each open page is then told to read
  itself again. A key is changed by replacing every worker at once.
- **A command that did not commit** is answered so, and no more, and the log
  names it. One whose commit was not answered is told that its outcome is not
  known. Arguments that are not the command's are still explained to whoever
  sent them: how many it takes, or which type one does not hold. So is an
  address whose value its page cannot take, and neither is in the log.
- **No one signs in to it yet.** Development accounts and guests are refused, and
  there is no provider to name: a program that takes uploads cannot start, and a
  command that requires its reader to have signed in always refuses.
- **A deployment told neither that it is one nor its origin is a development
  server**, behind a proxy too, and answers what one does. Its service sets both
  (the third part).
- **A sign-in's token that does not hold is explained** to whoever signs in (it
  expired, or is another client's). What its provider or a database said is told
  to no one.
- **How the database failed may be said of another failure**, where a reader
  wrote a failure's likeness within a minute of a real one of that kind.
- **Why something other than its database failed is in no log.** The same build,
  served by a development server, tells whoever asks for the page.
- **A file whose type is not known here is not sent**, a JSON file among them.
  The host cannot tell a program's own from what the compiler wrote beside it.
- The style that only the store's page needs is still on every page that is
  rendered for a request.

## Acceptance

- `compiler/pw-core/tests/reserved_routes.rs`: PW7001, and paths near a reserved
  one that are the program's.
- `src/tests/production_host.rs`: each reason to refuse, alone and together; each
  route served, by its method; each that a development server alone answers, with
  a page at `/{slug}` and at `/{user}/{post}`; each kind of file; what a reader
  is told, and what the log is. One test reads the server's own source, and
  holds every route written there, and every route it lists, to PW7001's list,
  which is the server's own. Another holds every line written there to the log.
- `src/identity.rs`: a kept session where no one signs in; what an origin is.
- `tests/production.rs`: the binary as a process, given a deployment's
  environment. It is refused, a forgotten `PW_DEPLOYMENT` too, waits for its
  database, serves, and names things with its key.
- `runtime/pw-table-postgres/tests/failed_lately.rs`: how a database failed is
  known only where one did.
- `production_host.rs` again, on PostgreSQL: a command that anyone may run
  commits where no one signs in, and one that requires a reader is refused by
  that, on the store's layer, the feed's and a program's own tables.
- `scripts/production_host_mutations.py`, 107 mutants.

`just e14-production-host` records them.
