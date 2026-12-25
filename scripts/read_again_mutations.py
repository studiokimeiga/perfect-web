#!/usr/bin/env python3
"""Mutation controls for ADR-0443: a page read again stands where it was.

Each mutant undoes one part of how a page takes its own document: whose
document it takes, and when; what it leaves alone; how a list's rows and a
block's arms are told apart; and what it goes on as.

Each must fail `e2e/read-again.spec.mjs` or `e2e/stream.spec.mjs` in
Chromium, against the staged build: run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first. The mark is
the host's: `src/tests/page_mark.rs` holds it.

Run from the repository root; `just e14-read-again` records the output. The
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
        "a refused subscription is taken for one that ended",
        RUNTIME,
        "  if (!response.ok) throw new Error(`the subscription was answered ${response.status}`);\n",
        "",
    ),
    (
        "every page is loaded whole",
        RUNTIME,
        "  if (next && goesOnAs(next)) reloading = false;\n",
        "  if (false) reloading = false;\n",
    ),
    (
        "another's document is taken",
        RUNTIME,
        "statedBy(next)?.mark === parts.mark ? next : null",
        "statedBy(next)?.mark ? next : null",
    ),
    (
        "a document from another address is taken",
        RUNTIME,
        "  return !response.redirected && statedBy",
        "  return statedBy",
    ),
    (
        "a page whose host is not there is loaded",
        RUNTIME,
        "  } catch {\n    return NOT_THERE;\n",
        "  } catch {\n    return null;\n",
    ),
    (
        "a proxy's word that the host is not there is a page",
        RUNTIME,
        "  if ([502, 503, 504].includes(response.status)) return NOT_THERE;\n",
        "",
    ),
    (
        "a document from before a press is taken",
        RUNTIME,
        "  if (pressing.size > 0 || navigating || window.__pwUnloading) recoverNow(times);\n  else if",
        "  if",
    ),
    (
        "a page is read again once",
        RUNTIME,
        "goesOnAs(next)) reloading = false;\n",
        "goesOnAs(next)) reloading;\n",
    ),
    (
        "what a signal decides is taken",
        RUNTIME,
        "      else if (!decidedHere.has(at)) takeRange(",
        "      else takeRange(",
    ),
    (
        "an attribute a signal decides is taken",
        RUNTIME,
        "takeAttributes(place.node, fresh.get(at).node, decidedHere);",
        "takeAttributes(place.node, fresh.get(at).node);",
    ),
    (
        "an attribute the host decides is not taken",
        RUNTIME,
        "      if (place.node) takeAttributes(place.node, fresh.get(at).node, decidedHere);\n      else if",
        "      if",
    ),
    (
        "an attribute in a row is not taken",
        RUNTIME,
        "    takeAttributes(item.node, fresh.node);\n",
        "",
    ),
    (
        "a disclosure is shut",
        RUNTIME,
        'new Set(["open", "tabindex",',
        'new Set(["tabindex",',
    ),
    (
        "a box its reader ticked is set again",
        RUNTIME,
        "    if (el.getAttribute(name) !== fresh.getAttribute(name)) setAttribute(",
        "    setAttribute(",
    ),
    (
        "what a press was told is a change to its block",
        RUNTIME,
        '    } else if (n.className !== "pw-refusal") items.push({ node: n });\n',
        "    } else items.push({ node: n });\n",
    ),
    (
        "a control forgets what it was told",
        RUNTIME,
        '  const toldOf = el.dataset.pwHandlerError && "aria-describedby";\n',
        '  const toldOf = "";\n',
    ),
    (
        "another arm of the same shape is this one",
        RUNTIME,
        "markupOf(old) === markupOf(freshes[i]) && ",
        "",
    ),
    (
        "a range that changed is another arm",
        RUNTIME,
        "  else if (alike(olds, freshes)) takeItems(olds, freshes);\n",
        "",
    ),
    (
        "a list that changed is put in again",
        RUNTIME,
        "  if (rows(olds) && rows(freshes)) takeRows(old, olds, freshes);\n  else if",
        "  if",
    ),
    (
        "a row that is gone stays",
        RUNTIME,
        "  for (const row of olds) if (!keys.has(row.id)) takeAway(between(row.start, row.end));\n",
        "",
    ),
    (
        "a new row is not put in",
        RUNTIME,
        "    if (!old) at.before(...between(row.start, row.end));\n    else {",
        "    if (old) {",
    ),
    (
        "a row stays where it was",
        RUNTIME,
        "      else moveNodes(at.parentNode, between(old.start, old.end), at);\n",
        "",
    ),
    (
        "a kept row keeps what it showed",
        RUNTIME,
        "      takeRange(old, row);\n",
        "",
    ),
    (
        "a region that came after the body is not in its place",
        RUNTIME,
        "    fillStreams(next, fresh);\n",
        "",
    ),
    (
        "the title is the first document's",
        RUNTIME,
        "    document.title = next.title;\n    heldAs(",
        "    heldAs(",
    ),
    (
        "a press names the first document",
        RUNTIME,
        "  documentCursor = cursor = its.cursor ?? 0;\n",
        "  cursor = its.cursor ?? 0;\n",
    ),
    (
        "what is speculated on is what the first document held",
        RUNTIME,
        "  holdEntries(its.entries);\n  held.clear();",
        "  held.clear();",
    ),
    (
        "a version the first host gave is held still",
        RUNTIME,
        "  held.clear();\n  known.clear();\n",
        "",
    ),
    (
        "what was last drawn is thought to be shown",
        RUNTIME,
        "  shownLists.clear();\n  shownBlocks.clear();\n",
        "",
    ),
    (
        "what was put in cannot be pressed",
        RUNTIME,
        "  shownBlocks.clear();\n  buildIndex();\n  bindEvents();\n",
        "  shownBlocks.clear();\n  buildIndex();\n",
    ),
    (
        "a keyed read shows its first key's answer",
        RUNTIME,
        "    if (read.current !== keyOf(read, firstValues)) ask(binding, read, read.current);\n",
        "",
    ),
    (
        "a keyed read in flight is waited for",
        RUNTIME,
        "    read.inflight?.abort();\n    if (read.current !==",
        "    if (read.current !==",
    ),
    (
        "the page does not hear as the document it is",
        RUNTIME,
        "as document ${cursor}`);\n  if (parts.listens !== false) subscribe();\n",
        "as document ${cursor}`);\n",
    ),
    (
        "a page that listens for nothing begins to",
        RUNTIME,
        "  if (parts.listens !== false) subscribe();\n}",
        "  subscribe();\n}",
    ),
    (
        "the first document's subscription goes on",
        RUNTIME,
        "async function subscribe() {\n  subscription.abort();\n",
        "async function subscribe() {\n",
    ),
    (
        "a page told to be read is drawn again first",
        RUNTIME,
        '  if (frames[0]?.frame === "recovery") {\n',
        "  if (false) {\n",
    ),
]

SPEC = ["pnpm", "exec", "playwright", "test", "e2e/read-again.spec.mjs", "e2e/stream.spec.mjs", "--reporter=line", "--project", "chromium"]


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
