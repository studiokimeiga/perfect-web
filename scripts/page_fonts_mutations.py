#!/usr/bin/env python3
"""Mutation controls for ADR-0466: a page may load a font its own build ships.

Each mutant undoes one part: the build's files read, what of them is a font,
the policy told, what it allows and where it is said. Each must fail the
host's `csp::` or `tests::page_policy::`, at an `assert`. That a browser uses
the font, and refuses one the policy does not name, is
`e2e/lettering.spec.mjs`'s, which holds its own control.

Run from the repository root; `just e14-page-fonts` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
HOST = ROOT / "spikes/own-renderer/server/src"
SERVER = HOST / "main.rs"
CSP = HOST / "csp.rs"
TESTS = [CSP, HOST / "tests/page_policy.rs"]

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "the build's files are not read for a font",
        SERVER,
        "        needs.fonts = ships_a_font(&dist);\n",
        "",
    ),
    (
        "every build is taken to ship one",
        SERVER,
        "        needs.fonts = ships_a_font(&dist);\n",
        "        needs.fonts = true;\n",
    ),
    (
        "any file a browser is sent is a font",
        SERVER,
        "        .any(|entry| type_of(&entry.path()).is_some_and(|mime| mime.starts_with(\"font/\")))\n",
        "        .any(|entry| type_of(&entry.path()).is_some())\n",
    ),
    (
        "a `.woff` is no font",
        SERVER,
        "        .any(|entry| type_of(&entry.path()).is_some_and(|mime| mime.starts_with(\"font/\")))\n",
        "        .any(|entry| type_of(&entry.path()) == Some(\"font/woff2\"))\n",
    ),
    (
        "a `.woff2` is no font",
        SERVER,
        "        .any(|entry| type_of(&entry.path()).is_some_and(|mime| mime.starts_with(\"font/\")))\n",
        "        .any(|entry| type_of(&entry.path()) == Some(\"font/woff\"))\n",
    ),
    (
        "the policy names a font's source for every build",
        CSP,
        "    if needs.fonts {\n",
        "    if true || needs.fonts {\n",
    ),
    (
        "the policy never names one",
        CSP,
        "    if needs.fonts {\n",
        "    if false && needs.fonts {\n",
    ),
    (
        "a font from anywhere is allowed",
        CSP,
        "        directives.push(\"font-src 'self'\".to_string());\n",
        "        directives.push(\"font-src *\".to_string());\n",
    ),
    (
        "one written out as `data:` is allowed",
        CSP,
        "        directives.push(\"font-src 'self'\".to_string());\n",
        "        directives.push(\"font-src 'self' data:\".to_string());\n",
    ),
    (
        "a build's `data:` images allow its fonts",
        CSP,
        "    if needs.fonts {\n",
        "    if needs.fonts || needs.data_images {\n",
    ),
    (
        "an answer that runs nothing may load a font",
        CSP,
        "pub(crate) const BARE: &str = \"default-src 'none'; img-src 'self'; style-src 'self'; \\\n",
        "pub(crate) const BARE: &str = \"default-src 'none'; font-src 'self'; img-src 'self'; style-src 'self'; \\\n",
    ),
]


def run():
    """(ran, passed, failed): a failure is one at an `assert` of the tests',
    and anything else is no run."""
    command = ["cargo", "test", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server",
               "--", "csp::", "tests::page_policy::"]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(r.returncode, r.stdout + r.stderr, root=ROOT, sources=TESTS)
    return result.valid, result.passed, result.failed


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
