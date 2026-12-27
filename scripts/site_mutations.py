#!/usr/bin/env python3
"""Mutation controls for pleris.dev's claims. What it says is measured
(ADR-0408): the site shows the head-to-head's record as the instrument wrote
and judged it, every row of it on `/measured/every-row`, and no record the
instrument refused, measured on a changed tree, or holding a loss that names
no stack; and beside the tables, the changes Pleris's own checker misses, how
many of its wins the tables leave out, and the versions measured. And what its
lessons show (ADR-0452): each mistake is the edit the guide writes, refused as
`pw check` refuses it, and the lines a lesson marks are the ones it adds.

Each mutant undoes one rule in `site/`. `site/build.test.mjs` must
fail each, by an assertion of its witness test in a complete run: a run past
its bound, a test that fails by an error, or a test missing from the
baseline's inventory kills nothing. The witnesses read the record and the
pages' HTML and judge each row's marks themselves, so no mutant changes what
its test expects; none of them builds the whole site, whose count of
mutation anchors a mutant applied would stop.

Run from the repository root; `just e14-site` records the output. The source
is restored after every mutant, whatever happens.
"""

import os
import pathlib
import re
import signal
import subprocess
import sys

import mutation_source

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUILD = ROOT / "site/build.mjs"
HOME = ROOT / "site/home.mjs"
LEARN = ROOT / "site/learn.mjs"
EDITS = ROOT / "site/client/edit.mjs"
UNDER = ROOT / "site/client/caption.mjs"
PAINT = ROOT / "site/client/highlight.mjs"
COMPILER = ROOT / "site/client/compiler.mjs"
TEST = "site/build.test.mjs"

STANDING = "the standing the home page states is the whole record's: rows ahead, and rows behind"
TABLES = "/measured's tables are the record's rows, under the page's names, each marked as the instrument judged it"
EVERY = "/measured/every-row shows every row of the record, in the instrument's words, each marked as it judged it"
CHECKED = "a record the instrument refused, one measured on a changed tree, or a loss that names no stack, is shown on no page"
WIN = "the home page's win and its loss are the record's, and a row the record judges otherwise stops the build"
EDIT = "an edit is made where its lines are, once, and refused where they are twice or not at all"
REFUSED = "each of the lessons' mistakes is refused here as `pw check` refuses it: the same code, the same words"
PAINTED = "a program painted a line at a time is the program, its marks on the first of their lines"
ADDED = "a lesson's new lines are those the earlier program most like it does not have"
MUSEUM = "the home page says of the museum's bugs what the record says: each shown in one framework, and none in Pleris"
DRAWN = "a drawn page loads nothing but its one style: no address a program names is asked"
WORKED = "a program that is changed is drawn as it then is: its first values, and what its page works out of them"
STOPPED = "a function that takes more than its server would allow draws no page, and the next one is drawn"
CAPTION = "a drawn page's caption says what that page was given, and nothing it was not"
SAID = "a lesson's new lines are said by their numbers, those that follow one another together"
READ = "a table is named and so is each of its rows, and a drawn page is there to be read"
MISSED = "/measured names the changes Pleris's own checker misses, as many as the head-to-head counts"
ADDS = "/measured says how many of its wins are about the add its tables leave out"
VERSIONS = "/measured names the versions the other stores were built with, each exact, and says nothing it does not know"
THEN = "the versions named are those of the commit measured, not of the one the site is built from"
NAMED = {THEN, MISSED, ADDS, VERSIONS, SAID, READ, STANDING, TABLES, EVERY, CHECKED, WIN, EDIT, REFUSED, PAINTED, ADDED, MUSEUM, DRAWN, WORKED, STOPPED, CAPTION}

