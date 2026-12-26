#!/usr/bin/env python3
"""Mutation controls for ADR-0448: what the browser drew after a press is the
server's after.

Each mutant undoes one part of how a page keeps what is typed in what it drew
itself: a row a press added, one it changed, a block, and a block's list. Each
must fail `e2e/redrawn.spec.mjs` or `e2e/resource-path.spec.mjs` in Chromium,
against the staged build: run
`BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first.

Run from the repository root; `just e14-redrawn` records the output. The
source is restored after every mutant, whatever happens.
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
    (
        "a row a press added is taken away before a batch",
        RUNTIME,
        "(row) => (!passing && !row.own) || isWanted(row), passOn);\n",
        "isWanted, passOn);\n",
    ),
    (
        "the server's row is put in place of the one a press added",
        RUNTIME,
        "  takeAway(between(fresh.start, fresh.end));\n  return true;\n",
        "  takeAway(between(ours.start, ours.end));\n  return true;\n",
    ),
    (
        "the server's row is shown beside the one a press added",
        RUNTIME,
        "theirs.key === row.key && becomes(region.part, row.token, theirs.token)",
        "false",
    ),
    (
        "the row a press added keeps the address the browser gave it",
        RUNTIME,
        "  [ours.start.data, ours.end.data] = [fresh.start.data, fresh.end.data];\n",
        "",
    ),
    (
        "the row a press added goes on showing the press",
        RUNTIME,
        "  takeRange(ours, fresh);\n  [ours",
        "  [ours",
    ),
    (
        "a row a press added is known by its key alone",
        RUNTIME,
        "row.by === by && (row.over === over || renderer.same(row.shown, item));\n",
        "row.over === over || renderer.same(row.shown, item);\n",
    ),
    (
        "two rows of a press are known by their keys as the page's value changes",
        RUNTIME,
        "row.by === by && (row.over === over || renderer.same(row.shown, item));\n",
        "row.by === by;\n",
    ),
    (
        "a row of a press is the same with one press fewer under it",
        RUNTIME,
        "over: `${steps[0].version}-${at}` };\n",
        "over: steps[0].version };\n",
    ),
    (
        "focus goes on to another row from one that a press added",
        RUNTIME,
        "passFocus(row.detached, region.part, !row.own);\n",
        "passFocus(row.detached, region.part);\n",
    ),
    (
        "focus goes on to another row from one drawn anew at its key",
        RUNTIME,
        "passFocus(row.detached, region.part, !row.own);\n",
        "passFocus(row.detached, region.part, !row.own && !wanted.has(row.key));\n",
    ),
    (
        "focus goes on to another row from one that is not drawn again",
        RUNTIME,
        "passFocus(row.detached, region.part, !row.own);\n",
        "passFocus(row.detached, region.part, !row.own && wanted.has(row.key));\n",
    ),
    (
        "focus goes from a field to another row's",
        RUNTIME,
        "!isAdded && !active.matches(FIELDS) && ",
        "!isAdded && ",
    ),
    (
        "focus is not given back after a batch",
        RUNTIME,
        "    reapplySpeculations().then(() => refocus(focused));\n",
        "    reapplySpeculations();\n",
    ),
    (
        "focus goes back to a control by the key of a row a press added",
        RUNTIME,
        "key: row.own && row.key, ",
        "key: row.key, ",
    ),
    (
        "as many rows as the page does not hold are told apart by their places",
        RUNTIME,
        "    if (tokens.length !== items.length) {\n",
        "    if (false) {\n",
    ),
    (
        "a block that says something else is taken for the page's value",
        RUNTIME,
        "html === undefined ? isShown(part, ours) : ",
        "html === undefined ? true : ",
    ),
    (
        "a row a press added to a block is at the address its key makes",
        RUNTIME,
        "by === undefined ? name : `${name}___${over}-${by}`;\n",
        "name;\n",
    ),
    (
        "a row a press added to a block is another press's, once that has its key",
        RUNTIME,
        "by === undefined ? name : `${name}___${over}-${by}`;\n",
        "by === undefined ? name : `${name}___${over}`;\n",
    ),
    (
        "a row a press added to a block is the same over another value",
        RUNTIME,
        "by === undefined ? name : `${name}___${over}-${by}`;\n",
        "by === undefined ? name : `${name}___${by}`;\n",
    ),
    (
        "the server's row is not known for the one a press added to a block",
        RUNTIME,
        '.get(name.split("___")[0]) ?? name;\n',
        ".get(name) ?? name;\n",
    ),
    (
        "a view's own address is not among its block's",
        RUNTIME,
        "  for (let n = start; n; n = n === end",
        "  for (let n = all.nextNode(); n; n = n === end",
    ),
    (
        "a row that is not there is looked for",
        RUNTIME,
        ".filter((row) => rowNodes(region.part, row.token).length > 0);\n    addedRows",
        ";\n    addedRows",
    ),
    (
        "a row drawn again is another",
        RUNTIME,
        "    takeRange(itemAt(instanceRange(region.part, row.token).start), itemAt(parseInstance(html)[0]));\n",
        "    const { start, end } = instanceRange(region.part, row.token);\n"
        "    takeAway(between(start, end).slice(1, -1));\n"
        "    end.before(...parseInstance(html).slice(1, -1));\n",
    ),
    (
        "a block drawn again is another",
        RUNTIME,
        "  if (old.id === fresh.id) takeRange(old, fresh);\n  else {\n    old.end",
        "  {\n    old.end",
    ),
    (
        "a range that is another's is read into the one before",
        RUNTIME,
        "  if (old.id === fresh.id) takeRange(old, fresh);\n  else {\n",
        "  takeRange(old, fresh);\n  if (false) {\n",
    ),
    (
        "a row a change puts in again is another",
        RUNTIME,
        "    if (removal) removal.again = op.again = again;\n",
        "",
    ),
    (
        "a row a change puts in again stays in its place",
        RUNTIME,
        "itemAt(nodes[0]), anchor);\n",
        "itemAt(nodes[0]), instanceRange(scope, op.again).start);\n",
    ),
    (
        "a row in a block is at the address the browser gives it",
        RUNTIME,
        "(name) => blockRows.get(part).get(name) ?? added(name));\n",
        "added);\n",
    ),
    (
        "a row a press added to a block keeps the address the browser gave it",
        RUNTIME,
        "    mark.data = side + ",
        "    void side + ",
    ),
    (
        "a block's rows are not known at the page's first press",
        RUNTIME,
        "      if (!blockRows.has(region.part)) learnRows(region.part);\n",
        "",
    ),
    (
        "a block's rows are told apart by a value that is not theirs",
        RUNTIME,
        "  const isSame = html === undefined ? isShown(part, ours) : html.replace(ROW_NAMES, \"\") === ours.replace(ROW_NAMES, \"\");\n",
        "  const isSame = true;\n",
    ),
    (
        "a change before the page's first press leaves its rows unknown",
        RUNTIME,
        "  if (!speculationLoaded) return;\n  learnRows(part);\n",
        "  learnRows(part);\n",
    ),
    (
        "a page read again knows its rows by the document before",
        RUNTIME,
        "  shownBlocks.clear();\n  blockRows.clear();\n",
        "  shownBlocks.clear();\n",
    ),
    (
        "a change is applied before the value it was rendered from is held",
        RUNTIME,
        "[...frames.filter(isHeld), ...frames.filter((f) => !isHeld(f))]",
        "frames",
    ),
]


def run():
    """(ran, passed, failed) of the browser's tests, against what is staged."""
    shutil.copyfile(RUNTIME, STAGED)
    command = ["pnpm", "exec", "playwright", "test", "e2e/redrawn.spec.mjs", "e2e/resource-path.spec.mjs",
               "--reporter=line", "--project", "chromium", "--max-failures=1"]
    r = subprocess.run(command, cwd=SPIKE, capture_output=True, text=True)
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
    ran, passed, failed = run()
    print(f"baseline: {passed} passed, {failed} failed")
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
