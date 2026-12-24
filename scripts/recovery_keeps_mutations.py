#!/usr/bin/env python3
"""Mutation controls for ADR-0443: a page read again to recover keeps what its
reader typed.

Each mutant undoes one part:
- what is kept: at each of the three reloads, the text, the reader's place in
  it, the scroll; out of the entry once the page has started;
- whose it is: the browser's comparison, and the server's mark over the
  session, the reader and nothing of the build's;
- what is never written down: a field its page says not to keep, anything on
  a page that can show a password;
- where it goes: the one field on which everything that says which it is
  agrees, still holding what the server gave it;
- what follows it: each handler that had run for the text, in the order of its
  events, set in one step with the field, and nothing where a handler does
  more; a press sends what the page showed as it was made.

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
        "  keepTyped(!asks);\n",
        "",
    ),
    (
        "what is typed after the reload began is not kept",
        "chromium",
        RUNTIME,
        '  document.addEventListener("input", write, { capture: true, signal: life.signal });\n',
        "",
    ),
    (
        "a field its page says not to keep is kept",
        "chromium",
        RUNTIME,
        "!saysNotTo(el) && !saysNotTo(el.form)",
        "!saysNotTo(el.form)",
    ),
    (
        "a field of a form that says not to keep it is kept",
        "chromium",
        RUNTIME,
        "!saysNotTo(el) && !saysNotTo(el.form)",
        "!saysNotTo(el)",
    ),
    (
        "a control no one types in is kept",
        "firefox",
        RUNTIME,
        "TYPED_IN.test(el.type) && ",
        "",
    ),
    (
        "a field that takes no text is given it",
        "chromium",
        RUNTIME,
        'el.matches(":read-write") && ',
        "",
    ),
    (
        "a page with a password field in it keeps what is typed",
        "chromium",
        RUNTIME,
        '  if (!parts.reader || document.querySelector("[type=password]")) return [];\n',
        "  if (!parts.reader) return [];\n",
    ),
    (
        "a document that names no reader keeps text",
        "chromium",
        RUNTIME,
        '  if (!parts.reader || document.querySelector("[type=password]")) return [];\n',
        '  if (document.querySelector("[type=password]")) return [];\n',
    ),
    (
        "any reader is shown it",
        "chromium",
        RUNTIME,
        "  return typed.reader === parts.reader ? typed : { ...typed, fields: [] };\n",
        "  return typed;\n",
    ),
    (
        "what a button put in a field is taken for typed",
        "chromium",
        RUNTIME,
        "  if (el.value !== text || (text === from && !caret)) return null;\n",
        "  if (el.value === from && !caret) return null;\n",
    ),
    (
        "what a field's own handler made of the typing is not",
        "chromium",
        RUNTIME,
        "  if (typed && source?.el === el) typed.text = el.value;\n",
        "",
    ),
    (
        "what anything set is taken for the typing's",
        "chromium",
        RUNTIME,
        "  if (typed && source?.el === el) typed.text = el.value;\n",
        "  if (typed) typed.text = el.value;\n",
    ),
    (
        "what was kept stays in the entry",
        "chromium",
        RUNTIME,
        '  if (!typed) return null;\n  history.replaceState(rest, "");\n',
        "  if (!typed) return null;\n",
    ),
    (
        "what a stopped reload left is shown on coming back",
        "chromium",
        RUNTIME,
        '  if (performance.getEntriesByType("navigation")[0]?.type !== "reload") return null;\n',
        "",
    ),
    (
        "an entry it cannot read stops the page",
        "chromium",
        RUNTIME,
        'evenSo("what was typed is not shown", putBackTyped);',
        "putBackTyped();",
    ),
    (
        "a field is the one whose address it has, whatever its name",
        "chromium",
        RUNTIME,
        "  return SAYS.every((says) => el[says] === kept[says]) && rowsAround(el) === kept.rows;\n",
        "  return Boolean(there) || (SAYS.every((says) => el[says] === kept[says]) && rowsAround(el) === kept.rows);\n",
    ),
    (
        "one row's text is shown in another's",
        "chromium",
        RUNTIME,
        " && rowsAround(el) === kept.rows;\n",
        ";\n",
    ),
    (
        "the first of two that nothing tells apart is it",
        "chromium",
        RUNTIME,
        "  return found.length === 1 ? found[0] : undefined;\n",
        "  return found[0];\n",
    ),
    (
        "a field with no name at another address is it",
        "chromium",
        RUNTIME,
        "  if (there ? there !== el : !(kept.id || kept.name)) return false;\n",
        "",
    ),
    (
        "what the reader typed in the new page is written over",
        "chromium",
        RUNTIME,
        "  return el && keepable(el) && [kept.from, kept.text].includes(el.value) ? el : undefined;\n",
        "  return el && keepable(el) ? el : undefined;\n",
    ),
    (
        "text the browser put back is taken for the reader's",
        "chromium",
        RUNTIME,
        "[kept.from, kept.text].includes(el.value)",
        "el.value === kept.from",
    ),
    (
        "the scroll is not kept",
        "chromium",
        RUNTIME,
        "  putBackScroll(typed.scroll);\n",
        "",
    ),
    (
        "a page its reader has scrolled is moved",
        "chromium",
        RUNTIME,
        "its.includes(was) ? top : was",
        "true ? top : was",
    ),
    (
        "a page is left where its address's fragment is",
        "chromium",
        RUNTIME,
        "    its.push(scrollY);\n",
        "",
    ),
    (
        "the field typed in does not have focus again",
        "chromium",
        RUNTIME,
        "  el.focus({ preventScroll: true });\n  // `email`",
        "  // `email`",
    ),
    (
        "focus is taken from where the reader put it",
        "chromium",
        RUNTIME,
        "  const here = caret && isFree(document.activeElement);\n",
        "  const here = caret;\n",
    ),
    (
        "a page's autofocus is taken for the reader's",
        "chromium",
        RUNTIME,
        "  return focused === document.body || (focused.autofocus && ",
        "  return focused === document.body || (false && ",
    ),
    (
        "the reader's place in the text is lost",
        "chromium",
        RUNTIME,
        "  if (caret[0] !== null) el.setSelectionRange(...caret);\n",
        "",
    ),
    (
        "a field is shown before the signals that follow it",
        "chromium",
        RUNTIME,
        "  // Not before what follows it, whoever put it there.\n  el.value = el.defaultValue;\n",
        "  show(el, kept);\n",
    ),
    (
        "a press made before the text is shown sends it",
        "chromium",
        RUNTIME,
        "      await Promise.all(pressing);\n      el = untouched(kept);\n",
        "      el = untouched(kept);\n",
    ),
    (
        "a field gone meanwhile sets its signals",
        "chromium",
        RUNTIME,
        "    if (!sets || untouched(kept) !== el || life.signal.aborted) return;\n",
        "    if (!sets) return;\n",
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
        'setSignal(name, value, { el, event: "input" });\n  } catch',
    ),
    (
        "a handler run as its field is left does not run",
        "chromium",
        RUNTIME,
        'const TYPING = ["input", "change", "blur"];\n',
        'const TYPING = ["input", "change"];\n',
    ),
    (
        "handlers run in the order they are written",
        "chromium",
        RUNTIME,
        "  return heard.sort((a, b) => TYPING.indexOf(a.event) - TYPING.indexOf(b.event));\n",
        "  return heard;\n",
    ),
    (
        "what leaving a field runs is run before it is left",
        "chromium",
        RUNTIME,
        'event !== "blur" || (at === el && !typing)',
        'event !== "blur" || at === el',
    ),
    (
        "a change yet to come is run",
        "chromium",
        RUNTIME,
        '    if (event === "change" && typing) throw',
        "    if (false) throw",
    ),
    (
        "a handler around the field is not seen",
        "chromium",
        RUNTIME,
        "  for (let at = el; at; at = at.parentElement) {\n    if (at.dataset.pw === undefined) continue;\n    const template = [",
        "  for (let at = el; at; at = null) {\n    if (at.dataset.pw === undefined) continue;\n    const template = [",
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
        "a failed load is asked for no more",
        "chromium",
        RUNTIME,
        "    if (loaded.get(identity) === loading) {\n",
        "    if (false) {\n",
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
