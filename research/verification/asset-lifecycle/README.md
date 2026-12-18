# Can both checkers catch a stale asset deletion?

Run **the same TLA+ module** with [official TLC](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0)
and [TLA-ts](https://github.com/aidenybai/tla-ts/tree/b4b4eda4d855bceedcb71a73c81e2450c77d8e2c).
TLC is the reference for [#145](https://github.com/studiokimeiga/perfect-web/issues/145).
The question is whether a second checker could shorten local feedback.
Neither checker runs Pleris code.

## Reproduce

From this directory, use Bash, curl, OpenSSL, tar, Python 3.10+, Java 17+ and
Node 22 or newer. The wrapper downloads the v1.8.0 JAR, npm package
`tla@0.0.22` and its dependencies into a temporary directory and checks
their digests before use. A changed download fails the run. No project
packages are installed.

```sh
python3 -m unittest -v test_compare
bash run.sh > /tmp/pleris-asset-comparison.log 2>&1
```

For existing tools use `python3 compare.py /path/to/tla2tools.jar /path/to/tla/dist/cli.js`.
The runner reads the inputs once, prints SHA-256 hashes and writes the same
bytes to isolated working directories. Each tool gets one worker, seed 1,
fingerprint index 0, an explicit set limit and 60 seconds per case. The combined log includes tool
output, traces, exit codes and wall time including startup. A single run
cannot establish a speed advantage.

| Configuration | Evidence required from each checker |
| --- | --- |
| [Healthy](Healthy.cfg) | Explore every enabled ordering to completion. Exit 0, zero queued states and identical sets of 545 reachable states. |
| [Replay](Replay.cfg) | Reach the final retry. The intentional violation of `ReplayIncomplete` supplies a trace for all six [fixture](../asset-replay.json) observations. |
| [ByHash](ByHash.cfg) | After connection loss, a cleanup targeting the current hash removes generation 2 despite a live reference. `LiveBytes` fails. |
| [MissSlot](MissSlot.cfg) | Skip counting a secondary field when that owner also has a primary reference. The independent recount breaks `RegistryExact`. |

The standard healthy run uses `-dump reachable.dump` for both tools. Compare
all 11 variables of every reachable state, ignoring search order, field
order, set order and spaces. The log records a digest of the normalized
states or the first difference. Equal counts alone would miss a substituted
state. This compares reachable states, leaving transition graph equivalence
open.

The last three require exit 12, the named invariant and numbered states
with the expected data. A parse failure, timeout, deadlock or missing trace
fails the comparison. Search order can change the first counterexample.
Compare the violation and the values involved. Counts at early exit need
not match. Keep both logs and reduce disagreements before considering
TLA-ts for local use.

### Why the explicit set limit matters

In the [first comparison](https://github.com/studiokimeiga/perfect-web/actions/runs/50389710322/job/155464080383),
TLC completed the healthy search at 545 distinct states and produced the
three expected traces. TLA-ts 0.0.22 exited 1 with `ReferenceError: v0 is
not defined` in its optimized code on every case. To reproduce the default
engine behavior, run `bash run.sh --default-engine`. This diagnostic omits
both the set limit and state dump. A crash fails the run.

The comparison supplies `-maxSetSize 1000000` to **both** tools. This selects
[the ordinary TLA-ts engine](https://github.com/aidenybai/tla-ts/blob/b4b4eda4d855bceedcb71a73c81e2450c77d8e2c/packages/tla-ts/src/check.ts#L540-L546).
The limit applies to individual set enumerations and exceeds the sets used
here. It does not cap the search. Keep default and ordinary engine results
separate. An independent enumeration also predicted 545 distinct states.
Recheck this expectation deliberately if the bounds or transitions change.

## What the model covers

[ADR-0440](../../../docs/DECISIONS/ADR-0440-protected-feed-store.md)
separates logical retirement from physical collection. The model bounds a
namespace to one hash, two generations and two owners with two fields each.
Each field position represents one declaration. Every live slot refers to
the same generation, so the incremental registry only keeps two counts.
The invariant scans all four slots for **each** generation and declaration.

A writer stages one field change, then commits it atomically or rolls it
back. A cleanup worker captures a retired ID under the same lock. Losing the
connection releases the lock while retaining the target. The writer can now
republish identical bytes. Stale collection leaves the job pending. A fresh
attempt can acknowledge it. Failed collection also leaves the job pending.
Only exhaustion of both generation IDs with all jobs drained permits a
terminal self-loop. Deadlock checking stays on.

The replay restricts these actions to the schedule in
[#146](https://github.com/studiokimeiga/perfect-web/pull/146). The fixture
serves only as the expected observations. It never drives the unrestricted
search. Steps 2, 4, 6, 8, 12 and 13 correspond to publish, share, drop copy,
retire, republish and collect. The runner also checks the pending job after
the stale attempt, recapture at step 14 and idempotent retry at step 15.

Commit releases the modeled writer lock. Capture reacquires it separately,
allowing extra orderings between commit and cleanup. ADR-0440 requires an
uninterrupted session lock for immediate post-commit cleanup. Check that
stronger requirement in the adapter tests.

This is a safety check for one writer and one cleanup worker. Cross-hash
replacement, multi-field transactions, HTTP serving, unknown commits,
cascades, fairness and eventual cleanup remain outside the model. Run the
real adapter tests separately. No G3 decision depends on adopting a checker.
