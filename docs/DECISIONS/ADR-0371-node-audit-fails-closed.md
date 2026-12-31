# ADR-0371: an audit passes only with a complete report from a valid producer

Status: accepted under the owner's delegation, 2026-10-20; assigned by the
integrator to train-12 after the Vite update. Milestone: E14.

## Finding

`scripts/audit-node.sh` discarded the exit status of `pnpm audit`, ignored
its stderr and treated JSON parse errors or absent `advisories` as no
advisories. An empty response, registry error or truncated response could
therefore print `audit-node: OK`. A new regression suite against the
unchanged wrapper ran 22 tests and failed 18 assertions before this repair.

## Decision

Keep the existing documented allowance file and severity coverage. Separate
report validation into `scripts/audit_node.py`, called by the same shell
entry point. A normal invocation captures the exact audit exit status and
stderr remains visible. Only status 0 with no advisories, or status 1 with
advisories, is a valid producer. Status 1 may pass only when every reported
advisory is documented in the existing allowance file. Stdin mode (`-`)
validates a supplied report without claiming an observed producer status.

Before applying any allowance, require a JSON object with no duplicate
keys or error member, an advisory object, metadata with all five known
severity counts as nonnegative integers, and exact agreement between those counts and the advisory entries, by
severity. Every advisory must have its GHSA identity,
known severity, package name and title. A missing allowance file is a
configuration error. Unknown or incomplete shapes fail closed with exit 2;
a valid, unreviewed advisory fails with exit 1. No successful message is
printed for either. A future pnpm report-format change requires an explicit
validator update rather than silently accepting an unrecognized report.

## Count semantics checked against the pinned producer

pnpm 10.15.1's [audit handler](https://github.com/pnpm/pnpm/blob/v10.15.1/lockfile/plugin-commands-audit/src/audit.ts)
reads the registry's severity counts, removes configured ignored advisories
one entry at a time, and increments the corresponding ignored count by one.
Its JSON output retains the original metadata after those removals. Exact
comparison therefore also refuses a report filtered by pnpm's own ignore
configuration; this repository's documented allowance file remains the
single review boundary. The actual reports before and after ADR-0370 agree
exactly by severity: moderate 4/high 3, then high 1. Root review found that
checking only whether both collections were nonempty allowed missing
subsets; two added regression tests failed before the exact comparison. Separate controls weaken the check to nonempty agreement and total-only agreement; each must fail its named missing-subset or severity-redistribution assertion.

## Evidence and limits

Tests exercise the shell entry point with realistic JSON and a separate
fake pnpm process, including producer failures with superficially valid
reports. Mutation controls require named body assertion failures through
the existing canonical Python producer protocol; syntax errors, timeouts
and producer failures earn no kill. `just e14-node-audit` records both.
The regression tests also run in `just evidence-gates`.

This proves validation and failure propagation, not the completeness or
accuracy of the registry's advisory database. Existing documented advisory
allowances are not changed by this repair. Network outages now fail the
audit and require a later successful scan.

The final 24 audit regressions and 26 baseline-harness tests pass locally.
[Before/after command output](../evidence/tooling/node-audit-regression-2026-10-20.txt).
The whole 18-control campaign and full CI remain required on the exact
commit before the train is advanced.


## Landing (2026-10-21)

