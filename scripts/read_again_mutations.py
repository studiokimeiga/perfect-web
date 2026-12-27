#!/usr/bin/env python3
"""Mutation controls for ADR-0443: a page read again stands where it was.

Each mutant undoes one part of how a page takes its own document: whose
document it takes, and when; what it leaves alone; how a list's rows and a
block's arms are told apart; and what it goes on as.

Each must fail `e2e/read-again.spec.mjs` or `e2e/stream.spec.mjs` in
Chromium, against the staged build: run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first. The host's,
the mark, the keys it reads a page at, and what it says of one it could not
read, must fail the server's `src/tests/page_mark.rs`, at an `assert`.

Run from the repository root; `just e14-read-again` records the output. The
source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import shutil
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
SPIKE = ROOT / "spikes/own-renderer"
MAIN = SPIKE / "server/src/main.rs"
HOST_TESTS = SPIKE / "server/src/tests/page_mark.rs"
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
        "  if (next?.doc && goesOnAs(next)) reloading = false;\n",
        "  if (false) reloading = false;\n",
    ),
    (
        "another's document is taken",
        RUNTIME,
        "  return its.mark === parts.mark ? { doc, its, keys } : null;\n",
        "  return { doc, its, keys };\n",
    ),
    (
        "a document from another address is taken",
        RUNTIME,
        "response.ok && !response.redirected;",
        "response.ok;",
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
        "  if (mark === null) return NOT_THERE;\n",
        "  if (mark === null) return null;\n",
    ),
    (
        "a page its host could not read is loaded at once",
        RUNTIME,
        "  return mark === parts.mark ? REFUSED : null;\n",
        "  return null;\n",
    ),
    (
        "a page its host cannot read is asked for without end",
        RUNTIME,
        "  return next === REFUSED && refused < 4 ? ",
        "  return next === REFUSED ? ",
    ),
    (
        "a host's refusal is counted with a proxy's",
        RUNTIME,
        "  if (next === NOT_THERE) return { times: times + 1, refused };\n",
        "  if (next === NOT_THERE) return { times: times + 1, refused: refused + 1 };\n",
    ),
    (
        "a page its host cannot read for another reader is waited for",
        RUNTIME,
        "  return mark === parts.mark ? REFUSED : null;\n",
        "  return REFUSED;\n",
    ),
    (
        "a document cut short is the page's",
        RUNTIME,
        '(text.includes("</html>") ? text : REFUSED)',
        "text",
    ),
    (
        "a document that is never whole is waited for",
        RUNTIME,
        '(text.includes("</html>") ? text : REFUSED)',
        '(text.includes("</html>") ? text : NOT_THERE)',
    ),
    (
        "a document with a proxy's words after it is cut short",
        RUNTIME,
        'text.includes("</html>")',
        'text.trimEnd().endsWith("</html>")',
    ),
    (
        "a proxy's word of its own form is a keyed read's answer",
        RUNTIME,
        "(r) => (r.status < 500 ? r.json() : Promise.reject(new Error(r.status)))",
        "(r) => r.json()",
    ),
    (
        "a document read at its first keys is taken for the page's",
        RUNTIME,
        "its.at?.includes(binding) && JSON.stringify(keys[binding])",
        "JSON.stringify(keys[binding])",
    ),
    (
        "a document does not say which keys it was read at",
        MAIN,
        '            manifest["at"] = serde_json::json!(at);\n',
        "",
    ),
    (
        "a document that cannot be read ends it",
        RUNTIME,
        "await documentNow().catch(() => null)",
        "await documentNow()",
    ),
    (
        "a document from before a press is taken",
        RUNTIME,
        "  if (isPast(sent)) recoverNow(count);\n  else if",
        "  if",
    ),
    (
        "a press that was answered meanwhile is not counted",
        RUNTIME,
        "commandsSent !== sent || pressing.size > 0",
        "pressing.size > 0",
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
        '  else if (!ours.has(at.split("@")[0])) takeRange(',
        "  else takeRange(",
    ),
    (
        "a view a signal decides is looked for by its instance",
        RUNTIME,
        'ours.has(at.split("@")[0])',
        "ours.has(at)",
    ),
    (
        "an attribute a signal decides is taken",
        RUNTIME,
        "takeAttributes(place.node, fresh.get(at).node, ours);",
        "takeAttributes(place.node, fresh.get(at).node);",
    ),
    (
        "an attribute the host decides is not taken",
        RUNTIME,
        "  if (place.node) takeAttributes(place.node, fresh.get(at).node, ours);\n",
        "  if (place.node) return;\n",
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
        "a text's box is the size its template gives it",
        RUNTIME,
        ' || (name === "style" && el.nodeName === "TEXTAREA")',
        "",
    ),
    (
        "a box its reader ticked is set again",
        RUNTIME,
        "  if (el.getAttribute(name) !== value && !isToldBy",
        "  if (!isToldBy",
    ),
    (
        "what a press was told is a change to its block",
        RUNTIME,
        '    if (n.className !== "pw-refusal") items.push(item);\n',
        "    items.push(item);\n",
    ),
    (
        "a control forgets what it was told",
        RUNTIME,
        'name === "aria-describedby" && Boolean(el.dataset.pwHandlerError)',
        "false",
    ),
    (
        "what a noscript holds is a change to its block",
        RUNTIME,
        ' && node.nodeName !== "NOSCRIPT"',
        "",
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
        "  for (const row of olds.filter(({ id }) => !keys.has(id))) takeAway(between(row.start, row.end));\n",
        "",
    ),
    (
        "a new row is not put in",
        RUNTIME,
        "    at.before(...between(row.start, row.end));\n    return at;\n",
        "    return at;\n",
    ),
    (
        "a row stays where it was",
        RUNTIME,
        "  if (next === at) moveNodes(at.parentNode, between(old.start, old.end), at);\n",
        "",
    ),
    (
        "a kept row keeps what it showed",
        RUNTIME,
        "  takeRange(old, row);\n  return next;\n",
        "  return next;\n",
    ),
    (
        "a region that came after the body is not in its place",
        RUNTIME,
        "    fillStreams(next.doc, fresh);\n",
        "",
    ),
    (
        "the title is the first document's",
        RUNTIME,
        "    document.title = next.doc.title;\n",
        "",
    ),
    (
        "a press names the first document",
        RUNTIME,
        "  documentCursor = cursor = its.cursor;\n",
        "  cursor = its.cursor;\n",
    ),
    (
        "what was asked of its reader is what the first document held",
        RUNTIME,
        "  parts.holds = its.holds;\n",
        "",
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
        "  blockRows.clear();\n  buildIndex();\n  bindEvents();\n",
        "  blockRows.clear();\n  buildIndex();\n",
    ),
    (
        "a page does not say which keys it is at",
        RUNTIME,
        'const headers = { accept: "text/html", "pw-keys": encodeURIComponent(JSON.stringify(keys)) };',
        'const headers = { accept: "text/html" };',
    ),
    (
        "a key is said as it is",
        RUNTIME,
        "encodeURIComponent(JSON.stringify(keys))",
        "JSON.stringify(keys)",
    ),
    (
        "a key its reader went on to is not asked for",
        RUNTIME,
        "  if (read.current !== key) ask(binding, read, read.current);\n",
        "",
    ),
    (
        "a keyed read in flight is waited for",
        RUNTIME,
        "  read.inflight?.abort();\n  busy(binding, false);\n",
        "  busy(binding, false);\n",
    ),
    (
        "what the document answered is waited for",
        RUNTIME,
        "  read.inflight?.abort();\n  busy(binding, false);\n",
        "  read.inflight?.abort();\n",
    ),
    (
        "a read that got no answer is over",
        RUNTIME,
        "      return controller.signal.aborted;\n",
        "      return true;\n",
    ),
    (
        "a read let go of is asked again",
        RUNTIME,
        "read.inflight === controller && !controller.signal.aborted",
        "read.inflight === controller",
    ),
    (
        "a read another replaced is asked again",
        RUNTIME,
        "read.inflight === controller && !controller.signal.aborted",
        "!controller.signal.aborted",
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
        "  REPORT: log.push(`read again where it stands, as document ${cursor}`);\n"
        "  if (parts.listens !== false) subscribe();\n",
        "  subscribe();\n",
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
    (
        "a page that its proxy refuses for now is loaded",
        RUNTIME,
        "  if (![429, 502, 503, 504].includes(response.status)) return null;\n",
        "  if (![502, 503, 504].includes(response.status)) return null;\n",
    ),
    (
        "a page is read at its first keys",
        MAIN,
        "                .insert(doc.clone(), Keyed::at(keys));\n",
        "                .insert(doc.clone(), Keyed::at(AtKeys::new()));\n",
    ),
    (
        "what a page is told next is for its first keys",
        MAIN,
        "            .entry(doc.clone())\n            .or_default();\n",
        "            .insert(doc.clone(), Keyed::default());\n",
    ),
    (
        "a key is taken for a binding of any name",
        MAIN,
        'bindings.any(|b| b["binding"] == *binding && is_a_key_of(b, key))',
        "bindings.any(|b| is_a_key_of(b, key))",
    ),
    (
        "a key is taken whatever it holds",
        MAIN,
        'bindings.any(|b| b["binding"] == *binding && is_a_key_of(b, key))',
        'bindings.any(|b| b["binding"] == *binding)',
    ),
    (
        "a key that names other signals is a binding's",
        MAIN,
        "        && key.keys().map(String::as_str).eq(signals)\n",
        "",
    ),
    (
        "a value no key holds is one",
        MAIN,
        "        && key.values().all(|v| key_val(v).is_some())\n",
        "",
    ),
    (
        "a page that could not be read does not say whose it is",
        MAIN,
        "{}pw-mark: {mark}\\r\\n\"",
        "{}pw-made: {mark}\\r\\n\"",
    ),
    (
        "a document that was not sent is kept",
        MAIN,
        '                self.keyed.lock().expect("keyed").remove(&doc);\n            }\n            served\n',
        "            }\n            served\n",
    ),
]

SPEC = ["pnpm", "exec", "playwright", "test", "e2e/read-again.spec.mjs", "e2e/stream.spec.mjs", "--reporter=line", "--project", "chromium",
        # One that fails is enough to know.
        "--max-failures=1"]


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


def run_host():
    """(ran, passed, failed) of the host's tests: a failure is one at an
    `assert` of theirs, and anything else is no run."""
    command = ["cargo", "test", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "--", "tests::page_mark"]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(r.returncode, r.stdout + r.stderr, root=ROOT, sources=[HOST_TESTS])
    return result.valid, result.passed, result.failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    if not STAGED.exists():
        print("FAIL: no staged build; run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh`")
        return 1
    for run in (run_browser, run_host):
        ran, passed, failed = run()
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
            ran, passed, failed = run_host() if path == MAIN else run_browser()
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
