#!/usr/bin/env python3
"""Does each test that builds a program hear that the build was refused?

`build::build` answers `Ok` where a backend refused a part of the program,
the refusals beside the rest (`Build::refusals`). A test that reads neither
its refusals nor the part refused passes on a program nobody could run.

One mutant refuses every build. A test that built a program and still passes
is blind to it, and must be one of `REFUSED`: each asserts that a program of
its own is refused. The list is exact both ways, so a new blind test fails
this, and so does a name that no longer belongs. The tests that heard it are
then run on builds nobody refused, and must pass: one red for another reason
has heard nothing.

It asks each test, not each build: one that hears its first build refused
says nothing of its second. CI plans it where this file, its recipe or the
lines it changes do, and every recipe nightly; a new test alone does not.

It builds `pw-core`'s test binaries once and runs them side by side, PW_JOBS
at a time (three, unless told).
"""

import concurrent.futures
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "compiler/pw-core"
BUILD = CORE / "src/build.rs"

ANCHOR = """        use crate::program::{Refusal, Stage};
        let mut out = Vec::new();
"""

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "every build is refused",
        BUILD,
        ANCHOR,
        ANCHOR
        + """        if let Some(to) = std::env::var_os("PW_BUILDS") {
            out.push(Refusal::new(Stage::Component, "planted", "planted".to_string()));
            use std::io::Write;
            let test = std::thread::current().name().unwrap_or("?").to_string();
            std::fs::OpenOptions::new()
                .append(true)
                .open(to)
                .and_then(|mut f| f.write_all(format!("{test}\\n").as_bytes()))
                .expect("PW_BUILDS");
        }
""",
    ),
]

# Each asserts that a program of its own is refused.
REFUSED = {
    "arm_member_reads::a_renamed_block_is_told_by_its_own_name",
    "check_is_build::a_bad_signal_initial_value_is_not_hidden_by_a_page_refusal",
    "check_is_build::a_partial_inspection_plan_cannot_be_written",
    "check_is_build::editing_a_report_cannot_turn_a_refused_plan_into_a_validated_one",
    "computed_holes::a_build_input_a_template_reads_is_no_hosts",
    "computed_rows::what_a_row_does_not_compute_yet_is_refused_by_name",
    "metadata::a_page_s_metadata_reads_no_signal",
    "nested_lists::a_region_that_reads_what_the_browser_does_not_hold_is_refused",
    "nested_lists::a_region_whose_handler_captures_what_the_browser_does_not_hold_is_refused",
    "nested_lists::a_speculated_value_read_in_a_block_no_region_renders_is_refused",
    "optimistic_keys::a_key_left_unnamed_is_a_targets_alone",
    "page_blocks::what_a_row_reads_of_another_query_is_refused",
    "qualified_device::qualified_browser_only_read_still_refuses_unsupported_backend_lowering",
    "server_code_stays_on_the_server::a_handler_answers_no_query",
    "server_code_stays_on_the_server::a_materialization_is_run_by_nothing_that_names_it",
    "server_code_stays_on_the_server::a_resource_is_not_held_by_a_handler",
    "stream_plan::a_stream_inside_a_block_is_not_built_yet",
    "streams_and_resources::a_mounted_resource_does_not_build",
    "titles::a_title_reads_no_signal",
}


def binaries():
    """Each of `pw-core`'s integration test binaries, by its name."""
    r = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pw-core", "--tests", "--no-run", "--message-format=json"],
        cwd=ROOT, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"FAIL: the tests do not build\n{r.stderr[-3000:]}")
    out = {}
    for line in r.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["kind"] == ["test"]:
            out[m["target"]["name"]] = m["executable"]
    return out


def run(name, binary, *args, **env):
    """What each test of one binary said: `ok`, `FAILED` or `ignored`."""
    r = subprocess.run([binary, *args], cwd=CORE, capture_output=True, text=True, env={**os.environ, **env})
    if "test result: " not in r.stdout:
        sys.exit(f"FAIL: {name} said no result\n{r.stderr[-2000:]}")
    return dict(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)", r.stdout, re.M))


def refused(name, binary):
    """The tests of one binary that built a program, each refused, and what
    they said."""
    with tempfile.NamedTemporaryFile() as builds:
        said = run(name, binary, PW_BUILDS=builds.name)
        made = set(pathlib.Path(builds.name).read_text().split("\n")) - {""}
    return {f"{name}::{test}": said.get(test, "a build of no test") for test in made}


def accepted(name, binary, tests):
    """What `tests`, of one binary, say of builds nobody refused."""
    said = run(name, binary, "--exact", *tests)
    return {f"{name}::{test}": said.get(test, "not run") for test in tests}


def main():
    import mutation_baseline  # noqa: F401  (a SIGTERM puts the source back; each test is bounded)
    what, path, anchor, replacement = MUTANTS[0]
    original = path.read_text()
    if original.count(anchor) != 1 or replacement in original:
        print(f"FAIL: ANCHOR NOT FOUND EXACTLY ONCE, OR ALREADY CHANGED, in {path.name}")
        return 1
    try:
        path.write_text(original.replace(anchor, replacement))
        found = binaries()
    finally:
        path.write_text(original)
    with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("PW_JOBS", "3"))) as pool:
        ran = {}
        for said in pool.map(lambda b: refused(*b), sorted(found.items())):
            ran |= said
        heard = {}
        for test in sorted(t for t, said in ran.items() if said == "FAILED"):
            name, test = test.split("::", 1)
            heard.setdefault(name, []).append(test)
        sound = {}
        for said in pool.map(lambda h: accepted(h[0], found[h[0]], h[1]), sorted(heard.items())):
            sound |= said
    passed = {t for t, said in ran.items() if said == "ok"}
    print(f"{len(ran)} tests build a program, of {len(found)} files; {len(passed)} pass where each build is refused")
    wrong = [f"BLIND: {t}" for t in sorted(passed - REFUSED)]
    wrong += [f"LISTED, AND NOT ONE: {t}" for t in sorted(REFUSED - passed)]
    wrong += [f"NEITHER PASSED NOR FAILED ({said}): {t}" for t, said in sorted(ran.items()) if said not in ("ok", "FAILED")]
    wrong += [f"RED WHERE NO BUILD IS REFUSED ({said}): {t}" for t, said in sorted(sound.items()) if said != "ok"]
    for line in wrong:
        print(f"  {line}")
    killed = bool(sound) and not wrong
    print(f"{what}: {'KILLED' if killed else 'SURVIVED'} ({len(sound)} of {len(ran)} tests fail)")
    print(f"{int(killed)} of 1 mutants killed")
    return 0 if killed else 1


if __name__ == "__main__":
    sys.exit(main())