# (what is undone, file, anchor, replacement); each one's witness test is in
# WITNESSES.
MUTANTS = [
    (
        "a change Pleris's checker misses is not named",
        BUILD,
        "${missed(rec).map((what)",
        "${missed(rec).slice(1).map((what)",
    ),
    ("the misses named need not be as many as the record counts", BUILD, "  if (said !== counted) throw", "  if (false) throw"),
    (
        "the ties about the store's add are counted among its wins",
        BUILD,
        """r.what.startsWith('interaction "add"') && r.verdict === "win")""",
        """r.what.startsWith('interaction "add"') && r.verdict !== "loss")""",
    ),
    (
        "the versions are read where the site is built from",
        BUILD,
        'git("show", `${commit}:benchmarks',
        'git("show", `HEAD:benchmarks',
    ),
    (
        "a range is given as the version measured",
        BUILD,
        r"if (!/^\d+\.\d+\.\d+$/.test(deps[name]",
        r"if (!/\d+\.\d+\.\d+$/.test(deps[name]",
    ),
    (
        "the longer store's own lines are said to be all of it",
        HOME,
        "${lines(own.Pleris)} of Pleris",
        "${lines(loss.Pleris)} of Pleris",
    ),
    ("a run the instrument refused is shown", BUILD, "  if (rec.problems.length) throw", "  if (false) throw"),
    ("a run on a changed tree is shown", BUILD, "  if (rec.dirty) throw", "  if (false) throw"),
    ("a drawn page is kept from a screen reader", LEARN, 'sandbox tabindex="-1">', "sandbox inert>"),
    (
        "a row of the record has no head",
        BUILD,
        '`<tr><th scope="row">${escapeHtml(label)}</th>',
        "`<tr><td>${escapeHtml(label)}</td>",
    ),
    ("lines that follow one another are said apart", LEARN, "if (last?.[1] === n - 1) last[1] = n;", "if (false) last[1] = n;"),
    (
        "a loss that names no stack is shown",
        BUILD,
        '(r.better.length ? r.better : refuse(',
        '(true ? r.better : refuse(',
    ),
    (
        "a cell shows another stack's value",
        BUILD,
        "    const v = r.values.find((x) => x.label === s);\n",
        "    const v = r.values[0];\n",
    ),
    (
        "a stack ahead of Pleris is not marked",
        BUILD,
        '["loss", (r) => (r.better.length ? r.better :',
        '["loss", (r) => (r.better.length ? [] :',
    ),
    (
        "the standing counts the ties as losses",
        BUILD,
        'it is ahead in ${count("win")} and behind in ${count("loss")}:',
        'it is ahead in ${count("win")} and behind in ${count("neither")}:',
    ),
    (
        "/measured/every-row leaves out the ties",
        BUILD,
        "rec.rows.filter((r) => r.app === t.app)",
        'rec.rows.filter((r) => r.app === t.app && r.verdict !== "neither")',
    ),
    (
        "the home page calls a row a win whatever the record judges",
        HOME,
        "  if (found[0].verdict !== verdict) throw",
        "  if (false) throw",
    ),
    (
        "the museum's bugs are counted whatever the record says of them",
        HOME,
        "  if (ours !== 0 || next + svelte !== all) throw",
        "  if (false) throw",
    ),
    (
        "a drawn page may load what its program names",
        LEARN,
        "export const PAGE_POLICY = `default-src 'none';",
        "export const PAGE_POLICY = `default-src 'self';",
    ),
    (
        "an edit is made at the first of two places",
        EDITS,
        "  if (places.length !== 1) throw",
        "  if (places.length < 1) throw",
    ),
    (
        "an edit keeps the lines it takes out",
        EDITS,
        "...lines.slice(places[0] + before.length)]",
        "...lines.slice(places[0])]",
    ),
    (
        "the compiler is given its program without its last character",
        COMPILER,
        "new TextEncoder().encode(value)",
        "new TextEncoder().encode(value.slice(0, -1))",
    ),
    (
        "what a page works out is the lesson's, whatever its reader writes",
        COMPILER,
        "  Int: String,\n",
        '  Int: () => "8",\n',
    ),
    (
        "a function that stops part way answers something",
        COMPILER,
        "      return 0n;\n",
        '      const [at, length] = put(own, own.pw_alloc, \'"0"\');\n      return (BigInt(at) << 32n) | BigInt(length);\n',
    ),
    (
        "a text loses the mark it begins with",
        COMPILER,
        'new TextDecoder("utf-8", { ignoreBOM: true })',
        "new TextDecoder()",
    ),
    (
        "a function is given its values in another order",
        COMPILER,
        "...args.flatMap(",
        "...args.toReversed().flatMap(",
    ),
    (
        "a function is given no number but 0",
        COMPILER,
        "  Int: (value) => [BigInt(value)],\n",
        "  Int: () => [0n],\n",
    ),
    (
        "a drawn page does not say what it was given",
        UNDER,
        'said.length ? `, where',
        'false ? `, where',
    ),
    (
        "a drawn page is said to be given all that its lesson was",
        UNDER,
        "page.given.map(",
        "Object.keys(given).map(",
    ),
    (
        "a mark runs past its first line",
        PAINT,
        "marks.filter((m) => m.start >= at && m.start <= end)",
        "marks.filter((m) => m.start <= end)",
    ),
    (
        "a line that is new is not marked",
        PAINT,
        "    const cls = lines.get(i);",
        "    const cls = undefined;",
    ),
    (
        "a lesson's lines are new beside the earlier program least like it",
        LEARN,
        "(a, b) => b.size - a.size)[0]",
        "(a, b) => a.size - b.size)[0]",
    ),
]

