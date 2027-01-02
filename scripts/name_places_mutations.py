#!/usr/bin/env python3
"""Mutation controls for ADR-0486, place by place: every place that asks whether a name is a local.

A name means its binding, and the compiler asks a body what a name may mean through three
functions alone: `Body::is_local`, `Body::declared_path` and `Body::is_a_placeholder`. Each call of
one is a place that could be answered by how the name is spelled. Here the three are made to answer
so, for the calls at one place and nowhere else, and a test must fail:

- `compiler/pw-core/tests/names_mean_their_binding.rs`, `each_value_under_its_own_name.rs`, and the
  programs of `fixtures/spelled_pairs`, each of which asks one place;
- where none of those does, every local of `fixtures/spelled` under each name there is
  (`spelled_otherwise.rs`).

The places are read from the source, so a new one is asked as soon as it is written, and `MUTANTS`
has one for each. None is written into the file that it names: the compiler is built once, with
`HOOK` in it, and each run says by `PW_PLANT` which place answers wrongly. The source is restored as
soon as it is built, whatever happens.

Run from the repository root; `just e14-name-bindings` records the output.
"""

import json
import os
import pathlib
import re
import signal
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "compiler/pw-core"
HIR = CORE / "src/hir.rs"

# (file, anchor, replacement), all of them at once: what makes one place answer wrongly.
HOOK = [
    (
        HIR,
        "    pub fn is_local(&self, e: ExprId) -> bool {\n        self.locals.contains(&e)\n",
        "    #[track_caller]\n    pub fn is_local(&self, e: ExprId) -> bool {\n"
        "        self.locals.contains(&e) && !planted(std::panic::Location::caller())\n",
    ),
    (
        HIR,
        "    pub fn is_a_placeholder(",
        "    #[track_caller]\n    pub fn is_a_placeholder(",
    ),
    (
        HIR,
        "    pub fn declared_path(",
        "    #[track_caller]\n    pub fn declared_path(",
    ),
    (
        HIR,
        "/// The name a `bind:value` handler gives its event",
        "fn planted(at: &std::panic::Location<'_>) -> bool {\n"
        "    static AT: std::sync::OnceLock<Option<(String, u32)>> = std::sync::OnceLock::new();\n"
        "    let at_one = AT.get_or_init(|| {\n"
        "        let v = std::env::var(\"PW_PLANT\").ok()?;\n"
        "        let (file, line) = v.rsplit_once(':')?;\n"
        "        Some((file.to_string(), line.parse().ok()?))\n"
        "    });\n"
        "    at_one.as_ref().is_some_and(|(f, l)| at.line() == *l && at.file().ends_with(f.as_str()))\n"
        "}\n\n/// The name a `bind:value` handler gives its event",
    ),
]

TESTS = ["names_mean_their_binding", "each_value_under_its_own_name", "spelled_otherwise"]
PAIRS = "a_local_may_have_the_name_of_anything"
EVERY = "how_a_local_is_spelled_changes_nothing"

# The places that no program tells, by file, by function and by what stands there, and why.
TOLD_BY_NONE = {
    ("src/backend/speculation.rs", "page_module", ".declared_path(*callee)"):
        "the checker asks the same of the same target first, and refuses the program (PW0331)",
    ("src/check.rs", "case_test", "let named = unit.zip(body.declared_path(*base)).map(|(u, q)| {"):
        "`case_named` asked whether it is a local's before this is reached",
}

# How long one run may take. Past it, the run counts as failing.
BOUND = 900

ASKS = re.compile(r"\b(is_local|declared_path|is_a_placeholder)\(")


def once(lines, n):
    """The fewest whole lines that end at the `n`th and stand once in the file."""
    text = "\n" + "\n".join(lines) + "\n"
    for first in range(n, 0, -1):
        block = "\n".join(lines[first - 1:n]) + "\n"
        if text.count("\n" + block) == 1 and text.count(block) == 1:
            return block
    raise ValueError(f"line {n} stands nowhere once")


