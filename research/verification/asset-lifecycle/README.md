# Can both checkers catch a stale asset deletion?

Run **the same TLA+ module** with [official TLC](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0)
and [TLA-ts](https://github.com/aidenybai/tla-ts/tree/9f854231847081260d692e3e407ce68eb5159cdd).
TLC is the reference for [#145](https://github.com/studiokimeiga/perfect-web/issues/145).
The question is whether a second checker could shorten local feedback.
Neither checker runs Pleris code.

## Reproduce

The latest GitHub release checked on 2026-12-19 was still
[`tla@0.0.22`](https://github.com/aidenybai/tla-ts/releases/tag/tla%400.0.22).
Build from the full [fix commit](https://github.com/aidenybai/tla-ts/commit/9f854231847081260d692e3e407ce68eb5159cdd)
instead. It closes [#2114](https://github.com/aidenybai/tla-ts/issues/2114)
and adds a nine-scalar regression. The source package still reports 0.0.22;
its version string alone does not identify the fix.

From this directory, use Bash, Git, curl, OpenSSL, Python 3.10+, Java 17+,
Node 26.15.1 (upstream's .node-version), pnpm 10.12.1 (upstream's
packageManager), and Bun 1.5.0. The read-only workflow pins the corresponding
setup actions and tool versions. The wrapper verifies the unchanged TLC v1.8.0
JAR SHA-256, fetches and checks the full Git commit and its object hashes,
installs using that commit's frozen pnpm lockfile and package integrity records
(with lifecycle scripts disabled), applies the local observation hooks and
builds the CLI in a temporary directory. It logs source/lockfile/observer and
CLI digests and tool versions. Inputs are reproducibly pinned, not a claim of
bit-identical artifacts across machines. No production packages are installed.

```sh
python3 -m unittest -v test_compare
bash run.sh > /tmp/pleris-asset-comparison.log 2>&1
```

For a locally built, **instrumented** CLI use
`python3 compare.py /path/to/tla2tools.jar /path/to/tla-ts/packages/tla-ts/dist/cli.js`.
The runner reads inputs once, prints SHA-256 hashes and writes identical
bytes to isolated working directories. Each tool gets one worker, seed 1,
fingerprint index 0 and a 60-second timeout per invocation. The TLC and
ordinary tier receive `-maxSetSize 1000000`; the typed tier must omit it.

| Configuration | Evidence required from each checker |
| --- | --- |
| [Healthy](Healthy.cfg) | Complete search, exit 0, zero queued states, identical sets of 545 reachable states. |
| [Replay](Replay.cfg) | Final intentional `ReplayIncomplete` violation; six [fixture](../asset-replay.json) observations and matching full trace through the retry. |
| [ByHash](ByHash.cfg) | `LiveBytes` fails: stale cleanup removes the live generation 2 after connection loss. |
| [MissSlot](MissSlot.cfg) | `RegistryExact` fails: the independent recount catches the omitted secondary slot. |

### Measuring the optimized tier without silently disabling it

At the pinned source, [check.ts](https://github.com/aidenybai/tla-ts/blob/9f854231847081260d692e3e407ce68eb5159cdd/packages/tla-ts/src/check.ts#L1966-L1975)
disables typed search for an ordinary `-dump` or an explicit set limit.
The healthy comparison therefore has **two passes**:

- Timing: one invocation of each checker for each of the four cases with no
  state dump or per-state capture. The Node compile cache is disabled for
  both TLA-ts tiers. Report wall time including startup (one measurement,
  not a statistically established speedup).
- State evidence: TLC and ordinary TLA-ts use `-dump reachable.dump`.
  A separate typed run observes each actual decoded queue entry just before
  expansion, with one worker, in both serial loops. It serializes all 11
  variables using upstream value readers and emits the buffer only on
  successful search completion. Compare all unique states, ignoring only
  discovery/field/set ordering and spaces, and report normalized SHA-256.

[instrument_typed.py](instrument_typed.py) is an observation-only local
patch, guarded by exact source anchors. It does not change the upstream bug
fix, transition logic, tier-selection predicates or state storage. Both timed
and evidence candidate runs use this same build; timing disables per-state
capture but retains a minimal acceptance marker and guarded hook. This is not
an uninstrumented release benchmark. Remove these hooks once upstream can
export typed state evidence and attest to tier selection.

The marker is emitted for typed healthy runs only where check.ts accepts
the completed typed result. For counterexamples it is emitted only after
the checker reconstructs and accepts the typed path using ordinary replay.
Requesting the default path or successfully compiling a typed search is not
proof it was used. Missing, unexpected or duplicate markers, including
silent fallback to the ordinary engine, fail the comparison.

Every fault run requires exit 12, the intended invariant, complete numbered
states and the independent semantic witness checks. Compare the full traces;
the deterministic replay must agree state by state, while different
independently validated fault witnesses are reported rather than equated.
Counts at early exit need not match. A crash, timeout, missing trace, wrong
invariant or incomplete/mismatched state set is a failure. State equality
does not establish transition graph equivalence.

### Historical evidence (not results for the fixed source)

On [the initial comparison](https://github.com/studiokimeiga/perfect-web/actions/runs/50389710322/job/155464080383),
TLC completed at 545 distinct states but TLA-ts 0.0.22's optimized engine
crashed with `ReferenceError: v0 is not defined` in all four cases.
[The ordinary-engine comparison](https://github.com/studiokimeiga/perfect-web/actions/runs/50390384230/job/155466491232)
at `cb230eb` passed, with 1,734 generated states, 545 distinct states,
zero queued, depth 19; normalized state SHA-256
`44b2556bf11c584b5b6622fba83e7b1477f64b2aef53f5de01ac2c86fc867df5`.
The three original traces contained 31 states total. The original timings
included the healthy dump, so do not compare them directly with the new timed pass.

### Executed fixed-source comparison (2026-12-19)

[Hosted comparison](https://github.com/studiokimeiga/perfect-web/actions/runs/50509913105/job/155851683314)
passed at [`75203da`](https://github.com/studiokimeiga/perfect-web/commit/75203da26c03262653ec9cac21e6202f86cef92d)
against base `851e1773` (test merge `1beefe4`). Java 17.0.21.1, Node
26.15.1, pnpm 10.12.1, Bun 1.5.0, Ubuntu 24.04.5. All nine runner tests
and 15 checker invocations passed their respective evidence checks.

| Case | Result in all three | TLC (s) | Ordinary (s) | Typed (s) |
| --- | --- | ---: | ---: | ---: |
| Healthy | 1,734 generated, 545 distinct, 0 queued, depth 19; all states match | 0.905 | 0.160 | 0.152 |
| Replay | `ReplayIncomplete`, all 16 trace states match, six fixture checkpoints and retry | 1.024 | 0.140 | 0.160 |
| ByHash | `LiveBytes`, all 10 trace states match | 0.388 | 0.150 | 0.160 |
| MissSlot | `RegistryExact`, all 5 trace states match | 0.363 | 0.138 | 0.159 |

Each candidate's complete normalized state set matched TLC, SHA-256
`44b2556bf11c584b5b6622fba83e7b1477f64b2aef53f5de01ac2c86fc867df5`,
including all 11 fields of every state. The typed marker was accepted for
all four timed invocations and the separate healthy evidence invocation.
The ordinary marker was also accepted on every ordinary invocation.
The three counterexample paths agree field by field (31 states total).
The measurements are one wall-time sample each, not repeatability or
general speed claims; there is little typed-tier advantage over the ordinary
tier on this small model. The observation-only source patch and separate
capture pass remain limitations, as described above.

Build evidence in the same job: lockfile SHA-256
`39768e0d44a294b7e4e46bc6289a3ab8c960952a3d69b5b379e84c9f8e1af57b`;
instrumented check.ts
`521ca799d77287e11a8822a19e1e22cabb497c9746d89d675ed5cb5ea5a3d67d`,
typed-tier.ts
`8e7a1d854eef44b21f66d2a378c7073fcb5cfaf4d839596e199168d881136fd9`,
CLI entry file
`45a2f109bc8ecec863e1f6f8e8a010cf2536dd6a431911d9714cc909d5c454b6`.
These hashes describe this run, not promised bit-for-bit future builds.

The [first hosted follow-up](https://github.com/studiokimeiga/perfect-web/actions/runs/50509775530/job/155851263198)
passed all nine parser/evidence tests but stopped before checker execution
because the version probe ran from Pleris's root, where pnpm selected 10.15.1.
The correction probes the actual pinned upstream checkout with automatic
package-manager switching off. No checker timings or coverage from that failed
run count as evidence.

The local executor failed to start, so neither `just preflight` nor the
tests were executed locally. The above is hosted evidence from the exact
commit named, not proof of the implementation adapters, other repository
checks or unrestricted state spaces.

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
