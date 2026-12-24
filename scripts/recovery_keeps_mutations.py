#!/usr/bin/env python3
"""Mutation controls for ADR-0443: a page read again to recover keeps what its
reader typed.

Each mutant undoes one part:
- what is kept: at each of the three reloads, the text, the reader's place in
  it, the scroll; out of the entry once read;
- whose it is: the browser's comparison, and the server's mark over the
  session, the reader and nothing of the build's;
- what is never written down: a field its page says not to keep, anything on
  a page that can show a password;
- where it goes: the field of the same name and type, given the same first
  value, and not touched since;
- what follows it: each handler that had run for the text, one field after
  another and before any press, and nothing where a handler does more.

A server mutant must fail the server's `reader_mark` tests, and a browser
mutant `e2e/recovery-keeps.spec.mjs` in Chromium, or in Firefox where only
that engine shows it, against the staged build: run
`BUILD_ONLY=1 bash spikes/own-renderer/run.sh` first.

Run from the repository root; `just e14-recovery-keeps` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server/src/main.rs"
SPIKE = ROOT / "spikes/own-renderer"
RUNTIME = SPIKE / "public/pw-runtime.mjs"
STAGED = SPIKE / "dist/pw-runtime.mjs"

# (what, which tests, file, anchor, replacement)
MUTANTS = [
    (
        "a refused change's reload keeps nothing",
        "chromium",
        RUNTIME,
        "          if (!reloading) {\n            reloading = true;\n            showAgain(true);\n",
        "          if (!reloading) {\n            reloading = true;\n            showAgain();\n",
    ),
    (
        "a reload the server asks for keeps nothing",
        "chromium",
        RUNTIME,
        '=== "reload" && !reloading) {\n        reloading = true;\n        showAgain(true);\n',
        '=== "reload" && !reloading) {\n        reloading = true;\n        showAgain();\n',
    ),
    (
        "a refused press's reload keeps nothing",
        "chromium",
        RUNTIME,
        "  if (PW_SERVER && !asks) keepTyped();\n",
        "",
    ),
    (
        "the scroll is not kept",
        "chromium",
        RUNTIME,
        "  if (scrollY === 0) scrollTo(0, scroll);\n",
        "",
    ),
    (
        "a page its reader has scrolled is moved",
        "chromium",
        RUNTIME,
        "  if (scrollY === 0) scrollTo(0, scroll);\n",
        "  scrollTo(0, scroll);\n",
    ),
    (
        "what was kept stays in the entry",
        "chromium",
        RUNTIME,
        "  if (!typed) return null;\n  history.replaceState(rest, \"\");\n",
        "  if (!typed) return null;\n",
    ),
    (
        "any reader is shown it",
        "chromium",
        RUNTIME,
        "  return parts.reader && typed.reader === parts.reader ? typed : { ...typed, fields: [] };\n",
        "  return typed;\n",
    ),
    (
        "a field its page says not to keep is kept",
        "chromium",
        RUNTIME,
        '  return !NOT_KEPT.test(el.getAttribute("autocomplete") ?? "") && ',
        "  return ",
    ),
    (
        "a field of a form that says not to keep it is kept",
        "chromium",
        RUNTIME,
        ' && !NOT_KEPT.test(el.form?.getAttribute("autocomplete") ?? "");\n',
        ";\n",
    ),
    (
        "a control no one types in is kept",
        "chromium",
        RUNTIME,
        "(el.localName === \"input\" && TYPED_IN.test(el.type))",
        "el.localName === \"input\"",
    ),
    (
        "a page with a password field in it keeps what is typed",
        "chromium",
        RUNTIME,
        "  if (!parts.reader || document.querySelector(\"[type=password]\")) return [];\n",
        "  if (!parts.reader) return [];\n",
    ),
    (
        "a document that names no reader keeps text",
        "chromium",
        RUNTIME,
        "  if (!parts.reader || document.querySelector(\"[type=password]\")) return [];\n",
        "  if (document.querySelector(\"[type=password]\")) return [];\n",
    ),
    (
        "text kept for no one is shown to no one's document",
        "chromium",
        RUNTIME,
        "  return parts.reader && typed.reader === parts.reader ?",
        "  return typed.reader === parts.reader ?",
    ),
    (
        "what is typed after the reload began is not kept",
        "chromium",
        RUNTIME,
        "  write();\n  addEventListener(\"input\", write, { signal: life.signal });\n",
        "  write();\n",
    ),
    (
        "an entry it cannot read stops the page",
        "chromium",
        RUNTIME,
        "evenSo(\"what was typed is not shown\", () => putBackTyped(typed));",
        "putBackTyped(typed);",
    ),
    (
        "a field is looked for under its best name alone",
        "chromium",
        RUNTIME,
        "  for (const { css, at } of names) {\n",
        "  for (const { css, at } of names.slice(0, 1)) {\n",
    ),
    (
        "a field of another type is taken for it",
        "chromium",
        RUNTIME,
        "if (!el || el.type !== type || !keepable(el)",
        "if (!el || !keepable(el)",
    ),
    (
        "a value the server changed is written over",
        "chromium",
        RUNTIME,
        " || !keepable(el) || el.defaultValue !== from) continue;\n",
        " || !keepable(el)) continue;\n    if (el.value === el.defaultValue) el.value = from;\n",
    ),
    (
        "what the reader typed in the new page is written over",
        "chromium",
        RUNTIME,
        "    if (el.value !== from && el.value !== text) continue;\n",
        "",
    ),
    (
        "text the browser put back is taken for the reader's",
        "firefox",
        RUNTIME,
        "    if (el.value !== from && el.value !== text) continue;\n",
        "    if (el.value !== from) continue;\n",
    ),
    (
        "the field typed in does not have focus again",
        "chromium",
        RUNTIME,
        "      el.focus({ preventScroll: true });\n      // `email`",
        "      // `email`",
    ),
    (
        "focus is taken from where the reader put it",
        "chromium",
        RUNTIME,
        "    if (caret && document.activeElement === document.body) {\n",
        "    if (caret) {\n",
    ),
    (
        "the reader's place in the text is lost",
        "chromium",
        RUNTIME,
        "      if (caret[0] !== null) el.setSelectionRange(...caret);\n",
        "",
    ),
    (
        "a press does not wait for what the page shows",
        "chromium",
        RUNTIME,
        "  lastPressStarted = (async () => {\n    for (const field of back)",
        "  (async () => {\n    for (const field of back)",
    ),
    (
        "the fields' handlers run at once",
        "chromium",
        RUNTIME,
        "    for (const field of back) await follow(field);\n",
        "    await Promise.all(back.map(follow));\n",
    ),
    (
        "what the reader typed on is taken back",
        "chromium",
        RUNTIME,
        "  const asPutBack = () => el.value === text && !life.signal.aborted;\n",
        "  const asPutBack = () => !life.signal.aborted;\n",
    ),
    (
        "no signal follows the text",
        "chromium",
        RUNTIME,
        "    for (const [name, { value, event }] of sets) setSignal(name, value, { el, event });\n",
        "",
    ),
    (
        "what a handler makes of the text is not shown",
        "chromium",
        RUNTIME,
        "setSignal(name, value, { el, event });\n  } catch",
        "setSignal(name, value, { el, event: \"input\" });\n  } catch",
    ),
    (
        "a field whose handler does more keeps the text",
        "chromium",
        RUNTIME,
        "    if (asPutBack()) el.value = from;\n",
        "",
    ),
    (
        "a handler run as its field is left does not run",
        "chromium",
        RUNTIME,
        "      if (event !== \"input\" && event !== \"change\" && event !== \"blur\") continue;\n",
        "      if (event !== \"input\") continue;\n",
    ),
    (
        "what leaving a field runs is run before it is left",
        "chromium",
        RUNTIME,
        "      if (event === \"blur\" && (typing || at !== el)) continue;\n",
        "      if (event === \"blur\" && at !== el) continue;\n",
    ),
    (
        "a change yet to come is run",
        "chromium",
        RUNTIME,
        "      if (event === \"change\" && typing) throw",
        "      if (false) throw",
    ),
    (
        "a handler around the field is not seen",
        "chromium",
        RUNTIME,
        "  for (let at = el; at; at = at.parentElement) {\n    if (at.dataset.pw === undefined) continue;\n    const template",
        "  for (let at = el; at; at = null) {\n    if (at.dataset.pw === undefined) continue;\n    const template",
    ),
    (
        "a value the device keeps is written by it",
        "chromium",
        RUNTIME,
        "      if (PW_KEPT && deviceHeld.has(to) && !renderer.same(get(to), value)) refuse();\n",
        "",
    ),
    (
        "a signal is set by the name its handler has for it",
        "chromium",
        RUNTIME,
        "      const to = instance(name);\n      // The device",
        "      const to = name;\n      // The device",
    ),
    (
        "a handler that caught its refusal is believed",
        "chromium",
        RUNTIME,
        "  // It may have caught that.\n  if (refused) refuse();\n",
        "",
    ),
    (
        "a handler that sends a command is let",
        "chromium",
        RUNTIME,
        "    command: refuse,\n    navigate: refuse,\n",
        "    command: async () => ({}),\n    navigate: refuse,\n",
    ),
    (
        "a handler that navigates is let",
        "chromium",
        RUNTIME,
        "    command: refuse,\n    navigate: refuse,\n",
        "    command: refuse,\n    navigate: async () => {},\n",
    ),
    (
        "every session has one mark",
        "server",
        SERVER,
        "            &[&reader.partition(session)],\n            session_partition(session),\n",
        '            &[&reader.partition("")],\n            session_partition(""),\n',
    ),
    (
        "a sign-in leaves the mark as it was",
        "server",
        SERVER,
        "            &[&reader.partition(session)],\n            session_partition(session),\n",
        "            &[],\n            session_partition(session),\n",
    ),
    (
        "a page of signals names no reader",
        "server",
        SERVER,
        "        let mark = decided.then(|| reader_mark(session, reader));\n",
        "        let mark = (decided && false).then(|| reader_mark(session, reader));\n",
    ),
    (
        "a page rendered for every reader names one",
        "server",
        SERVER,
        "Partition::Public, None, &[])\n",
        'Partition::Public, Some("a mark"), &[])\n',
    ),
    (
        "a page no reader decides names one where it is rendered for a request",
        "server",
        SERVER,
        "        let mark = decided.then(|| reader_mark(session, reader));\n",
        "        let mark = (decided || true).then(|| reader_mark(session, reader));\n",
    ),
    (
        "a mark is one build's",
        "server",
        SERVER,
        '        manifest["reader"] = serde_json::json!(mark);\n',
        '        manifest["reader"] = serde_json::json!(format!("{mark}{}", manifest["resume"]["build"]));\n',
    ),
    (
        "a page that can show a password names its reader",
        "server",
        SERVER,
        "        && !can_show_a_password(template, templates)\n",
        "        && (true || !can_show_a_password(template, templates))\n",
    ),
    (
        "a password in a block is not seen",
        "server",
        SERVER,
        "            Chunk::Dynamic(part) => part.nested().into_iter().any(walk),\n        })\n    }\n    walk(",
        "            Chunk::Dynamic(_) => false,\n        })\n    }\n    walk(",
    ),
    (
        "a type that is computed is not taken for a password's",
        "server",
        SERVER,
        '            ) => name.eq_ignore_ascii_case("type"),\n',
        '            ) => name.eq_ignore_ascii_case("a type"),\n',
    ),
]

SPEC = ["pnpm", "exec", "playwright", "test", "e2e/recovery-keeps.spec.mjs", "--reporter=line"]


def run_server(_kind):
    """(built, passed, failed) over the server's tests of the mark."""
    r = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pw-dev-server", "reader_mark"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    results = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", r.stdout + r.stderr)
    if not results:
        return False, 0, 0
    return True, sum(int(p) for p, _ in results), sum(int(f) for _, f in results)


