# STATUS

<!-- Charter §3.4 requires exactly these sections. Keep them. -->

**L7 G3, 2026-12-24. Nested public replies.**
A post can now name another post on the same public table as its
lifetime parent. [The tests](../spikes/own-renderer/server/src/tests/tables_pg/subtree/posts.rs)
compare all six posts before and after a deletion on each adapter.
Grace can remove her reply and the replies beneath it. Her ancestor,
a sibling and a separate thread survive. Tests cover partial parent
keys, missing parents, cycles, child-first insertion and new replies
to a seeded post. The order of ID reservations prevents cycles.
The table bound still applies to the entire table.

A deferred trigger on the initial rows marker could make the first
post its own parent. PostgreSQL now checks the stored ID order and
compares the final parent fields with the ones inserted. The tests
also change the link to a different valid parent or clear it. All
three changes must roll back the rows and the marker together.

Review also found that a deferred rewrite could add an approval
during a catalog refresh on an unbound schema. The adapter now checks
the absence of a release too. A second test exercises a command from
a different approved build on an already open adapter.

```sh
cargo test --locked -p pw-table-memory --test asset_rows compiled_cascade
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server tests::tables_pg::subtree
```

**L7 G3, 2026-12-24. Shared images and PostgreSQL peers.**
The trusted memory host used to refuse every upload declaration.
[Tests](../spikes/own-renderer/server/src/tests/tables_pg/subtree.rs)
now read an image over HTTP on memory and a PostgreSQL peer. Two
replies share the bytes. Deleting the first post preserves them.
Deleting the last stops even conditional reads. Memory cleanup can
retry after identical bytes have been published again. An unknown
commit closes reads and preserves the bytes.

A second approved build could start on the same schema despite a
different set of readers. [Migration 0009](../runtime/pw-table-postgres/src/migrate.rs)
records the approved release on new trusted schemas. The tests cover
competing starts, a restart, unbound adapters and a deferred change
to the record. Existing unbound schemas stay unbound. This requires
the new host code on every peer and a new schema for another release.
The ordinary loader stays closed. G3 and the feed migration remain open.

Reproduce with a disposable PostgreSQL database.

```sh
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server tests::tables_pg::subtree
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-table-postgres --test migrations
```

**L7 G3, 2026-12-24. Live documents on the trusted test hosts.**
The [approved deployment](../runtime/pw-table-postgres/src/subtree/deployment.rs)
now includes templates and named page plans. Before the delivery change,
a committed deletion refreshed the reply caption but the open page's
poll returned no frames. [Server tests](../spikes/own-renderer/server/src/tests/tables_pg/subtree.rs)
check the actual subscription response on memory and two PostgreSQL
hosts. The writer and a peer receive the changed text. Revocation on the
other host before refresh or after queueing yields only a reload.
A reader also reloads after a log gap, a failed rebuild or an unknown
memory commit. Tests check the reader is still authorized before
polling for recovery. The page reads public reply presence. The
ordinary loader and browser command route stay closed. No gate is claimed.

Review reproduced two races. A first render could install deleted
text when a refresh failed before installation. A render holding an
older snapshot could also start a producer after eviction and fill
the shared cache. A first render now retries, and the producer checks
the reader's [last deletion](../spikes/own-renderer/server/src/tables/subtree.rs)
after registering. Affected settled stream regions require a reload.
Stream queries that ran before subscription must still be current
on each installation attempt. The trusted hosts refuse affected
stream regions without a live subscription. If a query or fragment
cannot be read, recovery replaces any unacknowledged batch.
Preflight caught two mutation sites that still referred to the old
epoch comparison and one that moved the old render call inside a
lock. Keep the existing resource comparison and its mutation tests.
The lock check now targets the guarded render call. A declared error
can invalidate a stream's cache entry. The host checks only deletions
so the store can still render its failed recommendations region.

Reproduce against a disposable PostgreSQL database.

```sh
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server tests::tables_pg::subtree
```

**L7 G3, 2026-12-24. Memory publication and fragment refresh.**
The [memory adapter](../runtime/pw-table-memory/src/subtree.rs) holds the
writer and generation cleanup through the materializer's COMMIT. A
refused event or a changed account leaves the rows and image uses
intact. A COMMIT failure after publication closes the adapter and
reports an unknown outcome. [Tests](../runtime/pw-table-memory/tests/asset_rows.rs)
exercise a queued writer, a deferred constraint and suppressed,
modified or duplicated outbox writes.

The [trusted test hosts](../spikes/own-renderer/server/src/tests/tables_pg/subtree.rs)
run compiled query and fragment bodies. The reply summary refreshes
before its badge on memory and two PostgreSQL hosts. A failed refresh
or a gap in the log discards the affected entries. The memory host has
no pages, upload storage or durable retry path. Its adapter tests cover
shared images. Live document delivery and the ordinary loader remain
open work. No gate is claimed.