def asking():
    """Each line that calls one of the three, but for their own: its file, number and function."""
    for path in sorted((CORE / "src").rglob("*.rs")):
        if path == HIR:
            continue
        function = "?"
        lines = path.read_text().split("\n")
        for n, line in enumerate(lines, 1):
            if m := re.match(r"\s*(?:pub(?:\([a-z]+\))? )?fn (\w+)", line):
                function = m[1]
            if ASKS.search(line.split("//")[0]):
                yield path, lines, n, function


def places():
    """One mutant for each: (what, file, anchor, replacement)."""
    found = []
    for path, lines, n, function in asking():
        file = str(path.relative_to(CORE))
        if (file, function, lines[n - 1].strip()) in TOLD_BY_NONE:
            continue
        anchor = once(lines, n)
        wrong = ASKS.sub(r"\1_as_if_no_local_had_the_name(", anchor)
        found.append((f"{file}:{n} in `{function}`", path, anchor, wrong))
    return found


MUTANTS = places()


def built():
    """The three test programs, with every mutant in them, or what the build said."""
    original = HIR.read_text()
    text = original
    for _, anchor, replacement in HOOK:
        assert text.count(anchor) == 1, anchor
        text = text.replace(anchor, replacement)
    command = ["cargo", "test", "--locked", "--no-run", "--message-format=json", "-p", "pw-core"]
    command += [a for t in TESTS for a in ("--test", t)]
    try:
        HIR.write_text(text)
        out = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    finally:
        HIR.write_text(original)
    programs = {}
    for line in out.stdout.split("\n"):
        if line.startswith("{"):
            artifact = json.loads(line)
            if artifact.get("executable") and artifact["target"]["name"] in TESTS:
                programs[artifact["target"]["name"]] = artifact["executable"]
    return programs, out.stderr


def fails(program, place, *filters):
    """Whether a test of `program` fails where `place` answers wrongly."""
    env = {**os.environ, "PW_PLANT": place, "PW_SPELLED": "fixtures/spelled/"}
    p = subprocess.Popen([program, *filters], cwd=CORE, env=env, start_new_session=True,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    try:
        p.communicate(timeout=BOUND)
        return p.returncode != 0
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        p.communicate()
        return True


def noticed_by(programs, place):
    """What notices `place`, or `None`."""
    rules, values, spelled = (programs[t] for t in TESTS)
    for what, run in [
        ("a program that asks it", (spelled, place, PAIRS)),
        ("a rule's own test", (rules, place)),
        ("a page's values", (values, place)),
        ("every local under each name", (spelled, place, EVERY)),
    ]:
        if fails(*run):
            return what
    return None


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    # Stopped from outside, the source is still restored: SIGTERM raises
    # here, and the `finally` above runs.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    programs, said = built()
    if len(programs) != len(TESTS):
        print("FAIL: the tests do not build, and no place can be asked")
        print(said[-2000:])
        return 1
    if (what := noticed_by(programs, "none:0")) is not None:
        print(f"with no place answering wrongly, a test fails: {what}")
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1
    print("baseline: with no place answering wrongly, every test passes", flush=True)

    survivors = 0
    at = [what.split(" in ")[0] for what, *_ in MUTANTS]
    with ThreadPoolExecutor(2) as pool:
        for (what, *_), told in zip(MUTANTS, pool.map(lambda p: noticed_by(programs, p), at)):
            survivors += told is None
            print(f"{what}: " + (f"KILLED ({told} fails)" if told else "SURVIVED"), flush=True)
    stand = {(str(p.relative_to(CORE)), f, ls[n - 1].strip()) for p, ls, n, f in asking()}
    for file, function, line in sorted(set(TOLD_BY_NONE) - stand):
        print(f"{file} in `{function}`: `{line}` is said to be told by none, and stands nowhere")
        survivors += 1
    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
