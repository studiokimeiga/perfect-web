# Web failure census

**Audited repository revision:** `851e1773c3da1fbfedb489ea603aa80fa8e478dc` ([source](https://github.com/studiokimeiga/perfect-web/commit/851e1773c3da1fbfedb489ea603aa80fa8e478dc)). **Reviewed on 2026-12-18.**

**16 of 224 invariants have coverage within the bounds stated in their rows.** Another 161 have partial coverage. A working example counts toward partial coverage when the implementation still allows a relevant failure. These are engineering assessments of the [selected failure modes](README.md#method-and-limits), with no weighting for frequency or severity.

## Results by chapter

| Chapter | Covered | Partial | Specified but unproven | Missing | Outside scope | Total |
|---|---:|---:|---:|---:|---:|---:|
| [A–D · Types, effects, lifetimes and authority](taxonomy/01-language-lifecycle.md) | 2 | 34 | 0 | 2 | 0 | 38 |
| [E–H · Privacy, input, commands and databases](taxonomy/02-security-privacy.md) | 7 | 30 | 3 | 1 | 1 | 42 |
| [I–L · Ordering, caching, capacity and rendering](taxonomy/03-data-distribution-rendering.md) | 3 | 30 | 2 | 3 | 0 | 38 |
| [M–P · Forms, accessibility, localization and layout](taxonomy/04-forms-accessibility-browser.md) | 2 | 26 | 5 | 5 | 0 | 38 |
| [Q–T · Devices, streams, builds and upgrades](taxonomy/05-media-evolution-supply-chain.md) | 1 | 25 | 4 | 7 | 0 | 37 |
| [U–X · Evidence, tools, interop and operations](taxonomy/06-verification-operations-ai.md) | 1 | 16 | 5 | 7 | 2 | 31 |
| **Total** | 16 | 161 | 19 | 25 | 3 | 224 |

The covered IDs are B01, C04, F07, G02, G03, G04, G08, H02, H03, I02, K09, L01, M02, O05, S07 and V04. Read each finding for the specific implementation boundary. For instance, G08 covers committing an outbox record with a database write. Delivery to an external service is a separate question.

## What changed

The [September review](evidence/census-validation.json) classified 2 as covered, 42 partial, 120 specified but unproven, 57 missing and 3 outside scope. This review revisited all 224 and changed 141 classifications. Changes reflect both implementation work and differences in the evidence reviewed.

- **G02 and G05** illustrate why scope matters. [Three browser engines](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/docs/evidence/E14/idempotent-commands.txt#L36-L49) distinguished a retried add from two separate button presses. In the [PostgreSQL expiry test](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/spikes/own-renderer/server/src/tests/store_pg.rs#L454-L471), the same request adds another item after the receipt expires.
- **H07** moved from specified to partial. [PW0405 rejects the menu example](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/docs/evidence/E14/museum.txt#L37-L44), while [some other reads produce warnings](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/docs/evidence/E14/bounded-reads.txt#L61-L69). The [five museum cases](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/docs/evidence/E14/museum.txt#L67-L73) exercise particular programs. Passing them does not establish their five broader invariants.
- **I08** moved from covered to partial. A [single patch](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/spikes/own-renderer/public/pw-runtime.mjs#L5689-L5729) advances the held version before target validation. The [missing-target test](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/spikes/own-renderer/e2e/keyed-list.spec.mjs#L375-L391) checks the refusal and DOM. Whether replay can skip work after that refusal still needs a test.
- **U01 and P02** share an instrumentation gap. The [layout spike](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/spikes/layout-phase-scheduler/public/loaf.js#L15-L29) now reads script timings. The [store test](https://github.com/studiokimeiga/perfect-web/blob/851e1773c3da1fbfedb489ea603aa80fa8e478dc/spikes/own-renderer/e2e/performance.spec.mjs#L68-L79) still reads the frame property, which cannot establish missing browser support.

## How to read an entry

The six chapter tables are the authority for Parts 2 and 3. The status and finding describe this review. The original examples, proposed treatments, recommended layers, priorities and source IDs remain for context. Use the finding to distinguish what runs today from a design target.

| Status | Standard used in this review |
|---|---|
| Covered | The implementation enforces the stated invariant within a named boundary. The row links both source and a recorded result, including evidence that exercises the distinction at issue. |
| Partially covered | A concrete check or behavior addresses part of the failure. A relevant path, enforcement layer or necessary test remains open. This includes limited protections in reference apps and tools. |
| Specified but unproven | A design or research requirement describes the intended behavior. The inspected implementation evidence falls short of showing that behavior. |
| Missing | No precise contract or mechanism for the failure was found in the reviewed paths. A related feature or proposed test can still exist. |
| Intentionally outside scope | The essential guarantee belongs to the user, product specification or external system. |

This is a source and evidence review under [ADR-0027](../../docs/DECISIONS/ADR-0027-failure-census-and-evidence-validity.md). For each invariant we compared the required behavior with the relevant implementation, tests, recorded results or the nearest documented boundary. Where an older overview and the code disagreed, the code at the audited revision took precedence. For unimplemented cases the links show the scope of the search or the proposed requirement. An absence finding can change with better evidence.

Links in the finding column point to the tree inspected. Recorded runs retain their own commit, environment, controls and exclusions. We did not rerun the platform suites or certify this revision for release. A test source shows what it asserts. Only a result record shows what ran. [ADR-0342](../../docs/DECISIONS/ADR-0342-the-claim-measured.md) describes the narrower comparative experiment.

Run `python3 research/failures/tools/validate.py` from the repository root to count rows and check link structure. The [test suite](tools/test_validate.py) also checks the chapter totals and IDs. The optional JSON export includes the Markdown finding in `review` and its URLs in `audit_links`. Structural checks cannot judge whether a source supports the conclusion.

**Enforcement layers** range from A (construction), B (static checks), C (compiler derivation), D (runtime), E (host and deployment) and F (browser) to G (deterministic tests and model checking), H (domain policy) and I (outside available knowledge). Some obligations span multiple layers. The original P0/P1 markers refer to [research priorities](REQUIREMENTS.md).

**Developer cost** uses T (types), E (effects and authority), R (owned runtime protocols), U (native UI), X (foreign code and hosts), D (explicit policy), P (performance planning) and V (verification and tooling). See the [design cost review](README.md#rule-design-and-developer-cost-review) for the tradeoffs.

**Original evidence** uses S identifiers for external sources and R identifiers for the September repository snapshot. Model examples are constructed scenarios. The existing approaches illustrate techniques with limited scope.

[S01]: SOURCES.md#s01
[S02]: SOURCES.md#s02
[S03]: SOURCES.md#s03
[S04]: SOURCES.md#s04
[S05]: SOURCES.md#s05
[S06]: SOURCES.md#s06
[S07]: SOURCES.md#s07
[S08]: SOURCES.md#s08
[S09]: SOURCES.md#s09
[S10]: SOURCES.md#s10
[S11]: SOURCES.md#s11
[S12]: SOURCES.md#s12
[S13]: SOURCES.md#s13
[S14]: SOURCES.md#s14
[S15]: SOURCES.md#s15
[S16]: SOURCES.md#s16
[S17]: SOURCES.md#s17
[S18]: SOURCES.md#s18
[S19]: SOURCES.md#s19
[S20]: SOURCES.md#s20
[S21]: SOURCES.md#s21
[S22]: SOURCES.md#s22
[S23]: SOURCES.md#s23
[S24]: SOURCES.md#s24
[S25]: SOURCES.md#s25
[S26]: SOURCES.md#s26
[S27]: SOURCES.md#s27
[S28]: SOURCES.md#s28
[S29]: SOURCES.md#s29
[S30]: SOURCES.md#s30
[S31]: SOURCES.md#s31
[S32]: SOURCES.md#s32
[S33]: SOURCES.md#s33
[S34]: SOURCES.md#s34
[S35]: SOURCES.md#s35
[S36]: SOURCES.md#s36
[S37]: SOURCES.md#s37
[S38]: SOURCES.md#s38
[S39]: SOURCES.md#s39
[S40]: SOURCES.md#s40
[S41]: SOURCES.md#s41
[S42]: SOURCES.md#s42
[S43]: SOURCES.md#s43
[S44]: SOURCES.md#s44
[S45]: SOURCES.md#s45
[S46]: SOURCES.md#s46
[S47]: SOURCES.md#s47
[S48]: SOURCES.md#s48
[S49]: SOURCES.md#s49
[S50]: SOURCES.md#s50
[S51]: SOURCES.md#s51
[S52]: SOURCES.md#s52
[S53]: SOURCES.md#s53
[S54]: SOURCES.md#s54
[S55]: SOURCES.md#s55
[S56]: SOURCES.md#s56
[S57]: SOURCES.md#s57
[S58]: SOURCES.md#s58
[S59]: SOURCES.md#s59
[S60]: SOURCES.md#s60
[S61]: SOURCES.md#s61
[S62]: SOURCES.md#s62
[S63]: SOURCES.md#s63
[S64]: SOURCES.md#s64
[S65]: SOURCES.md#s65
[S66]: SOURCES.md#s66
[S67]: SOURCES.md#s67
[S68]: SOURCES.md#s68
[S69]: SOURCES.md#s69
[S70]: SOURCES.md#s70
[S71]: SOURCES.md#s71
[S72]: SOURCES.md#s72
[S73]: SOURCES.md#s73
[S74]: SOURCES.md#s74
[S75]: SOURCES.md#s75
[S76]: SOURCES.md#s76
[R1]: SOURCES.md#r1
[R2]: SOURCES.md#r2
[R3]: SOURCES.md#r3
[R4]: SOURCES.md#r4
[R5]: SOURCES.md#r5
[R6]: SOURCES.md#r6
[R7]: SOURCES.md#r7
[R8]: SOURCES.md#r8
[R9]: SOURCES.md#r9
[R10]: SOURCES.md#r10
[R11]: SOURCES.md#r11
[R12]: SOURCES.md#r12
[R13]: SOURCES.md#r13
[R14]: SOURCES.md#r14
[R15]: SOURCES.md#r15
