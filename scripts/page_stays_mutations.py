#!/usr/bin/env python3
"""Mutation controls for ADR-0445: a page that was to be left, and was not, is
a page still.

Each mutant undoes one part: what of a link's answers is known for no page and
not read, all that a page which goes on takes back, that one which owes its
reader an order's page goes there and takes no second order, which of two
choices is the one shown, and that it is read again to recover without
stopping a load.

Each must fail `e2e/page-stays.spec.mjs` in the engine it names, against the
staged build: run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first.

Run from the repository root; `just e14-page-stays` records the output.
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

# (what, engine, file, anchor, replacement)
MUTANTS = [
    (
        "that the page owed is asked for is known by `beforeunload` alone",
        "webkit",
        RUNTIME,
        "  asksForOwed = loadsOwed = url === owed;\n"
        "  window.__pwUnloading = performance.now();\n",
        "  asksForOwed = url === owed;\n",
    ),
    (
        "one that is owed no more is gone to",
        "chromium",
        RUNTIME,
        "  if (owed && !life.signal.aborted) loadOwedAfter(after);\n",
        "  if (!life.signal.aborted) loadOwedAfter(after);\n",
    ),
    (
        "the page owed comes while a link's is read",
        "chromium",
        RUNTIME,
        "  clearTimeout(owing);\n  if (chosen) window.__pwUnloading = 0;\n",
        "  if (chosen) window.__pwUnloading = 0;\n",
    ),
    (
        "a press that the page's leaving cut off is waited for, for good",
        "webkit",
        RUNTIME,
        "      response = await unlessLate(unheard.signal, asked);\n",
        "      response = await asked;\n",
    ),
    (
        "no answer at all is taken for a page",
        "chromium",
        RUNTIME,
        "    if (isNothing(response)) return goOn();\n",
        "",
    ),
    (
        "what may be no page is read, and loaded as one is",
        "chromium",
        RUNTIME,
        "    if (chosen && !isPage(response)) return giveToBrowser(url, how, false);\n",
        "",
    ),
    (
        "what may be a page is taken for a file to keep",
        "chromium",
        RUNTIME,
        "!isPage(response)) return giveToBrowser(url, how, false);\n",
        "!isPage(response)) return giveToBrowser(url, how, true);\n",
    ),
    (
        "what is no page by its type is one",
        "chromium",
        RUNTIME,
        "const isPage = ({ headers }) => /^text\\/html/i.test(headers.get(\"content-type\"));\n",
        "const isPage = () => true;\n",
    ),
    (
        "a file to keep may be a page",
        "chromium",
        RUNTIME,
        "    if (isKept(response)) return giveToBrowser(url, how, true);\n",
        "",
    ),
    (
        "one to keep is known by one word alone",
        "chromium",
        RUNTIME,
        "!/^\\s*(inline|;|$)/i.test(headers.get(\"content-disposition\") ?? \"\");\n",
        "/^\\s*attachment/i.test(headers.get(\"content-disposition\") ?? \"\");\n",
    ),
    (
        "a press that went to no page goes there again",
        "chromium",
        RUNTIME,
        "  if (isNothing(response) || isKept(response)) owed = null;\n"
        "  else if (",
        "  if (",
    ),
    (
        "the page is held where the browser has what its link names",
        "chromium",
        RUNTIME,
        "  else location.assign(url);\n"
        "  goOn();\n",
        "  else location.assign(url);\n",
    ),
    (
        "one that a known file leaves here loads its next page whole",
        "chromium",
        RUNTIME,
        "  window.__pwStays = stays && !owed;\n",
        "  window.__pwStays = false;\n",
    ),
    (
        "a page owed stops the file its reader asked for",
        "chromium",
        RUNTIME,
        "  window.__pwStays = stays && !owed;\n",
        "  window.__pwStays = stays;\n",
    ),
    (
        "an address gone back to is not loaded",
        "chromium",
        RUNTIME,
        "  if (how === \"pop\") location.reload();\n"
        "  else location.assign(url);\n",
        "  location.assign(url);\n",
    ),
    (
        "one that stays takes no press",
        "chromium",
        RUNTIME,
        "  if (owed) return loadOwed();\n"
        "  navigating = false;\n",
        "  if (owed) return loadOwed();\n",
    ),
    (
        "one that stays says it is on its way",
        "chromium",
        RUNTIME,
        "  navigating = false;\n"
        "  delete document.documentElement.dataset.pwNavigating;\n"
        "  document",
        "  navigating = false;\n"
        "  document",
    ),
    (
        "one that stays does not say it is ready",
        "chromium",
        RUNTIME,
        "  document.documentElement.dataset.pwReady = \"1\";\n"
        "  if (parts.listens !== false) subscribe();\n",
        "  if (parts.listens !== false) subscribe();\n",
    ),
    (
        "what one is told on its way out is lost to it",
        "chromium",
        RUNTIME,
        "  document.documentElement.dataset.pwReady = \"1\";\n"
        "  if (parts.listens !== false) subscribe();\n",
        "  document.documentElement.dataset.pwReady = \"1\";\n",
    ),
    (
        "one that owes an order's page is let go",
        "chromium",
        RUNTIME,
        "  if (owed) return loadOwed();\n",
        "",
    ),
    (
        "a handler's page is not owed",
        "chromium",
        RUNTIME,
        "  else owe(url);\n",
        "",
    ),
    (
        "one that a press is to go to as a link is followed is not owed",
        "chromium",
        RUNTIME,
        "    if (!owed) owe(url);\n",
        "",
    ),
    (
        "a page is let go while the one it owes is on its way",
        "chromium",
        RUNTIME,
        "(owed && loadsOwed ? owedFor : 60_000);\n",
        "60_000;\n",
    ),
    (
        "one that is owed no more is waited for, for good",
        "chromium",
        RUNTIME,
        "(owed && loadsOwed ? owedFor",
        "(loadsOwed ? owedFor",
    ),
    (
        "one that is sure to come is waited for as one that may not",
        "chromium",
        RUNTIME,
        "  else if (isPage(response)) owedFor = Infinity;\n",
        "",
    ),
    (
        "one that may not come is waited for, for good",
        "chromium",
        RUNTIME,
        "  owedFor = 120_000;\n",
        "  owedFor = Infinity;\n",
    ),
    (
        "one that did not come is asked for again and again",
        "chromium",
        RUNTIME,
        "  else if (loadsOwed) {\n",
        "  else if (false) {\n",
    ),
    (
        "one that did not come is taken for the next one's",
        "chromium",
        RUNTIME,
        "  owed = url;\n"
        "  loadsOwed = false;\n",
        "  owed = url;\n",
    ),
    (
        "one with no layout asks for the page it owes once",
        "chromium",
        RUNTIME,
        "  REPORT: log.push(`navigating to ${url}`);\n"
        "  loadOwed();\n",
        "  REPORT: log.push(`navigating to ${url}`);\n"
        "  leaveFor(url);\n",
    ),
    (
        "the page owed is asked for once",
        "chromium",
        RUNTIME,
        "  if (owed) loadOwed(1000);\n",
        "",
    ),
    (
        "it stops what the browser is loading",
        "chromium",
        RUNTIME,
        "  if (after || isLeft()) owing",
        "  if (after) owing",
    ),
    (
        "a page is taken for one that is left, for good",
        "chromium",
        RUNTIME,
        "performance.now() - window.__pwUnloading < (owed && loadsOwed ? owedFor : 60_000);\n",
        "performance.now() - window.__pwUnloading < Infinity;\n",
    ),
    (
        "a page is taken to have stayed as soon as it is to be left",
        "chromium",
        RUNTIME,
        "performance.now() - window.__pwUnloading < (owed && loadsOwed ? owedFor : 60_000);\n",
        "performance.now() - window.__pwUnloading < 0;\n",
    ),
    (
        "one its reader came back to goes there again",
        "chromium",
        RUNTIME,
        "    owed = null;\n"
        "    clearTimeout(owing);\n",
        "",
    ),
    (
        "a page held for another follows no link",
        "chromium",
        RUNTIME,
        "  if (navigating && !chosen) {\n",
        "  if (navigating && !(chosen && pending)) {\n",
    ),
    (
        "a page is shown in place of one the browser is loading still",
        "chromium",
        RUNTIME,
        "  if (chosen && isLeft()) return giveToBrowser(url, how, false);\n",
        "",
    ),
    (
        "a handler's page is shown while the browser is loading another",
        "chromium",
        RUNTIME,
        "  if (window.__pwUnloading) return goOn();\n",
        "",
    ),
    (
        "one whose reader pressed since is one that is left",
        "chromium",
        RUNTIME,
        "  window.__pwUnloading = 0;\n"
        "  lastActed = el;\n",
        "  lastActed = el;\n",
    ),
    (
        "a page in flight goes on under the browser's own load",
        "chromium",
        RUNTIME,
        "    if (pending && window.__pwUnloading) goOn();\n",
        "",
    ),
    (
        "a place in the page followed as the next one comes gives this one back",
        "chromium",
        RUNTIME,
        "since || goesOn || its.signal.aborted || stays()",
        "goesOn || its.signal.aborted || stays()",
    ),
    (
        "a load that a place in the page ended is not asked for again",
        "webkit",
        RUNTIME,
        "    if (!signal.aborted) again(e);\n",
        "",
    ),
    (
        "one gone back to is left again",
        "webkit",
        RUNTIME,
        "    if (since || isBack(e)) return;\n",
        "    if (since) return;\n",
    ),
    (
        "one whose reader went back in it is let go as its order's page comes",
        "webkit",
        RUNTIME,
        "    if (since || isBack(e)) return;\n",
        "    if (isBack(e)) stays();\n"
        "    if (since || isBack(e)) return;\n",
    ),
    (
        "one its reader came back to is left again",
        "webkit",
        RUNTIME,
        "    watching?.abort();\n"
        "    owed = null;\n",
        "    owed = null;\n",
    ),
    (
        "one shown in place is left for the one before it",
        "webkit",
        RUNTIME,
        "  watching?.abort();\n"
        "  // The later choice",
        "  // The later choice",
    ),
    (
        "a page that stayed is not read again until its load has had a minute",
        "chromium",
        RUNTIME,
        "pressing.size > 0 || navigating;\n",
        "pressing.size > 0 || navigating || isLeft();\n",
    ),
    (
        "that it was read again in place is written where that stops a load",
        "chromium",
        RUNTIME,
        "  again = [Date.now(), times];\n",
        "  again = [Date.now(), times];\n"
        "  keepTimes();\n",
    ),
    (
        "one that has to be loaded again stops a load",
        "chromium",
        RUNTIME,
        "  if (isLeft()) setTimeout(recoverNow, 5000, { times, refused: 0 });\n"
        "  else {\n    keepTimes();\n",
        "  {\n    keepTimes();\n",
    ),
    (
        "one whose next did not start stops a load",
        "chromium",
        RUNTIME,
        "  if (isLeft()) setTimeout(showAgain, 1000);\n"
        "  else location.reload();\n",
        "  location.reload();\n",
    ),
    (
        "a layout's link is held by a runtime that has ended",
        "chromium",
        RUNTIME,
        "    presses.abort();\n",
        "",
    ),
    (
        "a layout's link is held once the next runtime has bound its own",
        "chromium",
        RUNTIME,
        "  bindEvents();\n  pressesBefore?.abort();\n",
        "  bindEvents();\n",
    ),
    (
        "a layout's link is held where the next runtime did not start",
        "chromium",
        RUNTIME,
        "  document.documentElement.dataset.pwReady = \"failed\";\n  pressesBefore?.abort();\n",
        "  document.documentElement.dataset.pwReady = \"failed\";\n",
    ),
    (
        "a layout's link is let go of before the next runtime is there",
        "chromium",
        RUNTIME,
        "acted(part, event, modifiers, el, e), { signal: presses.signal });\n",
        "acted(part, event, modifiers, el, e), { signal: life.signal });\n",
    ),
    (
        "Firefox is believed that going back stopped the load",
        "firefox",
        RUNTIME,
        "    if (isBack(e)) goesOn ||= signal.aborted && !navigator.userAgentData;\n",
        "",
    ),
    (
        "Chromium is not",
        "chromium",
        RUNTIME,
        "goesOn ||= signal.aborted && !navigator.userAgentData;",
        "goesOn ||= signal.aborted;",
    ),
]

SPEC = ["pnpm", "exec", "playwright", "test", "e2e/page-stays.spec.mjs", "--reporter=line", "--project"]


def run_browser(engine):
    """(ran, passed, failed) of the spec in `engine`, against the staged runtime."""
    shutil.copyfile(RUNTIME, STAGED)
    r = subprocess.run(SPEC + [engine], cwd=SPIKE, capture_output=True, text=True)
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
    for engine in sorted({engine for _, engine, _, _, _ in MUTANTS}):
        ran, passed, failed = run_browser(engine)
        print(f"baseline, {engine}: {passed} passed, {failed} failed")
        if not ran or failed or not passed:
            print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
            mutation_baseline.explain()
            return 1

    survivors = 0
    for what, engine, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            ran, passed, failed = run_browser(engine)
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