Landed on `master` with train-12 at `e7664d2eb01aa8c6e91df594bd7270a84a8bf8de`
after exact-commit CI ([39584219053](https://github.com/studiokimeiga/perfect-web/actions/runs/39584219053))
and automatic track verification ([39575516650](https://github.com/studiokimeiga/perfect-web/actions/runs/39575516650)).
Dated statements above that call landing or combined gates pending describe
the candidate before it landed and are kept as written. The
[acceptance record](../diagnostics/train-12/acceptance-record-2026-10-21.md)
states what the landing's evidence does and does not prove.

## 2026-10-29 dependency refresh after a real audit refusal

Both fresh CI events at `88f577a2` refused HIGH
[GHSA-3f7j-7jwc-fxfj](https://github.com/sebhildebrandt/systeminformation/security/advisories/GHSA-3f7j-7jwc-fxfj).
Their Rust audits passed. Cypress 15.21.1 brings `systeminformation` 5.33.15;
the maintainer identifies versions below 5.33.16 as affected and 5.33.16 as
patched. A local normal `scripts/audit-node.sh` invocation also refused before
any dependency change. This candidate remains unaccepted.

Use a root range-scoped override from `systeminformation@<5.33.16` to 5.33.16,
and regenerate the workspace lock with pinned pnpm 10.15.1. The package remains
MIT, with no install lifecycle script. No allowance, severity, validator or
audit policy changes. The SvelteKit sandbox has no Cypress/systeminformation
dependency and needs no unrelated lock change.

The maintainer's [patch](https://github.com/sebhildebrandt/systeminformation/commit/5014c6d25cfce7363b937977327baa853cdba0bf)
changes Windows sanitization and the services-name whitelist. A pure-function
diagnostic on real Windows Node 24.18.0 exercises the installed upstream
sanitizer: curly string delimiters fail before repair while an ordinary
`Spooler` name passes. It calls no service or PowerShell operation and makes
no end-to-end exploit or whitelist coverage claim. Preserve those before/after
bytes and the actual audit refusal; all fresh successor gates remain required.
The [follow-up record](../diagnostics/systeminformation-security-2026-10-29.md)
links the raw evidence and records the actual Cypress compatibility execution.

## 2026-11-02 dependency refresh: glob and minimatch

PR #63's CI at `9ddcfec5` (run 41333137363, "licenses and advisories")
refused two moderate advisories published 2026-10-30; its Rust audit
passed. A local normal `scripts/audit-node.sh` at the same lockfile
refused the same two, exit 1:

- [GHSA-3g3m-2fjr-6pw4](https://github.com/advisories/GHSA-3g3m-2fjr-6pw4)
  (CVE-2026-118773): `glob` `>= 9.0.0, <= 14.0.1`, an `AbortSignal` that
  does not stop an async walk; patched 14.0.2.
- [GHSA-g3hv-75wg-m249](https://github.com/advisories/GHSA-g3hv-75wg-m249)
  (CVE-2026-118764): `minimatch` `< 11.0.1`, a denial of service by
  amplified glob parts; patched 11.0.1.

Neither has a patched release on the line the lock held: `glob` 13 ends at
13.0.6 and `minimatch` 10 at 10.2.6 (the registry, 2026-11-02). Both reach
the workspace only as `spikes/marko-stream-resume` and `spikes/pw-to-marko`
-> `@marko/run@0.11.8` -> `glob@^13.0.6` -> `minimatch@^10.2.2`.

Use a root range-scoped override from `glob@>=9.0.0 <14.0.2` (the advisory's
range) to 14.0.3, and regenerate the workspace lock with pinned pnpm
10.15.1. `minimatch` is not overridden: `glob` 14.0.3 asks for
`^11.0.2`, all of it patched, and a future `minimatch` below 11.0.1 elsewhere
fails this audit rather than being forced across majors unseen. The lock
moves four packages and nothing else: `glob` 13.0.6 to 14.0.3, `minimatch`
10.2.6 to 11.0.4, `path-scurry` 2.0.2 to 3.0.0, and the new
`@isaacs/nonrecursive-glob-match` 1.0.3. All four are BlueOak-1.0.0, as
`glob` 13 and `minimatch` 10 were, by the same publisher, with no install
lifecycle script. No allowance, severity, validator or audit policy
changes; neither benchmark sandbox lock holds either package.

- **A major across `@marko/run`'s range.** `glob` 14 changes walker
  internals, `ignore` patterns that start with `/`, and drops the `debug`
  option (its changelog). `@marko/run` 0.11.8 calls `glob` once:
  `glob("{.tsconfig*,tsconfig*.json}", { root })`, then `.length > 0`. That
  call returns the same matches under 13.0.6 and 14.0.3 in both spikes and
  the SvelteKit baseline, and `marko-run build` of
  `spikes/marko-stream-resume` succeeds with 14.0.3 linked.
- **A release hours old.** `minimatch` 11.0.4 was published on 2026-11-02
  at 04:50Z. Its package is byte-identical to 11.0.3 (2026-10-28), the
  registry's tarball checked against its integrity, but for
  `package.json`'s `version` and `engines` (Node 18 dropped); the upstream
  compare of the two tags shows the same.
- **After:** `scripts/audit-node.sh` prints `audit-node: OK (no new
  advisories; 4 accepted and documented)`, exit 0, and `pnpm install
  --frozen-lockfile --offline` accepts the lock. Revisit when `@marko/run`
  asks for `glob` 14 itself (the override is then removed), or when ADR-0002
  retires Marko.

## 2026-11-17: an allowance no advisory matches is refused

The baselines' patches (ADR-0120, amended) left four allowances no audit
reported, and #124 had removed two more by hand: nothing said an allowance
had outlived its advisory, as `audit-node: OK` counted the allow list, not
what it matched. `scripts/audit_node.py` now refuses an allowance that no
reported advisory names (exit 1, each named), so an allowance goes with its
advisory as it came with its reason; a corrected or withdrawn record fails
the audit as a new advisory does, until the entry goes. Its OK line says
each allowance was reported. Held by `scripts/tests/test_node_audit.py`
(an unmatched allowance is refused and named; a clean report with an empty
list passes) and a mutant of its own in `scripts/node_audit_mutations.py`,
"an allowance no advisory matches passes", killed. The rule shadowed the
others at first: the tests' fixture listed its one allowance for every
report, so a mutant that let a broken report through was refused anyway,
as an unmatched allowance, and 15 of the 19 mutants lived in the first run
(`e14-node-audit`, verify 44011580223, refused its frozen inventory before
that). The fixture now lists its allowance only where the report holds it,
and each refusal is held to its own reason: 19 of 19 killed.


## 2026-11-17: an advisory counts once for each of its findings

GitHub updated GHSA-fc5q-39xc-vjpf (picomatch through 4.0.7, a ReDoS from
attacker-supplied extglob patterns, high) at 15:56Z, and from then every
audit was refused: `advisories and severity counts disagree`. The registry
counted it as two highs, picomatch being in the tree at 4.0.7 and at 2.3.2,
where the validator counted one per advisory. Its rule ("exact agreement
between those counts and the advisory entries") had held because every
advisory reported so far had one finding.

**What the counts count**, read against the producer:
- pnpm 10.15.1 posts its audit tree to the registry's
  `/-/npm/v1/security/audits` and returns the registry's answer as it is
  (`lockfile/audit/src/index.ts`): the counts are the registry's.
- Its tree is strict. One walked set serves every importer (pnpm's
  lockfile walker), and a node's `requires` name its own children alone
  (`lockfileToAuditTree.ts`), so each depPath is one node, reached by one
  path. A finding is such a node: a version of its package under one set of
  peers, so two findings may share a version.
- The real report counted three highs, from one advisory with one finding
  and one with two.
- The review's probe, of two importers on one version under different
  peers, gave picomatch 2.3.2 two findings with one path each, and the
  registry counted both.

So the registry counts one per finding. A count by paths agrees while each
finding has one; a count by distinct versions does not, and would refuse
the probe's report.

**Decision.** An advisory counts once for each of its findings
(`findings_of`), and each finding must name its version and exactly one
path, a string. A finding with any other number of paths is a report this
validator has not seen. It is refused until it is read, as "Decision" asks
of any report-format change. An advisory without findings is refused too.

**Held by** `scripts/tests/test_node_audit.py`:
- an advisory found at two versions, and one found twice at one version,
  each pass with two counted and are refused with one;
- an advisory without findings, a finding without its version, and a
  finding without exactly one string path are each refused, for that
  reason whatever the counts say.

Seven mutants of their own, in `scripts/node_audit_mutations.py`, are
killed, among them one that counts distinct versions and one that admits an
empty list of findings. The fixture's advisory now carries the one finding
a real report gives.

**The advisory itself** is accepted in `tools/node-audit-allow.txt`, with
its reason and the condition to revisit. No picomatch release is patched.
picomatch is in the tree only under the three projects built with Vite (the
benchmark baseline and the two Marko spikes). Its consumers there are Vite,
tinyglobby, fdir, the rollup plugins, anymatch and micromatch. Each compiles
patterns from this repository's code and configuration, or from the tools'
own code and manifests, and no request reaches one. The real report passes:
`audit-node: OK (no new advisories; 5 accepted and documented, each
reported)`.

**Reviewed** independently (2026-11-17, at `fcb99ba7`): no high finding.
Its two mediums are repaired:
- **M1:** the count is per finding, not per version. The first text said
  version, and a count of distinct versions would pass the first tests and
  refuse the probe's report.
- **M2:** the allowance named only the two paths the report shows, where
  the walker first met each version. It now names every consumer, and its
  revisit is any of them.

Its lows are repaired too:
- the strict tree, not "each package once", is why a finding has one path;
- each refusal test is held to its own reason, its empty and non-string
  cases among them;
- `e14-node-audit`'s evidence is recorded again in the pull request's
  verify.

Not taken: refusing duplicate paths within an advisory, which no report
has shown.


## 2026-12-19: repair newly reached Node audit

After the Rust advisory repair (ADR-0363), the [audit](https://github.com/studiokimeiga/perfect-web/actions/runs/50517197104/job/155874257860)
reported eleven previously masked Node advisories:
glob (GHSA-qxr8-q827-836c, GHSA-c6wh-w8c3-cv3g), cross-spawn
(GHSA-ghv9-86vm-4v8m, GHSA-m6qr-m48x-3xhh, GHSA-w3gc-668g-rf8f),
minimatch (GHSA-cf2h-pxjq-68xw, GHSA-c859-jr93-m5j4, GHSA-hqmv-qgp3-jx75),
ws (GHSA-37g9-w4hg-h9qr), semver (GHSA-rfgr-cjwv-66j6),
and Vite (GHSA-p4f5-76q4-ffq7). The first Node-patched candidate
exposed an additional minimatch advisory, GHSA-3924-r96c-gp9w,
requiring 11.0.10 instead of 11.0.8.

Decision: Vite 8.3.7 (ADR-0370); extend the existing glob range override
to 14.0.6; range-scoped overrides on the installed major lines for
minimatch 11.0.10, cross-spawn 7.1.1, ws 7.5.14 and semver 7.8.6.
Keep the existing root/harness lock separation; Next's sandbox has its own
semver override; SvelteKit's sandbox gets Vite 8.3.7. Resolver changes
include Vite's updated Rolldown and PostCSS dependency trees, and
minimatch's updated nonrecursive matcher. Review acknowledges the optional
Rolldown WASI fallback dependencies. No feature, production application
code, severity filter or audit implementation is changed.

The existing allowance for [GHSA-fc5q-39xc-vjpf](https://github.com/advisories/GHSA-fc5q-39xc-vjpf)
was rejected by the unchanged fail-closed instrument because the advisory
is no longer reported. GitHub withdrew it on November 18. Remove that
one stale allowance; retain all four remaining documented allowances.

[Read-only generation and audit](https://github.com/studiokimeiga/perfect-web/actions/runs/50517831028/job/155876237658):
pnpm 10.15.1 regenerated the workspace and both harness locks; their
retrieved bytes match the logged SHA-256 hashes and the previous run.
Both harness manifest/lock tests passed. The frozen workspace install
with lifecycle scripts disabled and the unchanged Node audit passed
(no new advisories, four existing documented allowances). Exact-head
CI, normal bootstrap, baseline builds/contract, affected recipes and
browser gates remain pending. Standalone benchmark sandbox offline
installation and vendor rebuilds are not proven by this check.

## Marko dependency update, 2026-12-23

The [master audit](https://github.com/studiokimeiga/perfect-web/actions/runs/51472618964/job/159065436625)
reported six advisories for domutils 3.2.2 in both Marko test applications.
The existing `@marko/run` 0.11.8 range accepts `@marko/vite` 6.1.15.
That plugin accepts the pinned Vite 8 and Marko compiler 5 and selects
htmlparser2 12.0.0, which accepts domutils 4.1.2. Updating the workspace
lock keeps the parser and its DOM libraries on compatible major versions.
The audit script, four existing exceptions and direct dependencies are unchanged.

The installed packages and npm metadata give these licenses for the updated
dependency chain. The lock records the optional native parser bindings.

- MIT covers `@marko/vite` 6.1.15, `@chialab/estransform` 0.20.1,
  `oxc-parser` and `@oxc-project/types` 0.164.0, `htmljs-parser` 5.23.0,
  `htmlparser2` 12.0.0, `dom-serializer` 3.2.0, `resolve-sync` 1.3.0
  and `resolve.exports` 2.0.4.
- BSD-2-Clause covers `domutils` 4.1.2, `domhandler` 6.0.1,
  `domelementtype` 3.0.0 and `entities` 8.1.0 and 9.0.0.

The legacy Store conversion in `spikes/pw-to-marko/run.sh` stops before
the Marko build. On the base commit and this branch, `pw emit-marko`
skips all six layout-composed Store pages. The static, counter and streamed
routes can be built and tested separately.

## 2026-12-30 dependency refresh: minimatch

PR #191's CI at `0ee4c6ae6` (run 52678268694, "licenses and advisories")
refused one moderate advisory, published 2026-12-30 at 00:40Z. Its Rust audit
passed. The lock is master's, so every pull request is refused the same:

- [GHSA-p9q2-3w37-w9wr](https://github.com/advisories/GHSA-p9q2-3w37-w9wr):
  `minimatch` `>= 11.0.0, < 11.0.25`, a pattern whose compiling takes
  superlinear time; patched 11.0.25.

It reaches the workspace as it did on 2026-11-02, by `@marko/run@0.11.8` ->
`glob@14.0.6` -> `minimatch`. `@marko/run` hands it one pattern of its own,
so no reader and no author gives it one, and nothing that is shipped holds it.

The root override moves from `minimatch@>=11.0.0 <11.0.10` at 11.0.10 to
`<11.0.25` at 11.0.25, the first patched release, published 2026-12-25. Later
ones are out, three of them less than two days old, and none is needed. The lock
moves three packages and nothing else: `minimatch` 11.0.10 to 11.0.25,
`brace-expansion` 5.0.12 to 5.1.6 (2026-12-17) and
`@isaacs/nonrecursive-glob-match` 1.1.9 to 1.1.14 (2026-12-28), since this
`minimatch` asks for `^5.1.6` and `^1.1.13`. Their licenses are what they were
(BlueOak-1.0.0, MIT, BlueOak-1.0.0), and none has an install lifecycle script.
No allowance, severity, validator or audit policy changes.

**After:** `minimatch` is no longer reported. Eight advisories published later the
same evening are, against `ws` and `glob`; the next section takes them.

## 2026-12-31 dependency refresh: ws and glob

PR #210's CI at `c0d89ca01` ("licenses and advisories") refused eight advisories
published from 2026-12-30 21:04Z to 2026-12-31 00:30Z, after the section above was
written. The lock's versions are master's, so every pull request is refused the
same.

| Package | Advisories | Patched |
| --- | --- | --- |
| `ws` 7.5.14 | GHSA-rx28-c24h-x234, GHSA-w7p6-25gg-jppr (high) | 7.5.15 |
| `ws` 7.5.14 | GHSA-8862-65x6-997w, GHSA-25qv-j4h4-x525 (high) | 7.5.16 |
| `glob` 14.0.6 | GHSA-hp5p-9wvv-f553, GHSA-c2rc-mfgr-7g6v (moderate) | 14.0.8, 14.0.9 |
| `glob` 14.0.6 | GHSA-ph72-6qx5-m2gq (moderate) | 15.0.5 |
| `glob` 14.0.6 | GHSA-w4g8-mp59-hhc3 (low) | 15.0.14 |

`ws` 7 is reached by `cypress` -> `chrome-remote-interface`, in
`spikes/todomvc-cypress`, which runs a test suite against a server on the same
machine. `glob` is reached by `@marko/run@0.11.8`, in `spikes/marko-stream-resume`
and `spikes/pw-to-marko`. Nothing that is shipped holds either.

- `ws` moves to 7.5.16 (2026-12-18), by its override. A message of 200,000
  characters makes the round trip between its client and its server. Cypress itself
  was not run with it, here or in this pull request's CI: `e14-todomvc`,
  `e14-device-store-cypress` and `e14-head-to-head` run it, next time they are
  recorded.
- `glob` moves to 15.0.14 (2026-12-25), by its override: no 14 has a patch for the
  last two. This is a second major past the range `@marko/run` asks for. It calls
  `glob` once, `glob("{.tsconfig*,tsconfig*.json}", { root })`, as recorded on
  2026-11-02. That call gives the same matches under 14.0.6 and 15.0.14 in a folder
  of three configurations, in both benchmark baselines, and in
  `spikes/marko-stream-resume`, where there are none. Linked with 15.0.14,
  `marko-run build` succeeds in both spikes (`spikes/pw-to-marko` with its static,
  counter and streamed routes), and `measure.mjs` of the first passes its checks.
- `glob` 15.0.14 asks for `minimatch` `^11.0.26` and `path-scurry` `^4.1.5`. The
  overrides hold them at 11.0.26 (2026-12-25) and 4.1.5 (2026-12-22): the lock
  would otherwise take releases of two and three days ago, which nothing asks for.
- `lru-cache` 11.5.2 and `minipass` 7.1.3 leave the lock, since `glob` 15 asks for
  neither.

No allowance, severity, validator or audit policy changes.

**After:** `scripts/audit-node.sh` prints `audit-node: OK (no new advisories; 4
accepted and documented, each reported)`, exit 0.
