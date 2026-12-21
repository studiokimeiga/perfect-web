# Web Failure Census

The [implementation audit](../../research/failures/CENSUS.md) covers all 224
failure modes on [`851e1773`](https://github.com/studiokimeiga/perfect-web/commit/851e1773c3da1fbfedb489ea603aa80fa8e478dc).
Each assessment names its scope and links to the reviewed revision.
The [research report](../../research/failures/README.md) preserves the original
September 2026 analysis.

- [Compile-fail, runtime, and policy obligations](../../research/failures/OBLIGATIONS.md)
- [DX, performance, security, prior art, priorities, and residual uncertainty](../../research/failures/REQUIREMENTS.md)
- [Implemented tooling changes and evidence](../../research/failures/IMPLEMENTATION.md)

The priority and proposed charter/risk/milestone amendments have one home:
`research/failures/REQUIREMENTS.md`, Parts 12 and 13. Do not copy that backlog into
several independent checklists. Link stable failure IDs from actual implementation
work. [NEXT](../NEXT.md) tracks implementation order.

Governance: [ADR-0027](../DECISIONS/ADR-0027-failure-census-and-evidence-validity.md).

The chapter tables distinguish observed behavior from proposed requirements.
The validator checks their structure. Existing test records identify the revisions
on which those tests ran.
