#!/usr/bin/env python3
"""Mutation controls for ADR-0443: a page read again to recover is as its
reader left it, or as it is rendered.

Each mutant undoes one part:
- what is kept: each signal, what is typed or chosen in each control, the
  reader's place in it, and the scroll;
- what is never written down: a field its page says not to keep, anything on
  a page that shows a password, names no reader, or has a control that nothing
  tells from another, or whose handler has yet to hear its text;
- whose it is: the same reader's, by the server's mark over the session and
  the reader; the same template's; its own address's; read again, not come
  back to; and used once;
- whole or not at all: a signal that starts at another value, a control that
  is gone, has a newer value or does not take what it held, each leave the
  page as it is rendered;
- what the reader does meanwhile: what they type as the next document comes
  goes with it, and what they send is not shown again as unsent;
- before anything can be pressed, and after what the device keeps is read.

A server mutant must fail the server's `reader_mark` tests, and a browser
mutant `e2e/recovery-keeps.spec.mjs` in the engine it names, Chromium but
where another alone shows it, against the staged build: run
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
        "a page read again keeps nothing",
        "chromium",
        RUNTIME,
        "  keepPage();\n"
        "  location.reload();\n",
        "  location.reload();\n",
    ),
    (
        "no signal is kept",
        "chromium",
        RUNTIME,
        "    signals: set.map(([name, v]) => [name, firstValues.get(name), v]),\n",
        "    signals: [],\n",
    ),
    (
        "what is typed or chosen is not kept but by its signal",
        "chromium",
        RUNTIME,
        "    controls: changed.map((el) => [whichControl(el), renderedState(el), stateOf(el)]),\n",
        "    controls: [],\n",
    ),
    (
        "which control the reader is in is not kept",
        "chromium",
        RUNTIME,
        "    focus: focusNow(document.activeElement),\n",
        "    focus: null,\n",
    ),
    (
        "their place in its text is not kept",
        "chromium",
        RUNTIME,
        "[whichControl(el), el.selectionStart, el.selectionEnd]",
        "[whichControl(el)]",
    ),
    (
        "where the page is scrolled is not kept",
        "chromium",
        RUNTIME,
        "kept: { at, writing, scroll: scrollY, page: pageNow() }",
        "kept: { at, writing, scroll: 0, page: pageNow() }",
    ),
    (
        "what is ticked is kept as its value",
        "chromium",
        RUNTIME,
        "  return isTicked(el) ? el.checked : el.value;\n",
        "  return el.value;\n",
    ),
    (
        "one option is kept of those chosen",
        "chromium",
        RUNTIME,
        "[...el.options].filter((o) => o.selected).map((o) => o.value);",
        "[...el.options].filter((o) => o.selected).slice(0, 1).map((o) => o.value);",
    ),
    (
        "a page that cannot be written down is not read again",
        "chromium",
        RUNTIME,
        "    REPORT: log.push(`the page is not kept: ${e.message ?? e}`);\n",
        "    throw e;\n",
    ),
    (
        "what was kept stays in the entry",
        "chromium",
        RUNTIME,
        '  history.replaceState(rest, "");\n',
        "",
    ),
    (
        "another reader is shown it",
        "chromium",
        RUNTIME,
        "page?.schema === parts.schema && page.reader === parts.reader;",
        "page?.schema === parts.schema;",
    ),
    (
        "a page of another template is given it",
        "chromium",
        RUNTIME,
        "page?.schema === parts.schema && page.reader === parts.reader;",
        "page && page.reader === parts.reader;",
    ),
    (
        "the server's newer first value of a signal is written over",
        "chromium",
        RUNTIME,
        " && startsAsItDid(page) && isUntouched(page);",
        " && isUntouched(page);",
    ),
    (
        "what the reader did first in the new page is undone",
        "chromium",
        RUNTIME,
        " && startsAsItDid(page) && isUntouched(page);",
        " && startsAsItDid(page);",
    ),
    (
        "a document that names no reader writes the page down",
        "chromium",
        RUNTIME,
        "  if (!parts.reader || isSecret() ||",
        "  if (isSecret() ||",
    ),
    (
        "what is typed where it is not to be kept is forgotten by the time it matters",
        "chromium",
        RUNTIME,
        "const isSecret = () => withheld || document",
        "const isSecret = () => document",
    ),
    (
        "a page that shows a password is written down",
        "chromium",
        RUNTIME,
        'withheld || document.querySelector("[type=password]");',
        "withheld;",
    ),
    (
        "a field that says not to keep its text is kept",
        "chromium",
        RUNTIME,
        " && !saysNotTo(el) && !saysNotTo(el.form);",
        " && !saysNotTo(el.form);",
    ),
    (
        "a form that says so is not asked",
        "chromium",
        RUNTIME,
        " && !saysNotTo(el) && !saysNotTo(el.form);",
        " && !saysNotTo(el);",
    ),
    (
        "a one-time code is kept",
        "chromium",
        RUNTIME,
        "(off|one-time-code|(current|new)-password|cc-\\S+)",
        "(off|(current|new)-password|cc-\\S+)",
    ),
    (
        "a password by its `autocomplete` is kept",
        "chromium",
        RUNTIME,
        "(off|one-time-code|(current|new)-password|cc-\\S+)",
        "(off|one-time-code|cc-\\S+)",
    ),
    (
        "a card's number is kept",
        "chromium",
        RUNTIME,
        "(off|one-time-code|(current|new)-password|cc-\\S+)",
        "(off|one-time-code|(current|new)-password)",
    ),
    (
        "a file's name is kept",
        "chromium",
        RUNTIME,
        "!/^(password|file)$/.test(el.type)",
        "!/^(password)$/.test(el.type)",
    ),
    (
        "text its `change` handler has not heard is kept without it",
        "chromium",
        RUNTIME,
        " || isUnheard()) return false;\n",
        ") return false;\n",
    ),
    (
        "every handler of `change` is taken for the field's",
        "chromium",
        RUNTIME,
        'unfinished && isHeard(unfinished, "change");',
        "unfinished;",
    ),
    (
        "a field left is still to be heard",
        "chromium",
        RUNTIME,
        '  addEventListener("change", () => (unfinished = null), heard);\n',
        "",
    ),
    (
        "a control in another's row is taken for it",
        "chromium",
        RUNTIME,
        " && rowsAround(el) === kept.rows && ",
        " && ",
    ),
    (
        "a control says nothing of which it is",
        "chromium",
        RUNTIME,
        "SAYS.every((says) => el[says] === kept[says]) && rowsAround",
        "rowsAround",
    ),
    (
        "one of two controls nothing tells apart is taken",
        "chromium",
        RUNTIME,
        "  return found.length === 1 ? found[0] : undefined;\n",
        "  return found[0];\n",
    ),
    (
        "what the device keeps is kept twice",
        "chromium",
        RUNTIME,
        "filter(([name, v]) => !isOnDevice(name) && !renderer",
        "filter(([name, v]) => !renderer",
    ),
    (
        "what the device had no room for is lost",
        "chromium",
        RUNTIME,
        "deviceHeld.has(name) && !unkept.has(name);",
        "deviceHeld.has(name);",
    ),
    (
        "what the device took at last is still the page's alone",
        "chromium",
        RUNTIME,
        "    unkept.delete(held.signal);\n"
        "    deviceWrites++;\n",
        "    deviceWrites++;\n",
    ),
    (
        "another tab's is taken for this page's own",
        "chromium",
        RUNTIME,
        "      unkept.delete(held.signal);\n"
        "      REPORT: if",
        "      REPORT: if",
    ),
    (
        "a signal its block starts again is left so",
        "chromium",
        RUNTIME,
        "  for (let turns = 0; set.some(isOff); turns++) {",
        "  for (let turns = 0; turns === 0 && set.some(isOff); turns++) {",
    ),
    (
        "a control that is gone is passed over",
        "chromium",
        RUNTIME,
        "  for (const [which, from, state] of controls) putBackControl(controlThatIs(which), from, state);\n",
        "  for (const [which, from, state] of controls) if (controlOf(which)) putBackControl(controlOf(which), from, state);\n",
    ),
    (
        "the server's newer value of a control is written over",
        "chromium",
        RUNTIME,
        '  if (!renderer.same(renderedState(el), from)) throw new Error("a control is rendered with another value");\n',
        "",
    ),
    (
        "a choice there is no more is passed over",
        "chromium",
        RUNTIME,
        '  if (!renderer.same(stateOf(el), state)) throw new Error("a control does not take what it held");\n',
        "",
    ),
    (
        "a page that is in part as it was is shown",
        "chromium",
        RUNTIME,
        "  navigating = true;\n"
        "  showAgain();\n"
        "}\n"
        "\n"
        "/** What was kept",
        "}\n"
        "\n"
        "/** What was kept",
    ),
    (
        "a page that is in part as it was takes a press",
        "chromium",
        RUNTIME,
        "  navigating = true;\n"
        "  showAgain();\n"
        "}\n"
        "\n"
        "/** What was kept",
        "  showAgain();\n"
        "}\n"
        "\n"
        "/** What was kept",
    ),
    (
        "the focus is taken from where the reader has put it",
        "chromium",
        RUNTIME,
        "  if (!isFree(document.activeElement)) return;\n",
        "",
    ),
    (
        "a page's own `autofocus` is taken for the reader's",
        "chromium",
        RUNTIME,
        "const isFree = (focused) => focused === document.body || focused.autofocus;",
        "const isFree = (focused) => focused === document.body;",
    ),
    (
        "a block's `autofocus` takes the reader's place",
        "webkit",
        RUNTIME,
        "  await ownAutofocus();\n",
        "",
    ),
    (
        "the page moves from where the reader has moved it",
        "chromium",
        RUNTIME,
        "  scrollTo({ top: its.includes(was) ? top : was, behavior",
        "  scrollTo({ top, behavior",
    ),
    (
        "the page goes to its address's fragment",
        "chromium",
        RUNTIME,
        "    its.push(scrollY);\n",
        "",
    ),
    (
        "what was written for one address is shown at another's",
        "chromium",
        RUNTIME,
        "  return at === location.href && !window",
        "  return !window",
    ),
    (
        "it is shown on coming back in place",
        "chromium",
        RUNTIME,
        "  return at === location.href && !window.__pwSoftNavigations && ",
        "  return at === location.href && ",
    ),
    (
        "it is shown on coming back to a page whose reload was stopped",
        "chromium",
        RUNTIME,
        ' && performance.getEntriesByType("navigation")[0]?.type === "reload";\n',
        ";\n",
    ),
    (
        "what is typed as the next document comes is lost",
        "chromium",
        RUNTIME,
        "      writeAgain?.();\n",
        "",
    ),
    (
        "the page after a press is not written down",
        "chromium",
        RUNTIME,
        "  }\n"
        "  writeAgain();\n"
        "}\n",
        "  }\n"
        "}\n",
    ),
    (
        "what a press sent is shown as unsent, where the entry is of before it",
        "firefox",
        RUNTIME,
        '      sessionStorage.setItem("pw-pressed-since", writing);\n',
        "",
    ),
    (
        "a press since is not asked after",
        "firefox",
        RUNTIME,
        "  !wasPressedSince(writing) && isOfTheSame",
        "  isOfTheSame",
    ),
    (
        "a field left as the page goes is taken for a press",
        "firefox",
        RUNTIME,
        "  if (!/^(input|change|blur)$/.test(event)) {",
        "  if (!/^(input|change)$/.test(event)) {",
    ),
    (
        "it is put back once handlers listen",
        "chromium",
        RUNTIME,
        "  await showWhatIsKept();\n"
        "\n"
        "  bindEvents();\n",
        "\n"
        "  bindEvents();\n"
        "  await showWhatIsKept();\n",
    ),
    (
        "it is put back before what the device keeps is read",
        "chromium",
        RUNTIME,
        "  if (PW_KEPT) await readDevice();\n"
        "  if (PW_SERVER) await putBackPage();\n",
        "  if (PW_SERVER) await putBackPage();\n"
        "  if (PW_KEPT) await readDevice();\n",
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


RUNS = {"server": run_server, "chromium": run_browser, "firefox": run_browser, "webkit": run_browser}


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
