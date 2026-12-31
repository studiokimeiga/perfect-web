#!/usr/bin/env python3
"""Mutation controls for ADR-0481: a fragment kept for everyone holds no one reader's
value.

Each mutant undoes one part of it: which materialization is asked, what of it is, what
it is told that it keeps, and that it is told once. Each must fail
`compiler/pw-core/tests/shared_fragment.rs`, at an `assert`.

Run from the repository root. The source is restored after every mutant, whatever
happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"

SUITES = [
    ("shared_fragment", ROOT / "compiler/pw-core/tests/shared_fragment.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "what a shared fragment's body keeps is not asked",
        CHECK,
        "    if let Some(shared) = kept_shared {\n",
        "    if let Some(shared) = kept_shared.filter(|_| false) {\n",
    ),
    (
        "one kept for each reader is asked too",
        CHECK,
        'decl.kind == DeclKind::Materialize && p.value.trim() == "public"',
        'decl.kind == DeclKind::Materialize && !p.value.trim().is_empty()',
    ),
    (
        "what it depends on is told again",
        CHECK,
        "!kept.is_public() && !out.iter().any(told)",
        "!kept.is_public() && (!out.iter().any(told) || true)",
    ),
    (
        "every other's error counts as its own",
        CHECK,
        "            && whole.contains(&d.primary_span.start)\n",
        "",
    ),
    (
        "a secret that it only uses is kept",
        CHECK,
        "    let kept = reads.answers(def);\n",
        "    let kept = reads.observed(def);\n",
    ),
    (
        "the first thing it reads is named, whatever that is",
        CHECK,
        "            brought.any(|r| told_of.restrictions().any(|k| k == r))\n",
        "            brought.any(|r| told_of.restrictions().any(|k| k == r)) || true\n",
    ),
    (
        "what it is named for is all that it keeps",
        CHECK,
        "kept), |s| (&s.name, &s.label));",
        "kept), |s| (&s.name, kept));",
    ),
    (
        "what only its type says is told by nothing",
        CHECK,
        "        out.push(keeps_a_readers(hir, id, shared, from.as_ref(), &kept));\n",
        "        if from.is_some() {\n            out.push(keeps_a_readers(hir, id, shared, from.as_ref(), &kept));\n        }\n",
    ),
    (
        "a parameter is told to be left out",
        CHECK,
        "        Some(By::Param(_)) => format!(\"give `{name}` a parameter",
        "        Some(By::Param(_)) if false => format!(\"give `{name}` a parameter",
    ),
    (
        "a value is told to be kept apart, where no page reads it",
        CHECK,
        "        false if decl.ret.is_some() => instead,\n",
        "",
    ),
    (
        "a reader's value is told before the secret beside it",
        CHECK,
        "if secrets.is_public() { &kept } else { &secrets };",
        "if true { &kept } else { &secrets };",
    ),
    (
        "what the host reads of the session is nobody's",
        CHECK,
        "match unsaid && the_host_reads_the_session(decl) {",
        "match unsaid && false && the_host_reads_the_session(decl) {",
    ),
    (
        "what the host answers of whom it is given is the session's",
        CHECK,
        "let unsaid = sig.label.is_public() && given.is_none();",
        "let unsaid = sig.label.is_public();",
    ),
    (
        "all that the host answers is the session's",
        CHECK,
        'decl.body.is_none() && row.any(|e| e.path == "session.read")',
        "decl.body.is_none() && row.next().is_some()",
    ),
    (
        "a secret is told to be kept apart",
        CHECK,
        "    let repair = match label.holds_a_secret() {\n        true => format!(\"keep in",
        "    let repair = match false && label.holds_a_secret() {\n        true => format!(\"keep in",
    ),
]


def run():
    """(ran, passed, failed), up to the first suite that fails: a failure is
    one at an `assert` of the tests', and anything else is no run."""
    passed = 0
    for suite, tests in SUITES:
        command = ["cargo", "test", "--locked", "-p", "pw-core", "--test", suite]
        r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        result = cargo_assertion_results.validate(
            r.returncode, r.stdout + r.stderr, root=ROOT, sources=[tests]
        )
        passed += result.passed
        if not result.valid or result.failed:
            return result.valid, passed, result.failed
    return True, passed, 0


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    ran, passed, failed = run()
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
    if not ran or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, target, anchor, replacement in MUTANTS:
        original = target.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE")
            survivors += 1
            continue
        try:
            target.write_text(original.replace(anchor, replacement, 1))
            ran, passed, failed = run()
        finally:
            target.write_text(original)
        if not ran:
            # Nothing was shown: it did not build, or failed elsewhere.
            verdict = "INVALID"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