[Verify 51527378548](https://github.com/studiokimeiga/perfect-web/actions/runs/51527378548)
reported two failed recipes. The forged-constructor mutation omitted
the new inference reference. The PostgreSQL baseline failed at adapter
open. A local regression reproduced a lock timeout there when independent
fixtures used the same upload namespace. Scope the namespace to the
scratch schema while preserving exclusion between hosts of one schema.

```sh
cargo test --locked -p pw-table-memory --test asset_rows lifetime_subtree
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-table-postgres --test asset_rows -- --test-threads=12
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server tests::tables_pg::subtree
python3 scripts/check_is_build_mutations.py
```

**L7 G3, 2026-12-24. Mutation test failures.**
[Verify 51495323983](https://github.com/studiokimeiga/perfect-web/actions/runs/51495323983)
reported eight invalid mutation results across five recipes. The
[assertion check](../scripts/cargo_assertion_results.py) requires each
failure to start at an assertion's own line and column. Use the shared
result assertions for removal and sign-out, and put the rollback check
on its own line. Reproduce with the disposable database below.

```sh
python3 scripts/d2_writes_mutations.py "a write's capability is its table's read" "a command not committed is published" "a command not committed is not undone"
python3 scripts/row_ownership_mutations.py "upload rows omits final touched field uses" "upload rows publishes rows without their registry patch" "the deployment is asked the program's predicate"
test -n "$PW_TABLES_DATABASE_URL" && python3 scripts/d3_postgres_mutations.py "a command writes outside a transaction"
test -n "$PW_TABLES_DATABASE_URL" && python3 scripts/durable_tables_mutations.py "a fenced command's session lock is never given back"
```

**L7 G3, 2026-12-24. Invalidation after deletion.**
The [compiler](../compiler/pw-core/src/tables/lifetime.rs) records
readers of every table in the deletion plan. It rejects a missing or
keyed listener even when a helper reads a grandchild with positive
freshness. The [deployment](../runtime/pw-table-postgres/src/subtree/deployment.rs)
pins the graph and checks it against the plan, contracts and executable
imports before opening the trusted host.

[Two-host tests](../spikes/own-renderer/server/src/tests/tables_pg/subtree.rs)
use PostgreSQL and the resource cache. Both hosts use the same approval. They discard the post
and reply entries on receipt of the committed event. An unrelated
query stays cached. A gap in the log cancels a stale fetch. The
materializer's graph also reaches both levels of derived fragments.
This tests reachability, leaving rendering and document delivery open.
The ordinary loader remains closed. Memory publication is next.

```sh
cargo test --locked -p pw-table-memory --test asset_rows compiled_cascade
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server tests::tables_pg::subtree
```

**L7 G3, 2026-12-23. Trusted server invocation and a durable deletion event.**
The [PostgreSQL deployment](../runtime/pw-table-postgres/src/subtree/deployment.rs)
checks the approved release bytes and uses the node's current grants
for the compiled command and predicate. A deletion and its one compiled
event commit with the receipt. Migration 0008 indexes the outbox by
transaction. Before commit the adapter checks that no deferred hook
replaced the event or inserted another one under an older ID.

The [test host](../spikes/own-renderer/server/src/tables_pg/subtree.rs)
uses the server's account session and verifies the actor at delivery.
[Two-host tests](../spikes/own-renderer/server/src/tests/tables_pg/subtree.rs)
drop the connection before and after the database receives the commit.
Only an exact receipt confirms a lost response. Both cursors read one
event even after a retry. Signing out after commit withholds the answer.

Only the test host can install this deployment. The ordinary loader
and feed remain unchanged. Memory refuses event-bearing deletions.
Proving invalidation for every affected reader is next. G3 is open.

**L7 G3, 2026-12-23. PostgreSQL session checks and retry recovery.**
The [trusted PostgreSQL adapter](../runtime/pw-table-postgres/src/subtree/receipt.rs)
requires a live account for deletion and replay. A retry with the same
session, approved build, interaction and root can recover the answer
after the root is gone. A caller that lost the commit response can
confirm its specific attempt only if the entire stored receipt matches.
Missing evidence leaves the outcome unknown.

[Tests](../runtime/pw-table-postgres/tests/asset_rows.rs) exercise logout,
expiry during a prepared deletion, a new account generation, a lost
commit response and an abandoned attempt. The commit rechecks every
deleted key and the receipt after deferred triggers run. A restored
parent or altered receipt rolls back the entire deletion.

**L7 G3, 2026-12-23. One authorized tree on the trusted adapters.**
The [host](../runtime/pw-host/src/engine/subtree.rs) checks the approved
plan against the open adapter before taking a writer turn. It runs the
predicate on staged rows and requires exactly one request for the selected
ID. The command must return that ID before any traversal. The
[memory](../runtime/pw-table-memory/src/subtree.rs) and
[PostgreSQL](../runtime/pw-table-postgres/src/subtree.rs) adapters
prepare child-first deletes through the existing transaction logs.

The [shared tests](../runtime/pw-table-memory/tests/support/lifetime.rs)
cover denial, missing roots, a second request, a changed ID, a wrong
return value, rollback, sibling trees and indirect image references.
[PostgreSQL tests](../runtime/pw-table-postgres/tests/asset_rows.rs)
also race a reply against deletion, suppress the final delete and drop a
real commit response. A durable receipt and a pending cleanup job survive
the lost response.

Use a disposable PostgreSQL database. Tests that need it can return early
without a URL.

```sh
just preflight
just audit
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::tables_pg:: tests::owned_clock:: tests::protected_migration:: identity::transition_tests:: tests::session_commands:: tests::session_receipt_recovery:: --test-threads=4
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-dev-server --test durable_tables
test -n "$PW_TABLES_DATABASE_URL" && python3 scripts/d3_postgres_mutations.py 'deferred receipt hooks finish' 'ordinary commands asset rows'
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-table-memory -p pw-table-postgres --test asset_rows lifetime_subtree
test -n "$PW_TABLES_DATABASE_URL" && cargo test --locked -p pw-table-memory -p pw-table-postgres -p pw-host --features pw-host/engine
```

**L7 G3, 2026-12-23. Trusted inserts for bounded lifetime tables.**
The [memory](../runtime/pw-table-memory/src/lib.rs) and
[PostgreSQL](../runtime/pw-table-postgres/src/lib.rs) adapters have
explicit constructors for inserts under [ADR-0441](DECISIONS/ADR-0441-cross-owner-deletion.md).
Each independent row consumes a fresh ID from its command or a distinct
negative ID from the one-time seed. A one-to-one extension can share its
parent's full identity. Both adapters check the complete parent key at
prepare, so a command can insert the child first.

The [shared test](../runtime/pw-table-memory/tests/support/lifetime.rs)
runs compiled commands and checks rollback, seed retries, wrong owners
and table bounds. A [two-host test](../runtime/pw-table-postgres/tests/asset_rows.rs)
checks that only one PostgreSQL writer can commit into the last slot.
The ordinary constructors and server loader still refuse lifetime
programs. Production subtree deletion remains disabled.

**L7 G3, 2026-12-23. Compile and check the deletion plan.**
The [compiler](../compiler/pw-core/src/tables/lifetime.rs) checks both
ends of mandatory lifetime links between bounded public owned tables,
emits a separate root operation and records the reachable writes in a
versioned artifact. The [host preview](../runtime/pw-host/src/tables/plan.rs)
checks an independently supplied approval, the loaded imports, the
command's authorization requirements and grants. It predicts upload work
even when the only asset is two edges away and no rows exist.

One imported operation can be called more than once. The trusted
invocation above enforces the limit at execution. The earlier recursive
fixture below remains separate.

```sh
just preflight
cargo test --locked -p pw-table-memory --test asset_rows compiled_cascade
cargo test --locked -p pw-core --lib --test platform_contracts --test tables --test table_owners -p pw-syntax
```

**L7 G3, 2026-12-23. First subtree fixture, no new production permissions.**
The [host traversal](../runtime/pw-host/src/tables/cascade.rs) orders
bounded subtrees child first. The [fixture](../runtime/pw-table-memory/tests/support/cascade.rs)
uses a compiled ownership predicate and root delete on memory and
PostgreSQL. Only the test driver supplies the relationships, plans the
indirect writes and stages the child deletes. The compiler and deployed
host still need to enforce [ADR-0441](DECISIONS/ADR-0441-cross-owner-deletion.md).
The feed has not switched over.

To reproduce, set `PW_TABLES_DATABASE_URL` to a disposable PostgreSQL
database. Without a configured test database, the PostgreSQL test returns
before opening a schema.

```sh
: "${PW_TABLES_DATABASE_URL:?set the scratch database URL}"
cargo test --locked -p pw-host --lib tables::cascade
cargo test --locked -p pw-table-memory -p pw-table-postgres --test asset_rows compiled_subtree
```

**L7's G4, 2026-11-17: an asset on an owned public table**
(`wip/l7-owned-assets`, on G10 and G5). The feed's post keeps its image in
its own row, a `public table` owned by its author, written by them alone
and read by every reader. An asset required a table no one owns, at the
compiler (PW0371) and at the host. Its table is now one every reader reads,
an owned `public table` among them, and never one read by its reader alone,
whose image would be served to anyone by its hash, cached immutably and
kept as one with public images (ADR-0440, amended). Ownership never reached
the asset machinery, so neither adapter changed: two owners' posts at one
id each keep their own image, a reference copied into another's post keeps
the image after its author's delete, which is no erasure (H9's), and such a
write works on the uploads (G10). A public or unowned table's own defect is
told by its own rule alone, and a table read by its reader alone once,
whatever assets it keeps. It is held on memory and on PostgreSQL, through
the compiled commands and the server, and by nine mutants, killed locally;
the pull request's verify runs each script it reaches whole. Its
independent review found six lows, each repaired: among them two
assertions that could not fail, and an image served while any row names
it, which KNOWN_LIMITATIONS now says (ADR-0440's G4, Reviewed).

**L7's G10, 2026-11-17: the uploads' namespace held only by the commands
that work on uploads** (`wip/l7-upload-lock`). On PostgreSQL every command
of a program declaring uploads held the upload namespace's lock for its
life: they ran one at a time across every host, each paid six statements
more, and a note waited five seconds behind a long image post, then failed.
A command now works on the uploads only where its artifact's imports claim,
publish or discard one, or write a table keeping an asset
(`Manifest::work`). Any other takes no lock, costs what it costs where no
upload is declared, and is refused asset work by both layers, so a wrong
answer fails closed (ADR-0440, amended). It is held on memory and on
PostgreSQL, through the adapter and the server, and by nineteen mutants,
killed locally (`e14-d3-postgres-3`, `e14-row-ownership-3` and
`e14-generic-upload-claims` record them in the pull request's verify). Its
review's medium is repaired: a command holding the namespace is served its
host's turn first, never behind the commands without it.

**L7 begun, 2026-11-17: a window over an owned public table** (G5,
`wip/l7-owned-windows`). A relation window's target may be an owned `public
table`, which its owner writes and every reader reads, as the feed's
subscriptions read their authors' posts. A target read by its reader alone
is still refused, and one keeping fields private or rows shared is refused
by its own table's rule, once (ADR-0440, amended). It is held on memory and
on PostgreSQL, the feed's own shape among it, and by six mutants, killed
locally (`e14-row-ownership` records them in the pull request's verify). A
survey of the ports' other gaps is NEXT's L7 item.

**A call's arguments past the flat limit, 2026-11-17** (`wip/wide-import-args`,
one pull request with the asset contract suite, below, which found it): a compiled command passes a host's
operation arguments wider than the Canonical ABI's 16 flat values in its
own memory, a tuple of them at one pointer, so a table's `put` of a wide
row compiles (ADR-0266, amended). Six conformance tests hold it through
the host, and seven mutants, killed locally (`e14-wide-parameters`
records them in the pull request's verify). The asset contract suite's
row keeps two images (19 flat values), and its sixth case holds a
generation the two name, kept while either does, on memory and on
PostgreSQL alike.

**One contract suite for assets, 2026-11-17** (after L5's follow-up, in
one pull request with the call past the flat limit it found, above): `tests::asset_contract` runs five cases (six since
the wide arguments, above) through the server on memory and on PostgreSQL
alike. They cover the same bytes kept again as a new generation, a removed row's collection at its commit, a
failed collection made by housekeeping, and lost or changed bytes answered
`503` before any `304`. Memory answered a commit refused before its
publication "unknown", where PostgreSQL answered refused; memory now
answers refused, for every command on its tables (the guestbook's refused
outbox among them). The suite also found that no compiled command can write a
row wider than 16 flat values, which is next, before L7 (ADR-0440 and
ADR-0266, amended). Four new mutants hold the suite. Run whole
locally, the claims script killed 34 of 34. Independently reviewed: no high
finding. Its medium (a commit refused because another attempt recorded its
interaction first was answered refused, where that record answers it) and
its lows are repaired, each with its regression.

**L5's follow-up, 2026-11-17 (built, not landed):** on L5
(`wip/l5-followups`). Each upload and asset refusal is told by a rule of its
own (PW5604, PW5605, PW0371), and each asset test's refusal by its reason.
Corpus C34 holds each upload and asset rule: R-119 to R-124, beside A-061 and
A-062 (52 accepted programs, 112 rejected, every charter category covered),
and six generality pairs (generality 82 / 82). Writing it found eight
refusals of four rules that named no boundary (charter §16.3); each now
points at its rule's other side (ADR-0440, amended). And the second L5
review's four lows of code are repaired, each with its regression: a failed
upload recipe shows its evidence, the database rule reads a script's URL
wherever it names one, a render is held to its connection's backend, and the
server's tests a mutation script runs by a filter are held to the files its
sources list. And
`e14-row-ownership`, every full verify's longest recipe (11,009 s), runs in
three parts, each a shard's, and d3's first part (9,710 s) in two (ADR-0359,
amended).

**L5, declared uploads, 2026-11-17:** L5a and L5b land as one train from
`wip/l5b-claims`, with master, #118 and #121 merged. Its full verify
(43929087203 at `83ad1ab1`) ran 361 recipes, and 356 passed. Three of the
five that failed were the recipes L5a's verify had failed, whose repairs the
run predates. The other two were a render-merge mutant that one session's
merged reads let live, and WebKit's cut-off test, the known intermittent
failure. Each is repaired or run again at the head: the repairs' verify
(43978661391 at `41a73a48`) passed all 15 recipes they reach (ADR-0440,
"Landing (L5)"). Independently reviewed twice more: no high finding is left open; the second review's medium (the
record's order of repairs and verifies) and its lows of the record are
repaired, and its four lows of code are `wip/l5-followups`'.

**L5b, the server's claim bridge, 2026-11-16:** on L5a (`wip/l5b-claims`). A compiled command claims, publishes and commits a
declared upload through the server, on memory and on PostgreSQL: its
imports bound to an invocation's ledger on the command's own transaction,
its answer sealed with the attempt's nonce, each outcome settling its claims
once (an unknown one from its own raw receipt; absence holds it), and
`servable` admitting an upload a table keeps. Twenty-eight server tests
hold it, among them the seven the decision owed (`Recorded`, an equal-clock
retry by another host, a reconcile the namespace lock delayed, a rotated
reader, a foreign declaration, a live generation's corrupt bytes, a keep
that fails). Thirty mutants hold it too, each killed
(`docs/evidence/E14/generic-upload-claims.txt`).

Independently reviewed: no high finding; its three medium and eleven low
are repaired or recorded (ADR-0440, "The server's claim bridge"). Among the
repairs, a commit its ledger refused before `COMMIT` is answered refused,
and each connection sets the server's keepalives, so a vanished client lets
go of the namespace lock within about a minute.

L5a's review found no high finding reachable in L5a, and every finding live
once L5b opens the guard. So L5 lands as one train from `wip/l5b-claims`,
with L5a's medium findings repaired there:
- an image read takes no lock;
- a database copy is refused its original's blob root;
- one failing collection no longer stops the rest.
Its full verify is above.

**L5a, declared uploads to their claim ledger, 2026-11-16:** on L4
(`7b8fb7cc`), the fifth train of the declared data layer's landing, its
first part (`wip/l5-uploads`): the integration branch's forty-two commits
after `ff57edc7`, to `64f03ec9`, and the claim ledger its worktree held
uncommitted (`018fad14`), ADR-0440's fourth prerequisite short of the
server's claim bridge. An upload is declared in a module of its name (`upload
PostImage`, its route, kinds and bounds), a table that keeps one says so
(`asset image from PostImage`), and its reference is a closed, payload-free
case on the canonical column encoding; the runtime binds each compiled
upload import before any resource callback and admits a table root only on
both grant axes; reference counts are kept per declaration in the memory
layer's row transactions; generations live in enrolled, immutable storage;
PostgreSQL enrolls the namespace and immutable metadata before any row (the
platform's migration 0005) and commits references and storage under
lifetime exclusion; and the generic handler serves a current generation
through a verified read (404 with no current reference, 503 for a live one
missing, before 304). Staging keeps one lease per session and declaration,
bound to its reader. One invocation's claims are held in a ledger
(`uploads::generic`): an attempt nonce kept in the interaction's answer,
pending entries capped at 1,024 and 16 MiB, applied only on this attempt's
own receipt and never released by elapsed time; built and tested on L5a
(61 server tests, 48 of asset rows), it was never built where it was
written. A compiled program's upload imports stay unbound, so one that
claims an upload is refused before any callback: the server's claim bridge
(L5b) binds them to the ledger. The merge's five conflicts: the platform's
migrations (L3's `0004_outbox_removals_marked` landed first, so L5's
`0004_upload_generations` is `0005_upload_generations`, and the three tests
that list or count the platform's migrations say five), their test, the
row-ownership script's test list (both sides'), STATUS (master's kept) and
the docs (the integration branch's 508 lines on the unnumbered decision
moved into ADR-0440, before L3's landing, its typos mended). What git did
not show: 70 tests whose programs predate L2's and L3's rules, each table a
reader's command writes now `written by anyone` (PW6920) and each such
command `requires Anyone` (PW0367). At the merge the workspace's 4,438
tests pass on PostgreSQL 18.6 (26 ignored), and every mutation anchor
matches once (6,253).

**The benchmark baselines' patches, 2026-11-17 (#127):** on
the owner's approval of the downloads, SvelteKit 2.70.4, adapter-node 5.5.8
and Next.js 16.4.5 (ADR-0120, amended), in the workspace's lockfile and the
harness's own, whose Next sandbox installs frozen again. Both stores build
and typecheck, and the contract holds each (81 of 81, its five controls
killed; the museum the same five exhibits). The Node audit reports four
advisories, each still documented: three SvelteKit 2.x has no patch for,
and one 2.70.4 fixes that GitHub's record does not yet say so; the four the
patches fix leave the allow list, and an allowance no advisory matches is
now refused. The owner's standing approval takes each later patch-level
security update to a baseline through the same gates.

**L4, bounded reads, 2026-11-16:** on L3 (`f375b92d`), the fourth train
of the declared data layer's landing (`wip/l4-bounded`): the integration
branch's seventeen commits after `2e2ef45b`, to `ff57edc7`, ADR-0440's
fifth prerequisite. A declared selector's rows are counted
(`count_by_<fields>` and its `_many` form, a set's counts one grouped
aggregate, a zero for each absent selector), windowed (`first_by_<fields>`
and `last_by_<fields>`, a limit per distinct selector, applied by the
database before its rows are returned), counted by a typed order range, and
read through a fixed public-target relation window, on memory and
PostgreSQL, each under the read's own grant and owner. The
merge's six conflicts: `tables.rs`'s four (L4's count, window and relation
readers beside L2's `public` tables and the PW0370 numbering, which master
kept; the table manifest's `public` and `windows` both kept),
`head-only-allow.txt` (PW0370 again, and L4's own entry), the row-ownership
script's test list (both sides', 19 commands, none twice), and the docs: the
integration branch's 454 lines added to the unnumbered decision moved into
ADR-0440, before L3's landing, and NEXT and STATUS kept, an entry each. What
git did not show: nothing the tests found; at the merge the workspace's
4,274 tests pass on PostgreSQL 18.6 (26 ignored), and every mutation anchor
matches once (6,104). The full verify 43809526375 is the record of 355 of
its 357 recipes; the other two failed and are repaired (a test that panicked
at an `unwrap`, a census that missed the relation fixture). An independent
review found no way past the new reads' authority and two low gaps,
repaired, each with a test and a mutant: an owned `public table`'s relation
the host refused, and PostgreSQL's words for malformed direct requests
(ADR-0440, Landing (L4)).

**L3, the platform's prerequisites, 2026-11-13:** on train-34 (which holds
L1, L2 and train-33), the third train of the declared data layer's landing
(`wip/l3-platform`): the integration branch's six commits after
`a9a8d79e`, their decision numbered ADR-0440 and accepted in part. A
generic PostgreSQL host retains the outbox rows it delivers for every host
sharing the database until the shared retention age, tails them and trims
by age with a watermark, where L1 forgot its delivered rows at once; an
`invoked_by Identity` command joins a guest's rows to the account it
became, only on a checked transition of the reader's session, in one
transaction; admitted anonymous callers keep their guest-owned rows; owned
Clock actions keep their scheduled authority. The merge's six conflicts
were two functions at one place, a test helper's comment, two scripts'
lists and the docs; what git did not show, five test commands without
`requires` (PW0367), each `requires Anyone`. An independent review found
no way past the new authority checks; its finding that a host built before
platform 0003 deletes outbox rows unseen is fixed by platform 0004 (any
removal of an outbox row moves the trim watermark), and a guest session's
cookie the client can choose and a lifecycle that does not commit are open
(NEXT). Its recipes, each run whole before the record, found three of the
durable tables' controls the producer could not count and one of the
store's that survived, behind records older than L3's last commits;
each is fixed test first (`71c31395`); and `just ci` refused the trusted
platform contract's hash, which L3's `context.previous_user` had changed
without a word (`f641ba0c`). PR #108's CodeQL gate named seven
alerts in code it touched: five in test code, dismissed as used in
tests, and two at the row generator's key (open on master since #107),
dismissed as false positives: build-time code in a module the page
imports, none inlined. Locally, every recipe L3's scripts change is
green on PostgreSQL 18.6 (second host at four test threads).
The full verify is the record.

**Train-34, 2026-11-13:** on train-33. A list's own code finds its rows
where they were (ADR-0439): a row whose item is the very one at its place, or
as far from the list's end, is the row kept, its key not computed, where
nothing its rows read of the page moved; any other by its key; it says what
it found, and the runtime places the rows by that, a few out of their places
chosen among themselves and a longest run otherwise, a build every list of
which is its own holding no general placing. The first cold swap and remove:
0.99 and 0.88 ms of JavaScript, Svelte's 1.02 and 1.38 (train-33's 1.95 and
0.64 of collection, and 1.39). The builds visited in turn: no cell has
Svelte's swap, remove or clear ahead past its spread, in either engine, cold
or warm, Slow 4G included; against train-33 the swap −4.8 ms and the remove
−2.7 under Slow 4G cold (21 rounds), Firefox's warm visit −8.0 in every press.
Firefox's remove still spends 0.2 ms of script more than Svelte's (the
handler's check of each `Int`, 0.12 of it, the compiler's: NEXT), and its cold
replace 1.5 more than train-33's, untraced. TodoMVC and a server's runtime are
sent the bytes they were; the large list's page is 769 B heavier with Brotli,
and the runtime as the development host sends it, 67,331 B, is bounded at 72
KiB (ADR-0188's 64, amended).

**L2, row ownership, 2026-11-12:** on L1 (`e1133034`), the second train of
the declared data layer's landing (`wip/l2-row-ownership`), landing with
L1 and train-33 under one full verify (`wip/l1-train-33`). A table says
whose its rows are (ADR-0395, with ADR-0407's amendments): `owned by
<field>` keys its rows by their owner and takes the reader's handle, which
only the platform makes, in that field's place in every read and write;
`shares with` answers others a seen row without the `private` fields; a
`public table` is read by anyone and written by its owner; a table a
reader's command writes says `owned by` or `written by anyone` (PW6920);
and a predicate may be written in Pleris, asked by the engine itself from
the command's staging or the query's snapshot, on memory and PostgreSQL.
The guestbook's entries are owned by their author, its `remove` structural.
The merge (`a9a8d79e`, the track and the integration's slice; the second
review's repairs already in its history) had 14 conflicts and 52 receipts
(L1's side); what git did not show, each repaired with a test: PW0367
twice in the registry (the track's is PW0370), PW69xx's owner renamed
(master's `DataPath` kept), thirteen commands without `requires`, and the
`owned` browser role's ports taken by master's rows roles. PR #91's races
and its platform test are rewritten for A, and the integration's clock-run
witness ported. Measured here, each recipe whole with its mutation script (PostgreSQL
18.6): `e14-row-ownership` 94 of 94 mutants killed (L2's 23 among them;
the owned rows in three engines), `e14-durable-tables` 53 of 53 (the
guestbook and the owned rows on PostgreSQL in three engines, the clock
witness's mutant among them), `e14-d3-postgres` 62 of 62, `e14-data-path`
60 of 60 (after the memory adapter's index read was made total: the
script's mutant of another table's state had panicked inside it),
`e14-tables` 44 of 44, `e14-refusal` 23 of 23, `e14-refusal-2` 7 of 7,
`e14-check-is-build` 51 of 51, `e14-who-may-run` 10 of 10, `e14-guide` 75
of 75, the corpus 106 of 106; the workspace's 4,143 tests pass. The full
verify with L1 and train-33 is the record.

**L1, durable tables, 2026-11-12:** on trains 27 and 28 (master at
`d570bdb5`), the first train of the declared data layer's landing
(`wip/l1-durable-tables`), landing with trains 31 to 33 under one full
verify (`wip/l1-train-33`). A
program's declared tables are served durably from PostgreSQL where the
deployment names a database for them (ADR-0397, `PW_TABLES_DATABASE_URL`):
`TablesPg`, a `DataLayer` over D3's adapter behind the same gate as memory;
a command one transaction with its rows, its runs, its interaction's record
and its outbox; one state a render; the reader's session the database's,
each command fenced on it; the platform's records kept bounded by the
host's sweeps. The guestbook outlives its host, killed and stopped, in
three engines. The merge's five conflicts were a generated file, imports
and receipts (the receipts master's, recorded again by the full verify);
what git did not show, each repaired with a test: two test commands
without `requires` (PW0367), the conformance suite counting a
transaction's `BEGIN` against its first write and its first read in a
render, and master's user-keyed runs (ADR-0334, amended) held by no test of
the new layer. Measured here, each recipe whole with its mutation script
(PostgreSQL 18.6, at `3b2caab3`): `e14-durable-tables` 50 of 50 mutants
killed (the guestbook 18 of 18 on PostgreSQL in three engines, 15 of 15 in
memory), `e14-d3-postgres` 56 of 56, `e14-data-path` 60 of 60,
`e14-browser-host-map` 54 of 54, `e14-guide` 75 of 75; master's merge since
reaches none of the five (`ci_plan.py`), and at it the workspace's 4,039
tests pass. Its first full verify (43310750773) passed all but three
strict mutation scripts, which ran every test binary of the server where
they count one; each now names its binary (ADR-0397, Landing). The full
verify with trains 31 to 33 is the record.

**Train-33, 2026-11-12:** on train-32. A planned row that is one element is
its own anchor (ADR-0438): where the packaging reads a planned list's row as
one element a parser keeps whole, it says so in the build's template IR, and
the host and the device write the row's key on its element (`data-pw-row`)
where they wrote two comments; a row a plan makes is its element cloned
alone, its key under the runtime's symbol. The large list's thousand rows are
a thousand nodes, not three thousand. The first "create 1,000 rows", cold:
8.80 ms of JavaScript, Svelte's 9.11 (train-32's 9.78). The builds visited in
turn, eleven rounds a cell: every press of a visit quicker in sum past its
spread (Firefox −21.0 ms cold and −6.0 warm, Chromium −6.0 cold and −4.4 warm
in 21 rounds, Slow 4G −16.7 cold and −28.2 warm); Firefox's warm update
(+4.0) and Chromium's warm clear (+2.6) and
select (+0.5) slower to their frames with no more work of their own, none
slower with each click at a point of the frame interval drawn for its round,
recorded (ADR-0438). NEXT's check: the global limit 51.5 MB against 48.8,
the cold append's first mark-compact still inside it. TodoMVC and a server's
runtime are sent the bytes they were; the large list's page is 472 B heavier
with Brotli.

**Train-32, 2026-11-12:** on train-31. A planned list's rows are kept and made
by its page's own code (ADR-0437, ADR-0434's first step): the packaging writes
each such list's key, hold and making, and a walk to its holes that the
runtime compares with the browser's parse once a plan; what it does not write
it says, and the general code keeps. The agreement holds that code to the
general code row by row, and now holds a planned row to the server's, which
found a row that read `NaN` made again at every render (fixed apart). The first
"create 1,000 rows": 9.48 ms of JavaScript to Svelte's 9.09, from 12.40. The
builds visited in turn: quicker past the spread in Firefox and under Slow 4G,
every press of a warm visit 7.9 ms quicker in Chromium, and a cold append
slower (+6.4 ms in Chromium, +25.8 under Slow 4G): V8's initial global limit,
shrunk by its scavenges' survival, which is lower as a row keeps less, starts
a major collection in it, recorded and accepted (ADR-0437, NEXT). TodoMVC
is sent the bytes it was but the `NaN` fix's (+12 B with Brotli); the large
list's page is 175 B heavier with Brotli for its own code.

**Train-31, 2026-11-12:** on trains 27 and 28, its full verify after theirs
(#106). An `Option` that `List.get`, `Map.get` or `List.find` makes, read
only by the match after it, is never made in a browser's module (ADR-0436):
the match is an `if` on its test, `Some`'s arm reading the payload there,
and a value read again is made from the same test and payload. The large
list's label made three a row; its row-making handlers are 667 bytes lighter
(117 with Brotli) and the store's `dollars_typed` 187; the two builds visited
in turn, eleven rounds a cell, moved no press past its rounds' spread.

**Trains 27 and 28, 2026-11-12:** on train-26, landing together. A list's
rows are made as they changed (ADR-0432): an update, a list made from none
and rows added at its end change the rows in place and put the new ones in
after them as one; a list replaced or cleared goes at once; a planned row is
a plain object, its text written when first read. An `Int` is a number in a
browser's module, as on its wire, and a value the page holds is read as it
is (ADR-0433): no handler copies a list to read it or to write it, and a row
it leaves alone is the very object it read. The two builds of the large list
and train-26's visited in turn by the head-to-head's own visit, eleven rounds
a cell: every press of a cold visit 9.5 ms quicker in Chromium and 61.6
under Slow 4G, a warm visit's within the rounds' spread, and a warm append's
frame later in some rounds, its cause not found (NEXT). TodoMVC's document
128 bytes lighter with Brotli and 1,286 decoded; the large list's 134
heavier with Brotli and 74 decoded. The head-to-head at `8096c4e7`: Pleris
behind in 31 rows and best in 80 (52 and 86 at `87446c10`), the large list's
presses behind in 11 where they were in 29; most of the rows no longer
losses are so because this run's spreads overlap, the other stacks slower in
it too, not because Pleris passed them (ADR-0433's result). Train-30 with
them, after their full verify: a planned row's handlers are noted on their
element, not in a weak map (ADR-0435), the runtime 48 bytes lighter with
Brotli and "create 1,000 rows" 3.4 ms quicker cold in Chromium. A page's own
code rendering its templates is proposed (ADR-0434), nothing of it built.

**Train-26, 2026-11-11:** on train-25. A failure the runtime recovers from is
told the developer (ADR-0431), as the platform tells an error nothing
caught (`reportError`): a press that failed, the page's or a speculation's
module that did not load, a rollback that could not render, a navigation
that could not be finished in place, a boot that failed. A refusal, no
answer and a full store, which the reader is told by name, are not. Each
held by a test of the spec that drives it, in three engines; ten controls
(`just e14-failures-told`). Seven calls: TodoMVC's one script 43 bytes more
with Brotli, the large list's 12. The head-to-head at `87446c10`, trains 25
and 26 together: TodoMVC's first load as sent 19,975 (Svelte's 20,821);
Pleris behind in 52 rows and best in 86. Trains 25 and 26 land together:
GitHub's runners could not resolve the Ubuntu mirrors for hours, and
train-25's own full verify (43053690319) failed in setup alone, so
train-26's (43069176405, at `87446c10`, 24 shards) is the record of both:
every recipe and the three browser suites green, in its second attempt, its
first having passed them and three shards' evidence refused upload by
GitHub's artifact service in its incident of that evening.

**Train-25, 2026-11-11:** on train-24. A production page reports nothing to
its tests (ADR-0430): each thing the runtime tells them, `window.__pw`, its
log and its hooks, is a statement labeled `REPORT`, which a production build
drops, arguments and all, unless it is built `--report` for a suite that
reads it; nothing the runtime does reads a report. TodoMVC's one script is
46,090 bytes, 15,360 with Brotli, from 48,670 and 16,054; the large list's
43,760 and 14,950, from 45,639 and 15,526; a server's page's runtime 66,522
and 21,811, from 71,794 and 23,247. A test that reads a report is tagged
`@report`; `e14-device-runtime` runs the rest on the builds as served. The
head-to-head at `afb99fe3`: TodoMVC's first load as sent 19,908 (Svelte's
20,821), decoded 63,178 (57,354); the large list's 16,507 (13,242) and
48,399 (35,039); the store's 27,375 (SvelteKit's 35,020). Pleris is behind
in 56 rows and best in 90, from 36 and 77: the rows that crossed to behind
are presses and paints the train does not touch, each stack faster in this
run, so that spreads which overlapped before no longer do. Its full verify
(43053690319, at `afb99fe3`, 24 shards) is the train's record.

**Train-24, 2026-11-11:** on train-23, landed with it. `pw build --dist`
builds a whole app (ADR-0429): the standard packages added, a directory
read for its `.pw` files, checked as `pw check` checks, its artifacts, its
runtime and each asset written, packed for production on asking, and last
its sources by their digests; only an app's build is replaced. Each app's
build script is one command and builds, byte for byte, what it built
before. The head-to-head at `1de39139`: the large list's build is 5 lines
(React's 24, Svelte's 27), the row Pleris's; TodoMVC's 10 (Svelte's 44).
Pleris is behind in 36 rows and ahead in 77, most of the change the run's.
Its full verify (42969400003, at `1de39139`, train-23 with it) passed 353 of
354 recipes and the browser suites: `e14-guide`'s controls read a refusal
by `pw check`'s summary, which guestbook.sh no longer prints, and read
`pw build`'s now (75 of 75 killed here). The pull request's verify
(43024928007, at `a6162437`) passed it and `e14-guide-producer`, and the
push to master records both (ADR-0281). Its audit found six of
train-23's functions above their ceilings: two are added and four raised,
each to the score it landed with and one (ADR-0411's analyzers).

**Train-23, 2026-11-11:** on trains 20 and 21. What a device's page holds is
what its build reaches (ADR-0428): its runtime holds no command's refusal
and reads a graph only where a file of its build writes one; what a page's
handlers write alike is in its module once, where each name means what it
meant in each; and a validator is 22 characters. The head-to-head at
`06408e2d`: Pleris is behind in 50 rows and ahead in 79, from 60 and 84.
TodoMVC's first load is 20,668 bytes as sent, Svelte's 20,821: the row is
Pleris's. The large list's is 17,117 (13,242). Its full verify
(42960802223, at `ae9cf7e0`) passed every recipe and browser suite.

**Trains 20 and 21, 2026-11-11:** on trains 18 and 19. A page alone in its
build is one document (ADR-0426): its runtime, its code and its build's
handler table in the page, one request where the large list made four and
TodoMVC four. A row a plan makes is computed (ADR-0427): each hole alone,
its markup only when read, its nodes by their siblings, and what its
handlers capture read as one is pressed; the browser's module finds an
`Int`'s overflow as 64 bits wrap it and holds a list of literals once. The
head-to-head at `71987e54`: of 264 rows, Pleris is ahead in 84 and behind
in 60, from 77 and 70. Creating a thousand rows is behind Svelte by 2 to 9
ms in each engine, where it was 13 to 27; ready to use is Pleris's or level
in Chromium and Firefox for both apps. Bytes: the large list 17,819 (Svelte's
13,242), TodoMVC 21,203 (20,821). Their full verify (42919314507) passed 352
of 353 recipes: in `e14-device-runtime`, two controls survived, coverage the
trains had taken away, and both are killed (ADR-0426's and ADR-0427's
consequences); the recipe runs again in the pull request's verify. WebKit's
cut-off test passed in the trains' run, as in both of train-19's; it stays
in NEXT until master's nightlies pass it too.

**Trains 18 and 19, 2026-11-10:** on train-17. A planned row is written
when it is read (ADR-0420); a list a signal holds is a block of its own
(ADR-0421); a row of such a list computes what it shows from its item and
the signals (ADR-0424); `List.range` (ADR-0422) and `List.swap` (ADR-0425);
and a dropped command is its session's (ADR-0423). The large list counts 77
lines (Svelte's 81, React's 99), from 116, and TodoMVC 179, from 188.
Measured by an A/B beside the record: making a thousand rows is a few
percent faster in Chromium and unchanged in Firefox, about one and a half
times Svelte's still; in Firefox a selection costs a millisecond more and
an update of every tenth row two. The head-to-head at `7ac4f20c`: of 264
rows, Pleris is ahead in 77 and behind in 70, from 73 and 71. Numbered
before their run (ADR-0281, amended). WebKit's cut-off test passed in both
of this train's full verify runs (42825062947 and 42869095436), after
failing in two of train-17's four; it stays in NEXT until master's
nightlies pass it too.

**Train-17, 2026-11-10:** on train-16, the rows train. A press changes only
what it changed (ADR-0417): on a page that talks to no server a block's keyed
rows are made by key, a row whose value and reads are unchanged is kept with
its nodes, only the rows out of place move, a list whose rows keep their shape
is made from one parsed row, and presses are heard at the document. Another
tab's write waits its turn (ADR-0418). A device's runtime holds what its
build's pages use (ADR-0419), and a server's runtime leaves the device's code:
the store's first load is 28,109 bytes as sent, from 30,721. A subscription
held long looks once a second (ADR-0402, amended). The large list
(`examples/rows`, krausest's operations) is the head-to-head's third app,
beside React and Svelte, and a template's text is laid out as the browser
shows it. Found on the way: the layout rule had left the store's recorded
templates behind, and `e10-build`'s record only lost a line; it now fails on
any artifact that differs. WebKit's cut-off test failed in two of four verify
runs of this branch, once with its network process gone and once with a long
poll never answered, and passed in the other two; train-18 keeps a dropped
command to its session and records the server's trail when it fails. The
head-to-head at `2d2b57ea`: of 264 rows, Pleris is ahead in 73 and behind in
71, where it was behind in 79 at `6a112c3d`: 52 of them the large list's
(making, appending and replacing a thousand rows; its 19.3 KB page to
Svelte's 13.2), TodoMVC's 10, the store's 9.

**Train-16, 2026-11-10:** on train-15, the size train. A page no reader decides
is one document, compressed and revalidated as a file is (PR #96, ADR-0409). The
browser renders with a page of JavaScript, 5 KB as sent where the WebAssembly
was 77 KB, held byte for byte to the server's renderer in every run (PR #99,
ADR-0411); every page decides in its runtime, held to `pw-resume`, so no build
holds WebAssembly (PR #97, ADR-0410, ADR-0414). A page's code is one module
(ADR-0412). A page that talks to no server starts a runtime of its own
(ADR-0413). A page's stylesheets, small together, are part of its document
(ADR-0415), and a build's stylesheets draw with their own images (ADR-0416). A
subscription is held until something happens, up to 25 s (PR #87, ADR-0402, with
its review's three repairs), and an open page asks about 2.4 times a minute
where it asked 29.7. The differential test found two crashes in the server's
renderer, both fixed: `escape::decode_entities` panicked on an address with a
wide character at byte 12, and `each_changes` when a list's new items repeat a
key. An independent review found three defects before this landed, each fixed
with a test and a control: the cascade order of inlined stylesheets, a dead
handler where a bundle lacked a piece, and an uncapped `hold=long`. Two controls
had counted a mutant killed that did not build, their replacements written
against code that had moved since 2026-10-25; both are written against the code
as it is, and recorded again. The head-to-head at `3b0e7c4f`: of 151 rows,
Pleris is ahead in 55 and behind in 16, where it was behind in 31 at `58b0b2ca`.
TodoMVC's first load receives 22,623 bytes (Svelte 20,821, React 70,085), and a
repeat visit 240 (Svelte 759); the store's first load 27,659 (SvelteKit 35,033,
Next.js 140,208).

**Train-15, 2026-11-08:** on train-14, it lands keep-alive (PR #86, ADR-0401)
with its review's repairs, TodoMVC's checkbox drawn in CSS (PR #81, ADR-0367
amended; its WebKit failure was the test measuring device pixels), and every
workflow action pinned to a commit with `verify`'s token scoped to reading.
The host sets `TCP_NODELAY` on each connection: keep-alive had made each
answer wait on Nagle's algorithm, and the store's median latency under load
was 43.7 ms at `3355a8f2`. The head-to-head's load generator no longer
times a request from before it was sent (a static host's median latency
read -0.06 ms). pleris.dev shows the head-to-head's record (ADR-0408): its
tables, its standing (of 151 rows, Pleris is ahead in 51 and behind in 31,
at `58b0b2ca`) and a page of every row, `/measured`, read the record's JSON
when the site is built. A put on PostgreSQL is answered from the row its
statement replaced (ADR-0393 amended): at read committed one that waited
on another command could publish no new version of a table it changed.
Longer holds (#87, ADR-0402 reserved) stay held.

**Train-14, 2026-11-07:** the owner asked that every open PR be merged. Train-14
merges, onto `5d4d4d55`: PR #73 (24 verify shards), #71 (the scheduled-order
race), #72 with the closed-table cache repair (ADR-0394), the performance stack
#68, #75, #76, #78, #85 (ADR-0392, ADR-0398 to ADR-0400), pleris.dev
#77, the compiler changes #79, #80, #82, #84, #83, #88, #89, #90
(ADR-0403 to ADR-0406), and E14's agent telemetry #64 (ADR-0391). It lands only on its own green `ci` and `verify`.
- Corpus C32: 44 accepted, 97 rejected programs, every charter category
  covered; generality 67 / 67 (`image_without_alt` and `who_may_run`).
- Held, each with its reason in [NEXT](NEXT.md): #86 and #87 (a review
  found a request-smuggling hole and a 25 s recovery wait), #91 (not adopted:
  ADR-0407 rules for `owned by`), #81 (its
  checkbox test fails in WebKit), #74 (experimental; claims ADR-0394), and
  the dependency updates.

The paragraphs below are dated history: #72 and the cache repair are merged.

**Local row browsers and PostgreSQL, 2026-11-03:** code/test source
`6b31f4ba` passed the whole row 71/71, data-path 60/60, D3 PostgreSQL 60/60,
durable 51/51 and refusal 23/23 + 7/7 campaigns, and local CI (server
951 passed, 9 ignored). The same six owned-row browser checks
pass on memory and PostgreSQL in Chromium, Firefox and WebKit. Command
predicates use their existing fenced PostgreSQL transaction; fresh query predicates
and bodies share one snapshot. Independent final review is clear. Only hashed
generated receipts were dirty CI inputs. Both original worktrees are preserved.
These are local implementation results, not hosted landing evidence. See the
[execution record](diagnostics/row-browser-postgres-2026-11-03.md); the older continuation sections below are history.
The protected feed/store migration, H3/H4 and hosted landing gates remain open.

**Local continuation, 2026-11-02:** freshly fetched `origin/master` is
`5d4d4d55a36f52ea556aa8f2af3e70b1150ffcf6`. D3 (PR #66), the added-table
reference repair (#69), session overlap (#67), and the disk-fixture repair
(#70) are in that history. The dated train/D2 queues below are historical,
not instructions to repeat completed tracks. PR #72's declared-data routing
and guestbook are still unmerged at `687dd922`; its exact-head hosted CI and
verify workflows report success, but this continuation has not independently
audited every recipe artifact. Row-ownership's existing dirty work is preserved.

The completed cache slice is on `fix/tables-cached-refusals`. The current
2026-11-03 continuation is `fix/row-data-integration` in the same checkout:
recovery snapshot `b407ede4`, combined baseline `cb34e638`, and snapshot
repair `a35da34a`. The original row worktree's branch, index and 20 edited
files remain untouched. Code/test source `497c0a6c` passed the whole row
campaign (68/68), data-path (60/60 and 15 browser checks), both refusal parts
(23/23 and 7/7), and local CI (server 918 passed/9 ignored). Independent final
review is clear. Only four hashed generated receipts were dirty CI inputs;
these are local source results, not published-head landing gates. See the
[integration record](diagnostics/row-data-integration-2026-11-03.md)
and the [cache record](diagnostics/tables-cached-refusals-2026-11-02.md).
This is local implementation evidence; no new landing or production claim.
The paid E14 study remains deferred.

**Local cache-fence result:** code/test source `b496bdc3` passed the whole
`just e14-data-path` gate (60/60 controls; 15 browser checks across three
engines) and `RUST_TEST_THREADS=8 just ci` (server 907 passed/9 ignored).
Independent read-only final review has no outstanding findings. CI's only
dirty input was the generated data-path receipt, retained by hash. The
[execution record](diagnostics/tables-cached-refusals-2026-11-02.md) distinguishes
local source evidence from the still-pending hosted landing gates.

**Supply-chain follow-up, 2026-10-29:** published `88f577a2` is blocked by
both actual CI Node audits: HIGH GHSA-3f7j-7jwc-fxfj in Cypress's
`systeminformation` 5.33.15. Rust audits passed. ADR0371 records the verified
upstream 5.33.16 patch, range-scoped override, unchanged audit policy and real
Windows sanitizer regression. Require a fresh complete audit, frozen installs,
affected Cypress verification, all local/session checks and every planned
hosted gate on the successor commit before merge. Earlier partial results
remain historical.
See the [dependency follow-up](diagnostics/systeminformation-security-2026-10-29.md).

**Pre-publication follow-up, 2026-10-29:** local candidate `8da9ab54` passed
preflight and Ruff but failed Fallow on three introduced complexity findings.
It was never pushed. ADR0172 records the small ownership/helper refactor, with
the original failure retained. Require fresh preflight, Ruff, Fallow, thirteen
lifecycle cases, the affected browser/module campaign and every planned hosted
gate at the successor's immutable commit before merge. No `8da9ab54` gate credit
transfers to that successor.

**Renderer failure follow-up, 2026-10-29:** `eb28ac01` remains failed and
unmerged. Verify run 40637144982's actual 153-recipe inventory contains two failed
computed-renderer recipes; all 14 green shell jobs do not clear them. Reading
those errors exposed unsent speculation retained after a native render failure
and renderer-generation publication/retirement gaps. ADR0172 records the
working repair, real-Wasm browser regressions and thirteen lifecycle seam tests.
See the [diagnostic record](diagnostics/session-renderer-failures-2026-10-29.md).
Reproduce with `python3 -m unittest -v scripts/tests/test_renderer_contract.py`,
`just preflight` and `just e14-press-modules`; require full browser and every
planned recipe/CI/security gate at the final immutable commit before merge.

**Command cleanup diagnostic follow-up, 2026-10-28:** a direct real-`psql`
synthetic-URI probe found command-producer cleanup stderr retaining its password.
The working cleanup-only launch policy and three additive real-child regressions
are recorded under ADR0389. Actual two-database owned-schema neighbors preserve
stdout/status evidence; ordinary native diagnostics remain unchanged. The26
command authority controls stay intact. Reproduce with
`python3 -m unittest -v scripts/tests/test_session_command_mutations.py`,
`just preflight` and `just e14-session-command-authority`; require all fresh
planned hosted gates at the next immutable head before merge. `5371f0f2` passed
CI/security/full browsers but remains unaccepted with this finding and unfinished
recipes; no prior execution is transferred to the successor.

**Evidence archive follow-up, 2026-10-28:** `a67c2111` failed its fresh Ruff
and Fallow gates because five historical source snapshots were stored with
executable extensions. Raw local red reproductions and byte-preserving gzip
storage repair are recorded under ADR0367. Actual source/spec/producer and
analyzer policy are unchanged. Require `just preflight`,
`python3 scripts/quality_delta.py --base a0db8884deb2b3ba37faee59afcdee44a92c6b1c`,
Fallow audit against that base, and every planned final-head hosted gate before
merge. Both f1 and a67 failed candidates stay unaccepted.

**PR62 gate follow-up, 2026-10-28:** `f1d19c8e` remains failed:
verify40617180819's actual `e14-todomvc` returned1 although the recipe shell
job succeeded. The clear-count control timed out clicking after a transient
visibility check. ADR0367 records the completed-row precondition repair and
its bounded50-case diagnostics; the timing explanation remains inferential.
Reproduce the whole affected gate with `just e14-todomvc`. All43 controls,
full browsers and every planned recipe/CI/security gate require a fresh exact
published commit before merge. Earlier green jobs do not clear this failure.

**Session follow-up, 2026-10-27:** PR61 merged at
`a0db8884deb2b3ba37faee59afcdee44a92c6b1c`; the earlier continuation notes
below retain their historical scope. The current follow-up remains unmerged.
Private upload generation/dispatch/publication and receipt decode/recovery
failures are reproduced and repaired locally under ADR0389. See the
[follow-up record](diagnostics/session-followup-2026-10-27.md). Local diagnostic
runs do not satisfy final-head gates. Required commands are `just preflight`,
`just e14-upload-authority`, `just e14-session-receipt-recovery`, the unchanged
whole command/scheduler and reached legacy recipes, and the final published
CI/CodeQL/browser/recipe plan before merge.



Local continuation 2026-10-26: `wip/session-revocation-20261026` is an
unmerged implementation branch; its immutable-reader slice and remaining gates
are recorded in [the scoped continuation record](diagnostics/session-readers-2026-10-26.md).
The master worktree was observed at `a13b3c3806b928d4a7e135819d58ff5f39c2a6a6`,
matching fetched origin/master. The dated integration ledger below is historical;
no new hosted-CI or complete-session acceptance is asserted by this local work.

Local diagnostic continuation 2026-10-27: the complete check audit also found a
push-CI PID-publication fixture race and a failing aggregate CodeQL security gate.
Repairs and raw regressions are in [the command continuation record](diagnostics/session-commands-2026-10-27.md).
Focused reproduction: `python3 -m unittest -v scripts/tests/test_producer_ownership.py`;
`cargo test --locked -p pw-dev-server --bin pw-dev-server -- identity::invocation_tests:: --test-threads=1`;
`cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::session_commands:: --test-threads=1`.
Final gates remain `just preflight`, `just e14-session-command-authority`,
`just e14-scheduled-replay` and the planned hosted CI/browser/recipe checks at one
new immutable head. No earlier head's result authorizes its merge.
The next trace follow-up adds the actual child-stderr privacy regression and
two controls; the canonical command inventory is now 26 controls, with all
prior controls retained. The 9fed campaign was cancelled and supplies no full
acceptance. Its aggregate security findings also remain failed historical
evidence; only the next exact-head result can clear them.

CI follow-up 2026-10-27: actual recipe artifacts refused the `2f5798b1`
candidate despite passed local gates and green runner shell jobs. The database
environment, real Clock/payment fixture, explicit producer inventory and second
tab's sign-out boundary are repaired with separate reviews and raw regressions
in [the CI follow-up record](diagnostics/session-ci-followups-2026-10-27.md).
The next exact composed head must include the full PostgreSQL server partition,
bounded-statement and ownership mutation recipes, and the final hosted artifact
summary. No old-head or incomplete result clears those obligations.

Reviewed 2026-10-21 against master `e7664d2eb01aa8c6e91df594bd7270a84a8bf8de`,
train-12's landing, and its completed hosted runs. The
[snapshot at that landing](STATUS-HISTORY-2026-10-21.md) and
[the prior ledger](STATUS-HISTORY-2026-10.md) remain verbatim, including
failed runs, corrections and their original scope.

## current milestone

The 2026-11-02 continuation is **E14 app-layer correctness**: generic declared
data, row authority and real application witnesses. The paid agent study is
deferred. Current fetched-main and local-branch facts are above; the dated
integration checkpoints below retain their original scope.

**Integration checkpoint2026-10-26:** master `0035f923` contains PR54's
image-privacy repair and PR59's unused Wasmtime disk-cache dependency removal,
both landed by ordinary fast-forward to the exact tested heads after independent
reviews and all published gates. The prior current Zstandard advisory blocker
is repaired without an audit waiver. Post-merge reruns are separate from those
passing pre-merge gates.

PR55's derived-purity producer repair is still awaiting its final integration
head gates, and PR56 remains a design document rather than a dating app.
Outbound HTTPS and staged D2 table writes are queued foundations; generic
server routing/principal policies, unified business/platform transactions,
migrations and private-media/session authority remain unfinished.

PR59's canonical exact-source proof at `109f459e` is
[verify40341658053](https://github.com/studiokimeiga/perfect-web/actions/runs/40341658053):
`just e8-host` and `just e14-compiled-once`, fetched with
`just evidence-fetch 40341658053`. Receipts are
[artifact-audit](evidence/E8/artifact-audit.txt) and
[compiled-once](evidence/E14/compiled-once.txt). Host audit105passed/0ignored;
server suite771passed/9ignored and1.71GiB peak; ignored cases get no credit.
The2compile-once controls remain legacy producer evidence. Older ledger
statements below retain the scope/date of their review.

**E14, the AI benchmark**, ahead of E11-E13 under the owner's 2026-10-02
ruling ([ADR-0119](DECISIONS/ADR-0119-e10-closes-and-the-ai-benchmark-comes-next.md),
[E14 plan](milestones/E14.md)). The offline harness and reference tasks exist.
Agent runs still require the owner's choices of models, budget and how
Pleris is taught to an agent. Compiler and browser tests establish no agent
benchmark. Numbering remains engineering E0-E15, public proofs P0-P9 and
risk experiments RQ-* ([charter](../PROJECT_CHARTER.md)).

**Train-12 landed on master on 2026-10-21** at `e7664d2e`: generic-result
and effect repairs, device-local data and TodoMVC, cross-host database
checks, verification and producer repairs, security pins, component
namespaces, keyed-read retry and effect convergence (ADR-0351, ADR-0365 to
ADR-0380). The [acceptance record](diagnostics/train-12/acceptance-record-2026-10-21.md)
states what its evidence proves and what it does not.

**Train-13, verified, not landed** (`track/train-13`): `command-deadline`,
`press-modules` and `e14-readiness`, merged at `c57e5570`, and the benchmark's
Next.js baseline moved from 16.3.8 to 16.4.1 for three advisories (ADR-0120,
amended). At `5a4378fe`, CI [39892760379](https://github.com/studiokimeiga/perfect-web/actions/runs/39892760379) and verify [39892771765](https://github.com/studiokimeiga/perfect-web/actions/runs/39892771765)
passed. Its [acceptance record](diagnostics/train-13/acceptance-record-2026-10-22.md)
holds each track's runs, the failed ones among them. The owner approved
landing it once exact-commit CI and the track verification pass at its
head.

**Verified, not landed:** track `command-deadline` (`wip/command-deadline`,
[ADR-0381](DECISIONS/ADR-0381-a-commands-send-is-answered-within-its-deadline.md)).
Each send of a command now has ten seconds for its whole answer and is then
sent again as `retry` allows, so a press settles in bounded time; a send held
for the command before it waits its turn. At `bfda9ae5`, CI
[39658029334](https://github.com/studiokimeiga/perfect-web/actions/runs/39658029334)
and verify [39658074296](https://github.com/studiokimeiga/perfect-web/actions/runs/39658074296)
passed (141 reached recipes, `e14-pleris-controls` and the three browser
engines); the evidence is fetched at `973fbbcc`. Landing waits for the
owner's approval and for exact-commit CI at the landed commit.

**In review, not landed: upload image metadata repair** (PR #54, track
`upload-metadata`,
[ADR-0383](DECISIONS/ADR-0383-an-uploaded-image-is-kept-without-its-metadata.md)).
The preceding status incorrectly called the PR landed. Master remains
`4345726a2db9a12a8bfb5c755cd4e80ee90585d5`; the older `58591617` and
`818f4278` results are historical track evidence. Integration review and
subsequent research found additional ICC, container, staging-accounting and
PNG/APNG compressed-stream privacy gaps. The revised source
`1afd58fcfc66434070422b3112debeac94bad07f` passes exact CI
[40264422871](https://github.com/studiokimeiga/perfect-web/actions/runs/40264422871)
and whole upload verification
[40264616606](https://github.com/studiokimeiga/perfect-web/actions/runs/40264616606):
117 native and 45 browser baseline cases, all 146 strict mutation controls,
and the three browser suites. All nine reached recipes have canonical evidence: the remaining eight
passed [40265548018](https://github.com/studiokimeiga/perfect-web/actions/runs/40265548018),
including three full-browser repeats of 1,357 passed and 20 skipped each
(the skipped cases receive no passing credit). Exact final publication/PR
gates must still pass before merge. Unsupported complex ICC profiles are dropped; browser-
ambiguous APNG interleaving and excessive expected filtered extent refuse
with an unsupported diagnostic. Numeric color values, pixels, existing
stored media and private-media authorization/revocation remain outside this
metadata-minimization claim.

## last passing commit

Latest local source: `6b31f4ba3468fdd50d0fb4ce357a86b0e571f9b6` passed the complete browser/PostgreSQL
and row/data/refusal gates plus local CI recorded above. Its later evidence
commit changes documentation and receipts only. This supersedes the older
local passing-source note below; no published-head acceptance is asserted.

Local continuation source `b496bdc34467269c2b436350ba1cfb2a52e268ed` has the
data-path and local CI receipts recorded above, including the generated-input
qualification. No master promotion is asserted. The master acceptance record
below is historical as of 2026-10-21; the fetched-main checkpoint is at the top.

**Latest verified master:** `e7664d2eb01aa8c6e91df594bd7270a84a8bf8de`
(train-12), fast-forwarded from `track/train-12` without rewriting history.

- Exact-commit CI passed where the commit was published:
  [39567756677](https://github.com/studiokimeiga/perfect-web/actions/runs/39567756677)
  on `wip/train-12-state`,
  [39575516309](https://github.com/studiokimeiga/perfect-web/actions/runs/39575516309)
  on `track/train-12` and
  [39584219053](https://github.com/studiokimeiga/perfect-web/actions/runs/39584219053)
  on `master`, each with x64, ARM and license/advisory checks.
- Automatic track verification
  [39575516650](https://github.com/studiokimeiga/perfect-web/actions/runs/39575516650)
  planned the four recipes the canonical plan still required, `e10-browser`
  and the legacy `e8-wit`, `e10-component` and `e8-contracts`, and passed
  them and the full Chromium, Firefox and WebKit jobs.
- On master, verify
  [39584218974](https://github.com/studiokimeiga/perfect-web/actions/runs/39584218974)
  (push) and the scheduled
  [39596027504](https://github.com/studiokimeiga/perfect-web/actions/runs/39596027504)
  planned no recipe, the source's evidence being current (ADR-0281);
  failure census
  [39584219332](https://github.com/studiokimeiga/perfect-web/actions/runs/39584219332)
  passed.

Before its record commit, the landed source `ec15e5b1` passed
[CI 39558466827](https://github.com/studiokimeiga/perfect-web/actions/runs/39558466827)
and [verify 39558474966](https://github.com/studiokimeiga/perfect-web/actions/runs/39558474966);
the [acceptance record](diagnostics/train-12/acceptance-record-2026-10-21.md)
reconciles the earlier eligible recipe records.

**Previous landing:** `115895de63d336352cd9051a828257abb92afedb` (train-11,
2026-10-20), with [CI 39489264202](https://github.com/studiokimeiga/perfect-web/actions/runs/39489264202)
and [verify 39489264142](https://github.com/studiokimeiga/perfect-web/actions/runs/39489264142)
at that exact commit. Older snapshots and failed or cancelled runs remain in
the [landing snapshot](STATUS-HISTORY-2026-10-21.md#last-passing-commit) and
the [last-passing ledger](STATUS-HISTORY-2026-10.md#last-passing-commit).

## completed gate items

On master since PR #53 (`4345726a`, 2026-10-25), ADR-0338 D2's read path
([ADR-0385](DECISIONS/ADR-0385-a-component-reads-its-tables-through-the-table-gate.md)):
a compiled component reads declared tables only through the table gate,
each import typed as `tables.json` declares before instantiation, each
answer held to its read; [evidence](evidence/E14/table-host.txt) by
`just e14-table-host`, 49 of 49 mutants killed. Writes and the other reads
are implemented on this unmerged branch under ADR-0386, with whole updated
campaigns and final review pending. Generic server routing, atomic platform
records, durable storage and an app with no Rust data layer remain.

Landing with its PR (2026-11-02), ADR-0338 D3, declared tables on PostgreSQL
([ADR-0393](DECISIONS/ADR-0393-declared-tables-on-postgresql.md)):
`runtime/pw-table-postgres` serves any program's tables.json behind the
memory adapter's interface, schema made once under a lock and drift refused,
one statement per primitive, a command one serializable transaction with
its interaction record and outbox; independently reviewed, with eight
repairs (nested floats exact workspace-wide, among them);
[evidence](evidence/E14/d3-postgres.txt) by `just e14-d3-postgres`, 49
tests and 53 mutation controls, at the landing's verify run. The
development server's layer over it (`data-path`), a shared adapter trait,
scheduled runs and the outbox's reader remain.

At train-12 source `ec15e5b1`, the latest complete campaign detects all
43 TodoMVC, 62 device-storage and 50 second-host faults, plus TodoMVC's
8 compatibility, 55 Cypress producer and 17 strict producer controls.
TodoMVC's official Cypress suite passes 29 of 29 on the pinned compatibility
copy, not as unchanged upstream execution. The repeated full-browser recipe
passes three whole runs, each with 1,258 passed and 20 explicitly skipped
tests; the skips are not passes. All four records were imported with the
canonical fetcher after workflow completion, and the evidence-count gate
reports zero disagreements and failures. The landing's track verification
then passed the legacy `e8-wit`, `e10-component` and `e8-contracts`
obligations the canonical plan kept. The earlier failed runs remain failed.

On landed train-11:

- Renders share identical calls within a snapshot
  ([ADR-0354](DECISIONS/ADR-0354-a-render-reads-each-call-once.md)); committed
  components are checked against the build
  ([ADR-0355](DECISIONS/ADR-0355-the-committed-components-are-the-builds.md)).
- Browser tests start selected hosts
  ([ADR-0356](DECISIONS/ADR-0356-browser-host-map.md)); mutation slots isolate
  inputs ([ADR-0357](DECISIONS/ADR-0357-mutants-run-in-parallel-slots.md));
  Kiokun cache publication preserves the reader's version
  ([ADR-0358](DECISIONS/ADR-0358-kiokun-cache.md)).
- CI retains failing traces and red baselines, bounds checker latency and
  avoids repeating a verified nightly head
  ([ADR-0359](DECISIONS/ADR-0359-ci-reliability-traces-latency-incremental-builds-and-the-nightly.md)).
  Coverage-guided fuzzing measures or fails
  ([ADR-0360](DECISIONS/ADR-0360-the-coverage-guided-fuzzer-measures-or-fails.md)).
- Check and build share validation
  ([ADR-0361](DECISIONS/ADR-0361-check-is-build.md)); guide mutation kills
  require valid producer outcomes
  ([ADR-0362](DECISIONS/ADR-0362-guide-producer-validity.md)); Wasmtime 48.0.8
  addresses its recorded advisories
  ([ADR-0363](DECISIONS/ADR-0363-wasmtime-48-0-7.md), amended by PR #63).

Earlier task controls and commands remain in the [E14 plan](milestones/E14.md)
and [completed-gates ledger](STATUS-HISTORY-2026-10.md#completed-gate-items).
Changed inputs can stale a historical pass;
[ADR-0281](DECISIONS/ADR-0281-a-merge-is-held-to-ci-s-verification-run.md) governs current
evidence. No failed result is promoted by this summary.

## failing gate items

- **On master, a command request that never settles holds its press, and
  the page's order behind it** (ADR-0173's "not claimed"). The repair is
  verified on `wip/command-deadline` and in train-13 (above), not landed. Its own limits
  stay open after it lands: an unknown outcome is told as "could not be
  sent", a command given up may still run after those behind it, and the
  host's waits have no deadline (ADR-0381,
  [KNOWN_LIMITATIONS](KNOWN_LIMITATIONS.md)).
- **On master, a page's on-demand modules** (found 2026-10-21, reproduced
  in Chromium): one failed load of a page's speculation module, renderer or
  computed values is kept, so every later press that speculates, or change
  that computes, fails the same way until reload; and a module that never
  loads holds its press and, by ADR-0152, the presses after it. Repaired on
  `wip/press-modules`
  ([ADR-0382](DECISIONS/ADR-0382-a-page-loads-its-modules-within-the-deadline.md),
  stacked on `wip/command-deadline`): its eight tests pass in three
  engines and its ten controls are killed. Its verify
  [39701638548](https://github.com/studiokimeiga/perfect-web/actions/runs/39701638548) at `11d7917c` **failed**: two of
  ADR-0381's tests counted given-up sends by an event Firefox and WebKit do
  not report, and a feed test timed out once in Chromium, not reproduced
  here ([NEXT](NEXT.md)). The two tests now time each send in the page; at
  `d57f18a1`, CI [39808460517](https://github.com/studiokimeiga/perfect-web/actions/runs/39808460517) and verify
  [39808499525](https://github.com/studiokimeiga/perfect-web/actions/runs/39808499525) passed, the feed test among them.
- **On master, CI's Node audit fails** since 2026-10-22: the benchmark
  baseline's next 16.3.8 is named in GHSA-673q-mjm6-r5xr and
  GHSA-2464-fhr4-w9xw (critical) and GHSA-p3m5-59mp-jv5r (high). Train-13
  carries the bump to 16.4.1 ([39857310130](https://github.com/studiokimeiga/perfect-web/actions/runs/39857310130) failed at its merge, before
  it).
- **A follow once went unanswered in Chromium** (`feed.spec.mjs:691`,
  verify 39701638548 at `11d7917c`): its request released, the test timed
  out waiting for its answer. Not reproduced in fifty local runs, two
  concurrency profiles among them, nor in its diagnostic rerun on GitHub at
  `d57f18a1`. Cause unknown; open in [NEXT](NEXT.md).
- Hosted evidence does not prove the local-only performance, memory, load
  or Kiokun obligations. E14 agent benchmarking still requires the owner's
  model, budget and teaching choices. Neither performance universality nor
  production readiness follows from these checks.
- Device storage becomes durable when the queued handler applies the
  assignment. Navigation before it runs can discard pending input; the
  privacy-test repair establishes storage before reload and does not change
  that runtime boundary. See [known limitations](KNOWN_LIMITATIONS.md).
- **E14 gates 3 and 4 remain open:** agent runs and analysis await model and
  budget decisions. Framework-wide performance superiority and broad
  application correctness are not established.
- The landed tree's [backend refusal inventory](../examples/accepted/build-refusals.json)
  records nine exact refusals: resource mounting (A-007), body-level secret
  binding (A-010), build-time page values (A-013), style directives (A-018),
  and placeholder dependencies (A-014/A-025/A-026/A-027/A-034). Repairing
  A-008's WIT collision exposed six existing gaps; the historical compiler
  reproduces the same nine when only A-008 is omitted. The
  [causal probe](evidence/tooling/corpus-after-wit.txt) preserves both runs.
  All 42 historical accepted programs remain unchanged, and A-008 builds.
- The scheduled-order Chromium timeout, WebKitGTK navigation/cancellation
  investigation, E7 long-frame instrument and E10 carry-over work retain
  their scope in [NEXT](NEXT.md), [KNOWN_LIMITATIONS](KNOWN_LIMITATIONS.md)
  and the [historical failing gates](STATUS-HISTORY-2026-10.md#failing-gate-items).
  Temporal authorization, live-version compatibility, unknown outcomes,
  composed budgets and browser-owned editing remain proposals where
  generated-runtime enforcement is not demonstrated.
- Train-12's dated failures and repair obligations are retained verbatim in
  the [landing snapshot](STATUS-HISTORY-2026-10-21.md#failing-gate-items);
  their replacements are reconciled in the acceptance record. None of the
  original failed runs becomes a pass.

## exact commands to reproduce

Quick inspection and focused regressions on master:

```sh
just doctor
cargo fmt --all -- --check
python3 scripts/mutation_anchors.py
bash scripts/case-check.sh
cargo test --locked -p pw-core --test query_values --test let_discard --test effect_convergence
cargo test --locked -p pw-dev-server --bin pw-dev-server -- --exact tests::a_flight_another_reader_waits_for_is_not_stopped tests::a_longer_read_is_not_applied_over_a_commit_it_did_not_see
python3 scripts/ci_plan.py --changed origin/master HEAD
```

The full gate is `just ci`; the changed recipe plan and browser suites run
on GitHub under [PARALLEL](PARALLEL.md)'s branch and port rules. Run reached
mutation scripts whole, then check restoration with the anchor command.
`just evidence-gates` validates machinery using injected producers; it does
not establish real compiler, runtime or browser behavior. Fetching and
freshness follow [ADR-0281](DECISIONS/ADR-0281-a-merge-is-held-to-ci-s-verification-run.md).
`just doctor` is read-only; `just bootstrap` installs pinned dependencies
under existing authorization, not a grant from this document.

## known environmental issues

Development uses Windows/WSL2 and GitHub hosted Linux x64/ARM. Quick local
checks stay under roughly ten minutes; heavy campaigns, full browser suites
and busy-host CI run on GitHub under the owner's 2026-10-20 grant. Workers
use assigned ports and their own targets. Pass
`--repo studiokimeiga/perfect-web` to `gh` for the connected repository.

The PC's WSL `gh` credential failed during this integration and again on
2026-10-21; authenticated Windows `gh.exe` works. Shared load affects timing;
build caches can exhaust disk space. On 2026-10-21 the PC still ran
development servers and `python3 -m http.server` processes that earlier
sessions left a day before, and on 2026-10-22 four such servers and a
dozen `http.server` processes, two days old; a run checks that its ports
are free rather than assuming its range is. On 2026-10-22,
`extractions/setup-crate` found no `just` 1.58.0 release in two jobs of
verify 39808499525 that the run's other jobs found; the two ran again. Follow [PARALLEL](PARALLEL.md)'s bounded diagnostic
rerun and owned cleanup rules; never loosen a bound to obtain a pass. No new
platform-wide outage is asserted here.

October 2 Firefox stalls and September macOS disk/cache incidents are
[dated observations](STATUS-HISTORY-2026-10.md#known-environmental-issues),
not current WSL or hosted-runner claims. Partial output, a missing producer
exit or an existing evidence file is never a successful result.

## last benchmark summary

**The head-to-head, 2026-11-02 ([ADR-0392](DECISIONS/ADR-0392-head-to-head.md)):**
TodoMVC against TodoMVC's own React and Svelte apps, the store against
Next.js and SvelteKit, `PORT=13441 just e14-head-to-head` at `dbd37a8c` on
the PC (local only; [evidence](evidence/E14/head-to-head.txt)): every rule
held, 41 of 41 mutants killed, 4 of 4 integrity controls caught, measured
under a load of 10 from other sessions. Pleris loses 61 rows first: bytes
(TodoMVC's first load 237,218 against 70,085 and 20,821; its first press
fetches the 386 KB renderer, 3,889 ms under Slow 4G against 44 and 40),
every interaction's time, Slow 4G, a press with 19 tabs open (10,084 ms
against 54 and 46), idle visitors and the store's source. It is best in
behaviour (60/60, 29/29), the twelve changes (140 lines, one language, 9
of 12 unsafe versions refused, the frameworks' 0), the museum (0 of 5) and
the store server's cost (0.32 ms a request; 7.28 and 1.68). NEXT's
head-to-head section orders the fixes.

**The head-to-head's code gates, 2026-11-02:** `35f1943d` failed Fallow
(202 findings in changed files: 141 dead code, 50 complexity, 6
duplication, 5 styling), CodeQL (`js/file-system-race`, `lib.mjs`'s log read
by name after it was opened by name) and Ruff (E741). Configuration now
states facts only (the instrument's scripts, specification and tests are
entries; TodoMVC's two vendored apps are excluded as `pw-to-marko`'s routes
are). Fallow has no coverage here, so a function's CRAP is CC(CC+1) and a
cyclomatic complexity of 5 reaches its threshold: the instrument's 48 such
functions are split into helpers, after their behaviour was pinned: 517
node tests (the 29 it had and 488 characterization tests) pass on the
instrument as it was, with only exports and defaulted parameters added, and
523 pass on the result (the recorded run renders to the evidence's report
line for line; `scripts/head_to_head_mutations.py`: 41 of 41 mutants, 4 of 4
integrity controls). Two live runs, of the instrument as it was and as it
is, agree in shape, order, requests and verdicts in 48 cells, but for two
requests that race the end of an interaction, which the instrument as it was
differs from itself in as well. One new test raced the host's log on a slow
machine (2 failures in 12 runs on two loaded cores) and was fixed (30 such
runs pass). The server's log is read through its descriptor. No ignore,
threshold, waiver or workflow change; `head-to-head.txt` is not re-recorded.
Reproduce:
`npx -y fallow@3.23.0 audit --root . --quiet --format json --changed-since 45e0c1a6e9f6331bcce7fb3fb35528b169397934 --gate new-only`,
`node --test benchmarks/headtohead/test/*.mjs`,
`python3 scripts/head_to_head_mutations.py` (the raw outputs are in
[`evidence/E14/head-to-head-gates-2026-11-02/`](evidence/E14/head-to-head-gates-2026-11-02/)).
These are local diagnostics: the hosted gates at the final head decide.

The E10 close benchmark retained here is 2026-10-02 at
`bff437c6ae641529461ca56410b1f0337e06557a`, Apple M2 Pro arm64:
[raw evidence](evidence/E10/close-bench.txt), `just e10-close-bench 8`.
Store components were 3,037-4,221 bytes. The host's `add_to_cart` median
was 18.767 microseconds versus 20.620 for the Rust guest and 0.302 natively.
Three of eight Chromium runs reported an interaction long frame. These
are old measured inputs, not train-12 performance or framework comparisons.

[Benchmark requirements](BENCHMARKS.md) retain revision, machine, warm/cold
state, samples, distributions and raw commands. Narrow checker timings do
not replace an application benchmark. ADR-0027's correction still applies
to older frame attribution.

## next three concrete tasks

Current continuation order (2026-11-02), superseding the dated queue below:

1. Re-plan the cache-fence/data-path integration before publication, number
   its ADR and finish the required published-head recipe/browser/CI gates.
   The local repair, full data-path run, CI and independent review are recorded.
2. Reconcile PR #72's actual recipe artifacts and the dirty row-ownership
   branch before integration; retain the existing row work and its ownership.
3. Validate durable declared tables and then protected feed/store migration
   with row authority and two-user witnesses. No paid model study is needed.
   (2026-11-12: durable declared tables are L1, ADR-0397, verified locally
   and awaiting their full verify; row authority is L2, next, per
   [NEXT](NEXT.md).)

The following three items retain their historical scope:

1. Land train-13 as the owner approved: exact-commit CI and the automatic
   track verification at its head, then `master` fast-forwarded to it.
2. E14-E: the owner's model, budget and teaching choices, from the decision
   brief; run nothing paid on an assumed choice.
3. Device-local durability (ADR-0366's boundary), and the remaining
   [NEXT](NEXT.md) follow-ups, the unexplained feed timeout among them.


### Session command authority continuation (2026-10-27, acceptance pending)

ADR-0389 now specifies immutable browser command actors, transaction fences,
reader-bound receipt metadata/reservations, request admission and final private
response checks. Same-cookie reopening also partitions applied interaction and
speculated-version history. Independent review found a real lost-ACK warm Store
refresh defect; a queued original-document frame regression first failed, then
passed after explicit authoritative materializer regeneration.

Reproduce the new bounded native/real-PG acceptance with
`just e14-session-command-authority` (both PW_FEED_DATABASE_URL and
PW_STORE_DATABASE_URL required). It records the exact source commit, frozen
binary inventories, raw native logs, strict controls and independent owned-schema
cleanup under docs/evidence/E14/session-commands.*/. A test declared passed while
skipped, an assertion outside the test boundary, a source drift or an uncertain
cleanup cannot pass. Browser/affected legacy recipes, independent final review,
preflight, full native tests and hosted exact-head CI remain separate merge
gates. The initial actual failures are preserved under
`docs/evidence/E14/session-commands-2026-10-27/`. No pending gate is waived here.

**PR62 supply-chain continuation (2026-10-27):** candidate `4f28b257` failed
both hosted `just audit` jobs on GHSA-gcqx-w48m-w2h4. ADR-0390 records the
temporary private MIT merge-helper fork and both lockfile repairs. The
unchanged published helper fails 9 of 17 regressions; the repaired helper
passes 17. Scratch frozen/offline install, Svelte check/build and the unchanged
workspace node-audit policy pass on the working tree. These diagnostics are
in `evidence/E14/session-followup-deepmerge-2026-10-27/`; none supplies a new
commit's execution credit. Independent review and all exact repaired-head
local/hosted gates remain pending before merge.

Both actual installed consumer-resolution checks also pass (19 total tests) in fresh workspace and isolated frozen installs. Initial test-resolution and environment refusals are retained separately in the characterization manifest.

**PR62 Fallow continuation:**9f21a8e8 passed both hosted Rust+Node supply-chain
jobs, but Fallow refused five new findings: three unreachable files and two
inherited helper complexity findings. The exact5 reproduce with Fallow3.23.0.
Registering the two actual Node test entries and extracting cohesive option/
property helpers gives a working-tree audit PASS with zero introduced findings;
all19 security/API/installed-consumer tests pass. No ignore, threshold, waiver
or workflow change is used. ADR0390 and the raw characterization under
`evidence/E14/session-followup-fallow-2026-10-27/` record the cause and repair.
Fresh exact new-head gates and independent review remain pending before merge;
9f's local native stage1 completed successfully, while its whole-controller
stage2 was not started because hosted Fallow already blocked the candidate.
