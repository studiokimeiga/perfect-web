# ADR-0441: Delete a declared subtree across owners

Status: Proposed, 2026-12-22. E14, L7 G3. Part of
[#145](https://github.com/studiokimeiga/perfect-web/issues/145).
This decision precedes implementation. It changes no current permission,
schema or limit. It extends [ADR-0440](ADR-0440-protected-feed-store.md)
and [ADR-0395](ADR-0395-owned-tables.md).

## The behavior to preserve

In the [feed fixture](../../spikes/own-renderer/server/migrations/feed/0002_seed.sql),
Ada wrote p1, Grace replied with p2 and Ada replied to p2 with p3. Grace
can delete p2. That removes p2 and p3, including the like on p3. Ada's p1
and its two likes remain. Deleting by thread ID would remove too much.
Filtering descendants by Grace's identity would leave p3 behind.

This is the existing [command](../../examples/feed/app.pw#L506-L516)
and the behavior of [memory](../../spikes/own-renderer/server/src/feed.rs#L473-L486)
and [PostgreSQL](../../spikes/own-renderer/server/src/feed_pg.rs#L1806-L1845).
The declared adapters also have to account for every image reference.

## Authority

1. Expose a separate, single-root delete operation to a signed-in command.
   Require the root table's write capability, an explicit cascade grant
   bound to the approved plan and a current owner handle. Check the
   authenticated actor and the command's predicate against the staged
   database before traversal. Resolve the full key, including the owner,
   from that handle and the selected ID. Missing and foreign posts have
   the same denial. A denial emits nothing and observes no descendants.
   An ordinary delete or prefix delete never acquires cascade authority.
   Refuse direct bypasses on participating parents, including replace
   operations that would silently detach their dependents.
2. A child declaration explicitly ties that row's lifetime to one parent.
   Require an accepted relationship at both ends in the deployed plan.
   Existing single-field `refers` keeps its refusal behavior and PW6924.
   Use typed, immutable **full parent keys** in one source, with an index
   for reverse lookup. An optional composite key is entirely present or
   entirely absent. Only a publicly readable parent can gain a dependent
   owned by a different user. A private parent can have same-owner
   dependents only. This relation grants neither reads nor arbitrary
   writes on the child. Never manufacture a child owner's handle.
3. Each row has at most one lifecycle parent. Disjoint variants must
   select at most one edge. Reject ambiguous paths, two active parents,
   missing keys, cross-source links and cycles. Permit a self-relation
   between posts because the **rows** form a forest. Validate new links
   against the final staged graph, including forward references in initial
   data. Reject reparenting and delete followed by reinsertion under
   the same identity, even when the parent is unchanged.
4. Restrict this first operation to one root per invocation. No dynamic
   predicates on private children, arbitrary callbacks, queries, scheduled
   commands or identity-transition callers. In particular, the previous
   guest's existing [owner delete](../../runtime/pw-host/src/engine/table_owners.rs#L40-L62)
   cannot start a cascade. The server alone walks the approved edges. A
   child outside them survives. If an ordinary foreign key would break,
   refuse the entire command. Never allow a private cross-owner reference
   outside this policy to veto a public delete.

### A post ID must still name the original post

The feed passes a single `PostId` in routes, replies, likes and events.
The pair (author, ID) alone permits two authors to use that ID. G1
allocates a number but does not check the keys supplied to inserts.

Require a unique binding from public ID to full key across all authors.
For lifetime identities, use a fresh reservation bound to creation or
retain a spent-key record after deletion. Enforce this in both adapters
on every creation path, including put, seed and import. Reject forged
IDs and collisions with legacy IDs before admitting data. Include the
binding or spent-key change in the same commit as the row transition.
An old delete must never select a replacement. Resolve this before
porting any route that accepts a bare ID.

## Feed relationships and bounds

| Dependent | Lifetime parent | Effect of deleting the parent |
| --- | --- | --- |
| Reply | Its immediate parent post | Recursively remove replies, including replies by other authors. |
| Like | The particular post liked | Remove every matching press. A like insert still writes only its direct targets. |
| Reply notification | The reply itself | Remove the notice sent to the author of the post it answered. |
| Like notification | The liked post | Remove the notice for each press on this post. |
| Per-notification read mark, if split out | Its recipient's notification | Remove only that mark. Keep unrelated reader watermarks. |
| Follow notification, follow, message or another copy of the image | None of these edges | Preserve it, even for the same recipient or image hash. |

Keep [notification recipients](../../spikes/own-renderer/server/src/notifications.rs#L234-L269)
and self-notification suppression unchanged. The recipient can see the
actor. The public like count must reveal no identities. Verify the act,
recipient and post together on every path, including seeds and imports.
Allow at most one notice per distinct act. The act key supplies no
second deletion path. Creation authority for notifications needs a
separate decision before the port.

A press stays until its post is removed. Reject an independent delete,
prefix delete or replacement of a press. Otherwise removing presses
would free capacity while their notices accumulated. Revisit this rule
if the feed gains an unlike operation.

Bound work by a declared finite number **P** of publicly observable posts
and like presses in a top-level tree. Check capacity on admission of a
new public item, including concurrent inserts. A like's contribution is
its public count, independent of the liker's identity. Allow at most one
notice per act and one mark per notice, enforced by unique source keys.
Reserve their maximum cost even when neither exists. With the root counted,
the public depth and public fan-out are each bounded by P − 1. A notice
and its read mark can add two more levels. Count both public children
and notices when walking a post, up to 2(P − 1) direct children.
There are at most P − 1 acts, so traversal of the whole tree needs at
most P + 2(P − 1) rows.

Count every matching press. Traverse iteratively with checked arithmetic.
Reject shapes that can disclose private occupancy through success, failure
or counts. For a small fixture use P = 4. The example with p1 through p3
needs at least six units. Measure real workloads before choosing a value
for the port. A busy tree at capacity can no longer accept replies or
likes. If that is unacceptable, revisit this bound before enabling G3.
Never truncate a deletion or apply this limit to the legacy feed.

For every other graph require checked depth, per-edge fan-out and total
row limits, enforced on admission for every writer. For example, the
indirect asset fixture below allows one child and one grandchild, depth
two and three rows total. A deployment with no enforceable bound, or
one that can refuse a public delete based on private occupancy, fails
plan validation.

## One plan, two checks

The compiler owns the typed relationships. Include their key fields,
variants, authority, limits and deletion rules in the versioned schema and
the command contract. Changing any requires migration review, validation
of existing rows and renewed approval of the affected plan. Do not let
an older reader silently ignore new relationships.

At build time start with actual operations reachable through the command
and helpers. For each cascade root, follow parent-to-child edges to a
fixed point over **table types**. Record the permitted edges and possible
writes, including tables with no current matches. Use that same plan for
effect checking, grants, invalidation dependencies and both adapters.
The host independently checks the projection against the loaded imports,
manifest, deployed schema and approved grants. Reject missing, extra or
stale authority before acquiring a turn. A fallback upload lock cannot
repair a bad plan.

Extend [Manifest::work](../../runtime/pw-host/src/tables.rs#L1017-L1032)
and the [server selection](../../spikes/own-renderer/server/src/main.rs#L2493-L2497)
to include all possible indirect writes. Use `Work::Uploads` if any
reachable write touches an asset table or direct upload work requires it.
An insert into a non-asset child does not follow its parent links. All
other commands keep `Work::Tables`. Refuse work outside the plan, even
if the host holds the upload lock. Never upgrade a lock mid-command.

## One transaction

1. Memory takes its writer turn. PostgreSQL takes one pool place, the
   session fence, the upload namespace when required, then the writer
   turn, then begins the transaction. Keep [G10's order](ADR-0440-protected-feed-store.md#L2252-L2262).
   Require serializable execution for every writer of participating
   relationships, including inserts. Reject a weaker isolation setting.
2. Traverse by indexed full parent keys within the command's staged view.
   Validate each concrete edge and owner binding. Identify each row by
   source, table and full primary key. Check for cycles and duplicate
   parents before any deletion. Lock candidate keys in deterministic
   table and key order on PostgreSQL, then recheck membership. Refuse the
   whole command for a forbidden edge, unexpected duplicate or limit
   violation. Protect against concurrent new children with serializable
   execution and
   [deferred NO ACTION constraints](https://www.postgresql.org/docs/18/ddl-constraints.html#DDL-CONSTRAINTS-FK).
   Locking existing rows alone misses a new reply.
3. Stage child-first deletes through the adapter. Do not install database
   cascades. Require each expected row to be deleted exactly once.
   Validate surviving references at preparation. For each touched key
   compare the original row to its final state. Count every asset field
   separately by declaration and immutable generation. Two fields can
   remove two uses. A surviving copy keeps that generation live. At zero,
   retire it and record one cleanup target for that generation.
4. Commit rows, asset changes, cleanup intent, the interaction receipt
   and outbox together on PostgreSQL. Recheck the session fence before
   commit. Return only the selected ID and emit one `Deleted(post)`.
   Cover indirect readers through the existing broad invalidation or
   equivalent planned invalidations. Never expose a child key, private
   recipient, count or affected-table list. A new query that can miss
   the invalidation must fail plan review.
5. Memory publishes rows and the asset patch under the writer turn.
   Preserve the [materializer failure rule](../../spikes/own-renderer/server/src/tables.rs#L754-L773).
   If publication preceded a failed materializer commit, close the
   database and report an unknown outcome. Visible rows cannot be undone.
6. Collect only after known commit. PostgreSQL keeps the same connection
   and namespace lock to recheck the pending job, generation tombstone
   and zero references. A failed collection leaves the durable job
   pending. Memory uses its registry's existing collection path. Neither
   may retarget cleanup when identical bytes return.

## Refusal and recovery

A definite pre-commit failure discards the whole attempt. A retry after
a definite abort starts again with fresh authorization and a fresh plan
check. Never retry a suffix. Compiled browser commands retain their
existing interaction policy.

On lost acknowledgment release the old staging and locks. Recheck
delivery authority before returning any recorded answer. Match the
durable receipt to the deployment, principal, interaction and exact
request. Authenticate the current actor for receipt access. Do not
rerun the original ownership predicate on an already deleted row.
A replayable logical answer and evidence for one physical
attempt serve different purposes. Require a server-issued attempt ID in
the durable receipt for cascade commands, including pure deletes.
[Today's upload marker](../../spikes/own-renderer/server/src/uploads/generic.rs#L340-L367)
only covers held claims. Verify the exact attempt under fresh exclusion
before settling its resources. Missing, expired or mismatched evidence
leaves that attempt unknown. Never infer rollback, repeat a delete or
collect bytes from the absence of a receipt. Recovery of committed
cleanup uses the durable generation record.

## Acceptance cases for both adapters

| Fixture or interference | Required result |
| --- | --- |
| Grace deletes p2 with an unrelated sibling by Ada and a copy of p3's image on p1 | p2 and p3 disappear. The sibling, p1, its likes and its image survive. |
| Alice receives a like and reply on the target, another like elsewhere and a follow | [Four unread become two](../../spikes/own-renderer/server/src/tests/notifications.rs#L125-L146). The other like and follow survive. |
| A non-asset root reaches an asset through a non-asset child | Acquire upload work before the turn even with no matching rows. An unrelated table-only delete takes no namespace lock. |
| Two active paths to one child, a cycle, forged key, old guest handle or omitted plan edge | Refuse the declaration, admission or transaction before a delete can publish. A valid self-table reply chain succeeds. |
| A second author supplies p2, or Grace recreates it after deletion | Refuse both writes, including through seed or put. A stale request cannot delete another post. |
| P = 4 with a root and three self-likes versus three likes from others with three notices and three marks | Both accept deletion at capacity and reject a fifth public item before deletion. The second fixture visits ten rows. |
| A standalone delete or replacement targets a press | Refuse it. The press cannot leave a notice behind or free a slot. |
| Two fields hold the last two uses of one generation | Two decrements, one retirement, one cleanup. Delayed collection leaves a new generation of the same hash intact. |
| A concurrent host adds a reply, or a failure follows the first staged delete | Only serial outcomes or a whole refusal. No orphan, partial retirement, spurious event or new cleanup on rollback. |
| Commit lands and acknowledgment is lost with the same authorized actor and exact receipt | Recover the original success after the post is gone. No second delete or event. |
| Commit lands and the reply is lost, then the actor is revoked | No private response after revocation. Only a matching authorized receipt can confirm the attempt. No second event. |

Build the first fixtures through the compiler, run them on both adapters
and compare committed rows and reference counts with an independent
recount. Force lock waits and delivery loss explicitly. A model can
supply schedules. It cannot establish that a compiled command followed
them. The feed port still needs browser, multi-host and workload evidence.

## First compiled plans (2026-12-23)

Start with a bounded chain of public, owned tables in one explicitly
serializable source. The parent lists its direct children with
`dependents Replies`. A child states `lifetime parent, post in Roots`.
Those fields must match the entire primary key in order and resolved
type, and have an exact reverse index or be the child's key. Check both
ends in the source so modules need no circular imports. Each participant
has one positive table bound. The sum of those bounds limits the rows
reachable from a root. The graph must be acyclic in this first subset.
Optional self-links, private children and bounds per public tree still
need their own checks before the feed can use them.

Only the top table gets `delete_subtree`. It takes the same owner handle
and key as a single delete. The command requires both `database.write`
and `database.cascade` on the root. Its plan lists every possible write
without granting ordinary writes to descendants. Suppress put, delete
and prefix delete throughout the chain. Reserve schema format 2 and a
distinct tables artifact for these programs. Refuse migration of a
participating table until an adapter can validate the existing data.

For now the host can check the plan and predict the lock before opening
a transaction. This returns no execution permission. Keep the ordinary
loader and ordinary adapter constructors closed to these declarations.
Keep format 1 unchanged for programs without lifetimes.

## Trusted adapter inserts (2026-12-23)

Start the writer checks behind an explicit adapter constructor. Keep the
server loader closed to format 2 and leave `delete_subtree` unbound. The
first writable subset uses public tables with a two-part key, the owner
and an integer ID. It accepts inserts only. The parent link cannot change
through put, prefix delete or ordinary delete, even in a forged manifest.

An independent row consumes one fresh G1 reservation from the same
command. The reservation belongs to that transaction until first use and
expires on every exit, including rollback. The counter survives rollback.
G2's one trusted seed uses distinct negative IDs, disjoint from G1. Zero
is invalid. No legacy import or high-water mark is inferred from rows.
A dependent whose whole primary key is the parent link shares its
parent's identity. It cannot be created without that exact parent or
removed separately. This permits a one-to-one extension without another
ID. Reject a link that shares only the ID at adapter open. That would
require the same number to be both fresh and already spent by the
parent. Sharing only the owner with a separate parent ID is valid.
Retain these constraints when implementing deletion.

Validate the whole parent key at preparation. Both adapters accept
child-first insertion within a transaction. PostgreSQL requires
serializable writers and uses [deferred composite foreign keys](https://www.postgresql.org/docs/18/sql-createtable.html)
with no database cascades. Keep the existing table bounds. Refuse
changes to a recorded lifetime table until migration can validate them.

## Trusted single-root command (2026-12-23)

Keep the server loader closed. Give the two trusted adapters an explicit
entry point for one invocation with one integer argument. Before taking
a turn, match the approved artifact, loaded imports, grant, key shape,
bound uploads and actual adapter schema. Take the required work class
once. The deployment loads the command,
predicates and grants together from the approved build. Comparing the
plan checks bindings but cannot authenticate the executable bytes. The
trusted caller supplies its current user and signed-in state.
Do not admit a guest, a transition or an invocation needing a receipt key.

Run the compiled predicate on the command's own transaction. Give the
body only its principal and a private, owner-checked request for the
selected key. The request records no writes. Require exactly one call
for the authorized ID and a successful return of that same ID before
any discovery.
This excludes additional effects and leaves the ordinary table gate
closed to the subtree operation. Check root existence even if the
predicate is permissive. A missing or foreign key reveals no children.

Traverse only declared lifetime links through the staged indexes.
The sum of table bounds caps the rows. A path cannot be longer than
the acyclic table graph. On PostgreSQL, lock the keys in stable order
with [FOR UPDATE](https://www.postgresql.org/docs/18/explicit-locking.html)
and recheck membership before the first delete. Check each
[DELETE RETURNING](https://www.postgresql.org/docs/18/sql-delete.html)
for the expected key. Record each removal
in the existing transaction log for reference checks, asset use,
rollback and publication. Return only a prepared transaction and the
selected ID to the trusted caller. The caller can publish or discard
the transaction and cannot add writes. An error drops it. Server
session fencing and recovery of command receipts remain separate work.

## PostgreSQL session and acknowledgement (2026-12-23)

Require a live account fence for every PostgreSQL subtree operation.
A guest cannot act for a user, even with a populated session record.
Use the same session lock, namespace, writer turn and final session check
as ordinary commands. Match the selected owner to the account before
acquiring the turn. The trusted host supplies the session hash, lifetime
policy, interaction, retention window and immutable deployment identity.

Keep a distinct interaction key for this operation, scoped to the session,
component and logical interaction. Bind the canonical request to the
deployment, approved artifact, upload declarations, immutable account
including its epoch, and selected ID. Use domain-separated digests so the
record contains neither cookies nor profile data. Admit the build and
session again before delivering an unexpired answer. Never ask whether
the deleted row still exists on this path.

Generate a fresh [random UUID](https://www.postgresql.org/docs/18/functions-uuid.html)
on the command connection for each new physical attempt, including
deletes with no assets. Keep the selected ID and attempt together in
the durable answer. The trusted caller can publish only with that exact
receipt. Flush deferred constraints before checking that every removed
key is still absent and the exact receipt survived. A receipt hook that
restores a spent ID must roll back the whole transaction, including its
asset changes.

For an unknown commit, inspect the original raw record under
fresh exclusion and check its timestamp and attempt as well as the
logical request. This inspection cannot issue a new delete. Absence
or a mismatch cannot confirm the old attempt. Leave cleanup to the
durable generation machinery. Keep the ordinary server loader closed.

## Trusted server invocation and the deletion event (2026-12-23)

Keep the ordinary loader and the browser route closed. Exercise a
server invocation on the existing PostgreSQL session adapter before
enabling either. Use the session's captured account, the authority
adapter that owns it, the server clock and the existing interaction
retention policy. Inspect the same actor again at delivery. A changed
reader gets no answer, including after a successful commit.

An operator approves one command and its event in an independent
snapshot. Bind that approval to the build name, plans, contracts,
uploads, command and predicate bytes. Compare before compiling, then
use those same immutable bytes. A matching filename, build name or
import list cannot substitute for approval. Admit each component
against the origin's own grants on every invocation.

Allow one additional import for a compiled event (ADR-0208). Require
the approved event, outbox authority and exactly one call carrying
the selected integer ID. The callback stages no public effect. Reject
any other payload or a second call. The PostgreSQL transaction must
retain exactly that event beside the receipt after deferred hooks.
The memory path stays closed to commands requiring durable events.

On loss of a commit response, inspect the exact attempt once with a
fresh clock reading and the same account fence. Only a confirmed
attempt answers success. A failed inspection or missing record leaves
the outcome unknown. Neither inspection nor logical replay emits
another event. Consuming the log and proving invalidation coverage for
every indirect reader are separate gates before enabling traffic.

**Outbox cardinality.** A hook can insert into a gap below the newest
outbox IDs. Check all events tagged with this transaction's
`committed_in`, stopping at a second row. Verify the persisted ID,
kind, name, argument and publishing host. Index the existing transaction
column in platform migration 0008 so checking a single deletion does
not require scanning the retained log. As for the host cursor, this
assumes the database maintains the transaction marker.

The trusted test host has no eager event delivery. Give its log
consumer a separate identity from its writer. It must see its own
commits even after an acknowledgement is lost. Verify the same event
on a second host and advance each cursor only after reading it.
The ordinary server retains its existing eager local delivery.

## Invalidation for a deleted tree (2026-12-24)

A post ID cannot identify every cached reply or image. For this first
operation require a wildcard listener on the command's single event
for each query, resource or subscription that can read a table in the
plan, even through a helper or predicate, and even with positive
freshness. A materialization can also receive that broad event through
its declared reads (ADR-0102). Check the whole write set at build time,
including empty tables. A command without an event can only be used
when there are no such readers.

Include the resource graph in the independently approved release.
Recheck coverage before opening the trusted host. Derive the affected
resources locally, without putting their names or keys in the event.
On each host invalidate every partition and in-flight read of those
resources before acknowledging the committed event. If the cursor
missed trimmed history, invalidate all covered resources. The trusted
test host has a query cache only. Rendering, materialization refresh
and live document delivery remain behind the ordinary loader gate.

Peers in this test use the same approved command and release. Validate
the root and all reachable writes on each peer before it subscribes,
even when it never executes a command. Only a wildcard listener can
start propagation. A fragment can read a resource or another fragment.
A read of the event itself cannot replace a subscription. Mixed releases
need a delivery policy before they can serve the same database.

## Memory publication (2026-12-24)

Use the approved command, predicate and single event on a trusted
memory host. This is a local event in the host's materializer. It
cannot satisfy a durable receipt or serve a browser retry. Keep the
ordinary loader closed. The existing prepare-only entry point still
refuses a required event.

Keep the preparation private. Insert the event with only the selected
ID into the materializer's transaction. This operation has no other
SQLite writes. Refuse a suppressed insert or extra writes before
publication. Recheck the account under its session gate, then publish
rows and the asset patch as the last step before COMMIT. Keep the
working lock through COMMIT so neither the next writer nor generation
cleanup can act on an unconfirmed publication.

Before publication, an error drops the whole preparation and rolls
back the event. After publication, a failed COMMIT closes the adapter
before releasing the lock. Return an unknown outcome and do not retry,
deliver or collect. A row reader may have observed the published state.
After a confirmed commit, invalidate affected readers before attempting
delivery. A later session change withholds the answer.

## Refreshing stored fragments (2026-12-24)

Run the approved query and materialization bodies on the server's
existing table layers. Drop affected query entries before regenerating
the fragments in dependency order. Do this also when the actor that
issued the command can no longer receive the answer. A failed refresh
must not keep a deleted value as a fallback, even through a second
fragment. Discard the affected entries and let the next read rebuild
them. Do the same when a gap in the log leaves no event to replay.
The test hosts have no pages. Live document delivery is still open.

**In-flight fragments.** Dropping a cached body cannot stop a producer
that read a reply before deletion from restoring it. Give each active
producer its own token. Evict the affected entries and revoke their
tokens together, including first reads that have no entry yet. Under
the same lock, accept a completed body only if its token remains active.
A revoked producer cannot remove a later producer's token. Keep no token
after completion. For a known event rebuild from the committed rows,
comparing against the removed bodies to report only changed values.

## Live documents in the trusted hosts (2026-12-24)

Include the templates and named page plans in the approved snapshot.
Render from those same bytes. Keep the ordinary loader closed.

After invalidation and refresh, use the existing document renderer
and subscription transport on the writer and each peer. Include the
issuing session. Visit each affected document once per batch, even
if it reads both a query and a fragment. Skip other pages and
unchanged fragment keys. A failed rebuild must reach the reader too,
so the document can recover instead of showing the deleted value.
On a gap in the log, require a reload of affected documents. Neither
a gap nor a lost memory commit permits replay from a cached page.

Keep each document bound to its original reader. Check current
authority when rendering and again on the fixed outgoing batch
(ADR-0389). A revoked reader can receive only recovery. Hold no
subscriber lock across a database read.

**Rendering across a commit.** A subscriber exists before its first
render is installed. If deletion reaches it in that interval, advance
its push count even if a new render fails. The install must retry.
A settled stream region has no live patch (ADR-0148), so an affected
region needs a reload. Replace any queued frames when requiring one.

A render can start its first fragment producer after eviction while
still holding an older database snapshot. Check the fragment's own
invalidation time against the render's snapshot after registering
the producer. Refuse publication from an older snapshot. An eviction
after the check revokes the active producer's token as before.

Capture the epoch before starting a live page's stream queries.
On each install attempt, after subscribing, refuse to reuse results
that predate a stream invalidation. A page with only a stream has
no live subscription. Refuse affected pages of this kind in the
trusted host. When rendering fails, a reload replaces the queue
for a direct query as well as a stored fragment.

Keep the last deletion epoch per approved reader on the trusted host.
Use the existing query clock for ordering, but advance this record
only for a committed deletion or a gap. An ordinary cache eviction
can come from the query's own declared failure. It must not turn
the region's failed arm into a failure of the entire page.

## Shared images on the trusted hosts (2026-12-24)

Use the upload declarations in the approved snapshot. Give each
memory deployment its own storage namespace, just as for an ordinary
upload table. Bind public image reads to the adapter's live registry.
The trusted test server needs no upload form, lease or new command
grant to serve those images.

Two replies on different posts can name the same generation. Deleting
one post leaves the image available. When the last reference commits
its removal, even a conditional request must see the image as absent.
Let bounded housekeeping retry collection of the captured generation.
A later post can use identical bytes under a new generation before
that retry. Keep the new bytes. If memory closes after an uncertain
commit, refuse image reads and leave the bytes alone.

## One approved release per trusted PostgreSQL schema (2026-12-24)

An approval checks one host's files. Two separately approved releases
can still use the same tables and disagree about the deletion event
or the readers to invalidate. A peer could then retain a deleted reply.

For the trusted test hosts, require the same approved snapshot on every
open, including readers and restarts. Store its fingerprint in the
schema record during the existing serialized migration. Check it
before enrolling uploads. A fresh schema can choose its first release.
A recorded schema with no fingerprint stays unbound. Refuse transitions
in either direction, including through an adapter opened without a
deployment. Recheck the recorded identity after deferred migration
work and refuse a different deployment at command and receipt lookup.

This rules out rolling updates on these test schemas. Test a new
release on a new schema. There is no automatic adoption of existing
rows or transfer of a release while an older reader might still be
connected. A production cutover still needs a separate decision.

## Optional parent on a public post (2026-12-24)

Use the same bilateral declaration for replies on one public table.
The table lists itself in `dependents` and names itself as the
`lifetime` parent. Require both parent fields to be optional, with
the same underlying types and order as the full key. A post without
a parent has two absent fields. Reject a partial pair. Keep mandatory
links between distinct tables unchanged.

Index this self-link inside the adapters. Memory already indexes every
reference. PostgreSQL must create a reverse index and a deferred
[full match foreign key](https://www.postgresql.org/docs/18/sql-createtable.html).
This index grants no new query. The self-link adds no second copy of
the table to the write set or the row budget. A chain can be deeper
than the number of tables. Its depth stays below the total row bound.

Keep the graph acyclic at insertion. A positive post may refer to a
negative seed or a smaller positive reservation. Among seeds, assign
the parent a negative number closer to zero. Never negate an ID.
This order applies to reservations, independent of insertion or
commit order. Check the complete parent key on preparation, so a
child can still be staged first. A self-linked table admits an
owner-authorized deletion at any post. Visit its descendants only.
The feed still needs a limit per tree and rules for private children.

A PostgreSQL hook can change a parent after the adapter admits the
write. Enforce the same reservation order on the stored self-link
and compare each touched row's final lifetime fields to the staged
values after deferred work. A valid but different parent must also
abort the publication. Apply this to the first seed as well as to
ordinary inserts, with or without images.