def run_browser(engine):
    """(ran, passed, failed) of the browser's spec in `engine`, against the
    staged runtime."""
    shutil.copyfile(RUNTIME, STAGED)
    r = subprocess.run(SPEC + ["--project", engine], cwd=SPIKE, capture_output=True, text=True)
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", r.stdout + r.stderr)
    passed = re.search(r"^\s+(\d+) passed", out, re.M)
    failed = re.search(r"^\s+(\d+) failed", out, re.M)
    if passed is None and failed is None:
        return False, 0, 0
    return True, int(passed.group(1)) if passed else 0, int(failed.group(1)) if failed else 0


RUNS = {"server": run_server, "chromium": run_browser, "firefox": run_browser}


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    if not STAGED.exists():
        print("FAIL: no staged build; run `BUILD_ONLY=1 bash spikes/own-renderer/run.sh`")
        return 1
    for kind in RUNS:
        built, passed, failed = RUNS[kind](kind)
        print(f"baseline ({kind}): {passed} passed, {failed} failed")
        if not built or failed or not passed:
            print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
            mutation_baseline.explain()
            return 1

    survivors = 0
    for what, kind, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = RUNS[kind](kind)
        finally:
            path.write_text(original)
            if path == RUNTIME:
                shutil.copyfile(RUNTIME, STAGED)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what} [{kind}]: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
