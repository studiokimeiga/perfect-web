#!/usr/bin/env python3
"""Mutation controls for ADR-0444: a page read again to recover, and told to
again at once, waits.

Each mutant undoes one part: the wait, its doubling, its bound, the half of
it that is chance, how long a document goes on before it counts as recovered,
what the entry holds, and what a waiting page does: hears its host still,
asks one that has nothing for it less and less, lets a press end, and is let
go where the reader leaves it.

Each must fail `e2e/reload-paced.spec.mjs` in Chromium, against the staged
build: run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first.

Run from the repository root; `just e14-reload-paced` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SPIKE = ROOT / "spikes/own-renderer"
RUNTIME = SPIKE / "public/pw-runtime.mjs"
STAGED = SPIKE / "dist/pw-runtime.mjs"

# (what, file, anchor, replacement)
MUTANTS = [
    ("no reload waits", RUNTIME, "  if (times === 0) recoverNow(times);\n", "  if (times >= 0) recoverNow(times);\n"),
    (
        "the first reload waits",
        RUNTIME,
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 0;\n",
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 1;\n",
    ),
    (
        "each waits as long as the last",
        RUNTIME,
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 0;\n",
        "  return Math.abs(Date.now() - at) < 10_000 ? 1 : 0;\n",
    ),
    (
        "a page that went on is told from none",
        RUNTIME,
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 0;\n",
        "  return at ? before + 1 : 0;\n",
    ),
    ("a wait has no bound", RUNTIME, "Math.min(60_000, 500 * 2 ** times)", "(500 * 2 ** times)"),
    ("nothing of a wait is chance", RUNTIME, "* (1 + Math.random())) / 2, times);\n", "* 1) / 2, times);\n"),
    (
        "the entry does not hold how often",
        RUNTIME,
        "    history.replaceState({ ...history.state, again: [Date.now(), times] }, \"\");\n",
        "",
    ),
    (
        "a page that waits hears no more",
        RUNTIME,
        "      if (toldToReload) throw new Error(\"told to read the page again\");\n",
        "      if (reloading) return;\n",
    ),
    (
        "a host with nothing for the page is asked as fast as it answers",
        RUNTIME,
        "      if (toldToReload) throw new Error(\"told to read the page again\");\n",
        "",
    ),
    (
        "a page the reader is leaving is read again",
        RUNTIME,
        "  return navigating || window.__pwUnloading;\n",
        "  return window.__pwUnloading;\n",
    ),
    (
        "a page the browser unloads is read again",
        RUNTIME,
        "  return navigating || window.__pwUnloading;\n",
        "  return navigating;\n",
    ),
    (
        "a reload that cannot be made is not tried again",
        RUNTIME,
        "    setTimeout(recoverNow, 1000, times);\n    return;\n",
        "    return;\n",
    ),
    (
        "a host told of once is asked slowly for good",
        RUNTIME,
        "      toldToReload = false;\n",
        "",
    ),
    (
        "a page shown again has two subscriptions",
        RUNTIME,
        "      if (leaving || life.signal.aborted || mine !== subscription) return;\n",
        "      if (leaving || life.signal.aborted) return;\n",
    ),
    (
        "a press made since is cut off",
        RUNTIME,
        "  while (pressing.size > 0) await Promise.allSettled([...pressing]);\n",
        "  if (pressing.size > 0) await Promise.allSettled([...pressing]);\n",
    ),
    (
        "a press under way is cut off",
        RUNTIME,
        "  while (pressing.size > 0) await Promise.allSettled([...pressing]);\n",
        "",
    ),
    (
        "what else the entry holds is lost",
        RUNTIME,
        "    history.replaceState({ ...history.state, again: [Date.now(), times] }, \"\");\n",
        "    history.replaceState({ again: [Date.now(), times] }, \"\");\n",
    ),
    (
        "a page has recovered as soon as it is shown",
        RUNTIME,
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 0;\n",
        "  return Math.abs(Date.now() - at) < 1 ? before + 1 : 0;\n",
    ),
    (
        "a clock set back is a reload just made",
        RUNTIME,
        "  return Math.abs(Date.now() - at) < 10_000 ? before + 1 : 0;\n",
        "  return Date.now() - at < 10_000 ? before + 1 : 0;\n",
    ),
    (
        "a second reason waits again",
        RUNTIME,
        "function recover() {\n  if (reloading) return;\n",
        "function recover() {\n",
    ),
]

SPEC = ["pnpm", "exec", "playwright", "test", "e2e/reload-paced.spec.mjs", "--reporter=line", "--project", "chromium"]


def run_browser():
    """(ran, passed, failed) of the spec, against the staged runtime."""
    shutil.copyfile(RUNTIME, STAGED)
    r = subprocess.run(SPEC, cwd=SPIKE, capture_output=True, text=True)
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", r.stdout + r.stderr)
    passed = re.search(r"^\s+(\d+) passed", out, re.M)
    failed = re.search(r"^\s+(\d+) failed", out, re.M)
    if passed is None and failed is None:
        return False, 0, 0
    return True, int(passed.group(1)) if passed else 0, int(failed.group(1)) if failed else 0


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    if not STAGED.exists():
        print("FAIL: no staged build; run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh`")
        return 1
    ran, passed, failed = run_browser()
    print(f"baseline: {passed} passed, {failed} failed")
    if not ran or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            ran, passed, failed = run_browser()
        finally:
            path.write_text(original)
            shutil.copyfile(RUNTIME, STAGED)
        if not ran:
            # Nothing ran, so nothing was shown.
            verdict = "NO TEST RAN"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