# The test each mutant must fail, by an assertion.
WITNESSES = {
    "a change Pleris's checker misses is not named": MISSED,
    "the misses named need not be as many as the record counts": MISSED,
    "the ties about the store's add are counted among its wins": ADDS,
    "the versions are read where the site is built from": THEN,
    "a range is given as the version measured": VERSIONS,
    "the longer store's own lines are said to be all of it": WIN,
    "a run the instrument refused is shown": CHECKED,
    "a run on a changed tree is shown": CHECKED,
    "a drawn page is kept from a screen reader": READ,
    "a row of the record has no head": READ,
    "lines that follow one another are said apart": SAID,
    "a loss that names no stack is shown": CHECKED,
    "a cell shows another stack's value": TABLES,
    "a stack ahead of Pleris is not marked": TABLES,
    "the standing counts the ties as losses": STANDING,
    "/measured/every-row leaves out the ties": EVERY,
    "the home page calls a row a win whatever the record judges": WIN,
    "the museum's bugs are counted whatever the record says of them": MUSEUM,
    "a drawn page may load what its program names": DRAWN,
    "an edit is made at the first of two places": EDIT,
    "an edit keeps the lines it takes out": EDIT,
    "the compiler is given its program without its last character": REFUSED,
    "what a page works out is the lesson's, whatever its reader writes": WORKED,
    "a function that stops part way answers something": STOPPED,
    "a text loses the mark it begins with": WORKED,
    "a function is given its values in another order": WORKED,
    "a function is given no number but 0": WORKED,
    "a drawn page does not say what it was given": CAPTION,
    "a drawn page is said to be given all that its lesson was": CAPTION,
    "a mark runs past its first line": PAINTED,
    "a line that is new is not marked": PAINTED,
    "a lesson's lines are new beside the earlier program least like it": ADDED,
}

# How long one run may take before it is a hang: killed, and no kill.
BOUND = 300

TOP = re.compile(r"^(not ok|ok) \d+ - (.*)$")


def run_suite():
    """(exit status, {test: None where it passed, else its failure's code}),
    or (None, {}) past the bound."""
    child = subprocess.Popen(
        ["node", "--test", "--test-reporter=tap", TEST],
        cwd=ROOT, start_new_session=True,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    try:
        out, _ = child.communicate(timeout=BOUND)
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        child.communicate()
        return None, {}
    except BaseException:
        os.killpg(child.pid, signal.SIGKILL)
        child.communicate()
        raise
    results, current = {}, None
    for line in out.splitlines():
        top = TOP.match(line)
        if top:
            current = top.group(2).replace("\\#", "#")
            results[current] = None if top.group(1) == "ok" else "failed"
            continue
        code = re.match(r"^  code: '([A-Z_]+)'$", line)
        if code and current is not None and results.get(current) == "failed":
            results[current] = code.group(1)
    return child.returncode, results


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    status, baseline = run_suite()
    passed = sum(1 for r in baseline.values() if r is None)
    print(f"baseline: {passed} passed, {len(baseline) - passed} failed", flush=True)
    if status != 0 or not baseline or any(r is not None for r in baseline.values()):
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1
    missing = sorted(NAMED - set(baseline))
    if missing:
        print("FAIL: a mutant names a test the suite does not have: " + "; ".join(missing))
        return 1
    if set(WITNESSES) != {m[0] for m in MUTANTS}:
        print("FAIL: a mutant has no witness, or a witness no mutant")
        return 1

    killed = refused = survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        witness = WITNESSES[what]
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: REFUSED (anchor not unique in {path.name})", flush=True)
            refused += 1
            continue
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            status, results = run_suite()
        if status is None or set(results) != set(baseline):
            verdict = "REFUSED (incomplete run; no kill)"
            refused += 1
        elif results.get(witness) == "ERR_ASSERTION":
            failing = sum(1 for r in results.values() if r is not None)
            verdict = f"KILLED (by an assertion of its test; {failing} of {len(results)} tests fail)"
            killed += 1
        else:
            print(f"  (its test {witness!r}: {results.get(witness) or 'passed'})", flush=True)
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)
    print(f"{killed} of {len(MUTANTS)} mutants killed; {refused} refused; {survivors} survived")
    return int(bool(refused or survivors))


if __name__ == "__main__":
    sys.exit(main())
