# Asset cleanup replay

For [#145](https://github.com/studiokimeiga/perfect-web/issues/145), the first
question is whether cleanup can remove the replacement for a retired image.
[ADR-0440](../../docs/DECISIONS/ADR-0440-protected-feed-store.md) requires
cleanup to carry the identity of the generation it retired.

The [fixture](asset-replay.json) records six observations for one hash and
one declaration, `PostImage`. Each `refs` entry is `row ID:generation`.
`stored` lists the generations whose bytes remain, oldest first. A second row
shares the original. Removing that copy leaves the first reference live.
Removing the last reference retires the image before its bytes disappear.
Recreating the same content yields a new generation. Completing the old job
must leave the replacement readable.

## Reproduce from the repository root

Run the reference example first. It checks the legal schedule and requires
a deliberately wrong lookup by current hash to diverge at `collect.stored`.
This checks the fixture independently of Rust. It covers one schedule.

```sh
node research/verification/asset-replay.mjs
cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::asset_contract::delayed_cleanup_preserves_the_new_generation_in_memory --exact
```

For both database paths, run as an unprivileged OS user with
`PW_TABLES_DATABASE_URL` set to a disposable PostgreSQL database. Use a
database role that can create schemas and terminate its own test connection.
The repository's PostgreSQL tests return early without database configuration.

```sh
(
  set -eu
  : "${PW_TABLES_DATABASE_URL:?export a scratch database URL first}"
  export PW_TABLES_DATABASE_URL
  cargo test --locked -p pw-table-postgres --test asset_rows -- \
    backend_death_after_committed_no_ref_check_cannot_make_old_collection_remove_new_same_hash_bytes --exact
  cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::asset_contract::
)
```

The [adapter test](../../runtime/pw-table-postgres/tests/asset_rows.rs)
copies a live reference and pauses physical collection after the final
reference check. It terminates that PostgreSQL connection, republishes on
a second host, then releases the collector. It recounts committed image
fields against the registry and checks the targets of cleanup and retry.

The [server tests](../../spikes/own-renderer/server/src/tests/asset_contract.rs)
run compiled commands on both layers. A second publication shares the live
generation. A failed collection defers the unlink until housekeeping. Reads
check origin status and bytes throughout. This exercises the same logical
states with a different fault. Only the adapter test injects connection loss.

Rerun both paths when the JSON alone changes. Neither replay establishes
correctness for arbitrary interleavings or for future cascading deletes.
