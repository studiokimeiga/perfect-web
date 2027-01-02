"""`evidence_counts.py`: an evidence file's mutants are its script's (track
evidence-integrity, finding 2). Read on trees of its own, each with its
control, and held of the repository's own evidence: a disagreement fails
unless a train's push records it again.
"""

import importlib.util
import pathlib
import shutil
import subprocess
import sys
import tempfile
import types
import unittest

SCRIPTS = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SCRIPTS))


def load(name: str):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


counts = load("evidence_counts")
plan = load("ci_plan")

# A script of three mutants, described as the scripts describe theirs: a
# description, and a suite beside it.
X = """\
import pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
MUTANTS = [
    ("a sink is read", "core", ROOT / "src.rs", "a", "b"),
    ("a callee is found by its spelling", "core", ROOT / "src.rs", "c", "d"),
    ("PW1 speaks where PW2 does", "server", ROOT / "src.rs", "e", "f"),
]
"""
# And one of two, whose verdicts a script prints after its stack.
Y = """\
import pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
MUTANTS = [
    ("next-react", "the count is distinct items", ROOT / "store.ts", "g", "h"),
    ("sveltekit", "the count is distinct items", ROOT / "store.ts", "i", "j"),
]
"""
# A script of three mutants run in two parts, each a recipe of its own (the
# integrator's ruling 1, train-10: `e14-refusal` no longer fit a CI job).
Z = """\
import pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
MUTANTS = [
    ("a refusal is not read", "core", ROOT / "src.rs", "a", "b"),
    ("a refusal is not told", "core", ROOT / "src.rs", "c", "d"),
    ("an announcer says nothing", "browser", ROOT / "src.rs", "e", "f"),
]
PARTS = [(0, 2), (2, 3)]
"""
PARTED = (
    "e14-z:\n"
    "    @{ python3 scripts/z_mutations.py --part 1/2; } > docs/evidence/E14/z.txt\n"
    "e14-z-2:\n"
    "    @{ python3 scripts/z_mutations.py --part 2/2; } > docs/evidence/E14/z-2.txt\n"
)
Z1 = (
    "part 1 of 2: mutants 1 to 2 of 3\n"
    "baseline (core): 4 passed, 0 failed\n"
    "a refusal is not read [core]: KILLED (1 of 4 tests fail)\n"
    "a refusal is not told [core]: KILLED (2 of 4 tests fail)\n"
    "2 of 2 mutants killed\n"
)
Z2 = (
    "part 2 of 2: mutants 3 to 3 of 3\n"
    "baseline (browser): 6 passed, 0 failed\n"
    "an announcer says nothing [browser]: KILLED (1 of 6 tests fail)\n"
    "1 of 1 mutants killed\n"
)
RECIPE = (
    "e14-x:\n"
    '    @{ echo "commit: $(git rev-parse HEAD)"; python3 scripts/x_mutations.py; '
    "} > docs/evidence/E14/x.txt\n"
)
BOTH = (
    "e14-both:\n"
    "    @{ python3 scripts/y_mutations.py; python3 scripts/x_mutations.py; "
    "} > docs/evidence/E14/both.txt\n"
)
AGREES = (
    "baseline: 4 passed, 0 failed\n"
    "a sink is read [core]: KILLED (1 of 4 tests fail)\n"
    "a callee is found by its spelling [core]: KILLED (3 of 4 tests fail)\n"
    "PW1 speaks where PW2 does [server]: KILLED (1 of 4 tests fail)\n"
    "3 of 3 mutants killed\n"
)
Y_AGREES = (
    "baseline next-react: 2 passed, 0 failed\n"
    "next-react: the count is distinct items: KILLED (1 of 2 tests fail)\n"
    "sveltekit: the count is distinct items: KILLED (2 of 2 tests fail)\n"
    "2 of 2 mutants killed\n"
)


# **A campaign** (ADR-0389's producers; ADR-0281, amended 2026-11-17): its
# controls, an identifier, a description and its edits each, flattened into
# `MUTANTS` an edit a row; its recipe copies its console's report.
C = """\
import pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTROLS = [
    ("lease-reader", "a preview accepts another reader's lease", [(ROOT / "a.rs", "a", "b"), (ROOT / "b.rs", "c", "d")], []),
    ("live-inspection", "frozen bytes skip the live inspection", [(ROOT / "a.rs", "e", "f")], []),
]
MUTANTS = [(identifier, description, path, anchor, replacement)
           for identifier, description, edits, _ in CONTROLS
           for path, anchor, replacement in edits]
"""
CAMPAIGN_RECIPE = (
    "e14-c:\n"
    '    @bundle="$(mktemp -d docs/evidence/E14/c.XXXXXX)"; report="$bundle/console.txt"; \\\n'
    '     { echo "commit: $(git rev-parse HEAD)"; python3 -m unittest -v scripts/tests/test_c_mutations.py; \\\n'
    '       python3 scripts/c_mutations.py --output "$bundle/campaign"; } > "$report" 2>&1; \\\n'
    '     cp "$report" docs/evidence/E14/c.txt\n'
)
# Its own unit tests print a campaign's lines of a control it does not
# define, before the campaign runs.
C_AGREES = (
    "test_a_kill_is_recorded (scripts.tests.test_c_mutations.C) ... one: KILLED\n"
    "scope=FULL, controls=1/1, valid=True, restored=True\n"
    "ok\n"
    "lease-reader: KILLED\n"
    "live-inspection: KILLED\n"
    "scope=FULL, controls=2/2, valid=True, restored=True\n"
)


class Counts(unittest.TestCase):
    def test_historical_browser_assertion_verdicts_match_frozen_mutants(self):
        module = counts.load(SCRIPTS / "playwright_assertion_mutations.py")
        historical = """expect steps earn kills without native proof: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_missing_native_proof_is_refused (1 assertion methods fail)
old native proof earns a kill: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_stale_native_proof_is_refused (1 assertion methods fail)
browser/API errors are branded as matcher failures: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_closed_browser_is_not_a_comparison (1 assertion methods fail)
negated comparisons lose native proof: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_native_comparisons_messages_and_negation_produce_proof (1 assertion methods fail)
a matcher its page cut short is taken as a comparison: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_crashed_page_is_not_a_comparison (1 assertion methods fail)
a matcher that kept no log of its wait is taken as a comparison: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_a_matcher_that_kept_no_log_is_not_a_comparison (1 assertion methods fail)
native error causes are discarded: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_native_cause_is_preserved_under_proof (1 assertion methods fail)
poll equality uses ordinary numeric equality: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_poll_preserves_object_is_and_completed_mismatches (1 assertion methods fail)
callback exceptions become observed mismatches: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_poll_callback_errors_are_not_assertion_results (1 assertion methods fail)
a final clamped interval restarts the poll callback: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_final_poll_interval_never_restarts_an_early_callback (1 assertion methods fail)
an unfinished callback becomes an observed mismatch: KILLED by scripts.tests.test_browser_assertion_proof.BrowserAssertions.test_pending_poll_callback_is_not_a_mismatch (1 assertion methods fail)
"""
        verdicts = historical.splitlines()
        self.assertEqual(len(verdicts), 11)
        for line, mutant in zip(verdicts, module.MUTANTS, strict=True):
            said = counts.VERDICT.fullmatch(line)
            self.assertIsNotNone(said, line)
            self.assertTrue(counts.names(said.group(1), mutant), line)

    def tree(self, files: dict[str, str]) -> pathlib.Path:
        root = pathlib.Path(tempfile.mkdtemp(prefix="pw-counts-"))
        self.addCleanup(shutil.rmtree, root, True)
        for rel, text in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return root

    def found(self, evidence: str, justfile: str = RECIPE, name: str = "x.txt") -> dict:
        root = self.tree(
            {
                "justfile": justfile,
                "scripts/x_mutations.py": X,
                "scripts/y_mutations.py": Y,
                f"docs/evidence/E14/{name}": evidence,
            }
        )
        return counts.disagreements(root, plan)

    def test_hashed_or_quoted_script_names_are_not_executed_campaigns(self):
        body = RECIPE.replace(
            "python3 scripts/x_mutations.py;",
            "sha256sum scripts/y_mutations.py; "
            "echo 'python3 scripts/y_mutations.py'; "
            "echo python3 scripts/y_mutations.py; "
            "python3 -B scripts/x_mutations.py;",
        )
        self.assertEqual(self.found(AGREES, body), {})
        for invocation in (
            "python3 ./scripts/x_mutations.py",
            "python3 -X dev -W ignore ./scripts/x_mutations.py",
            "python3 -Xdev -Wignore scripts/x_mutations.py",
            "python3 -- scripts/x_mutations.py",
            "python3 -m scripts.x_mutations",
            "env PW_MODE=test python3 scripts/x_mutations.py",
        ):
            recipe = RECIPE.replace("python3 scripts/x_mutations.py", invocation)
            with self.subTest(invocation=invocation):
                self.assertEqual(self.found(AGREES, recipe), {})
                self.assertTrue(self.found("", recipe))
        # The actual second campaign still requires its own evidence block.
        actual = body.replace("python3 -B scripts/x_mutations.py;", "python3 scripts/y_mutations.py; python3 scripts/x_mutations.py;")
        self.assertTrue(self.found(AGREES, actual))
        self.assertEqual(self.found(Y_AGREES + AGREES, actual), {})

    def test_a_method_id_does_not_replace_the_mutant_description(self):
        witness = "GuideProducers.test_a_long_intended_body_assertion_identifier"
        script = X.replace('"core"', repr(witness), 1)
        evidence = AGREES.replace("a sink is read [core]", "a sink is read")
        root = self.tree({"justfile": RECIPE, "scripts/x_mutations.py": script,
                          "docs/evidence/E14/x.txt": evidence})
        self.assertEqual(counts.disagreements(root, plan), {})
        (root / "docs/evidence/E14/x.txt").write_text(evidence.replace("a sink is read:", witness + ":"))
        self.assertTrue(counts.disagreements(root, plan))

    def test_evidence_that_agrees_with_its_script_names_nothing(self):
        self.assertEqual(self.found(AGREES), {})

    def parted(self, z: str = Z, justfile: str = PARTED, z1: str = Z1, z2: str = Z2) -> dict:
        root = self.tree(
            {
                "justfile": justfile,
                "scripts/z_mutations.py": z,
                "docs/evidence/E14/z.txt": z1,
                "docs/evidence/E14/z-2.txt": z2,
            }
        )
        return counts.disagreements(root, plan)

    def test_a_scripts_mutants_split_across_recipes_are_each_counted_in_its_part(self):
        # The integrator's ruling 1 (train-10): `e14-refusal` runs part 1 of
        # its script's mutants and `e14-refusal-2` part 2, each its own count.
        self.assertEqual(self.parted(), {})
        # A part's file that counts the whole script's mutants.
        whole = Z1.replace("2 of 2 mutants killed", "2 of 3 mutants killed")
        self.assertIn(
            "z_mutations.py: counts 3 mutants; its part 1 of 2 holds 2",
            [what for _, _, what in self.parted(z1=whole)["e14-z"]],
        )

    def test_a_scripts_parts_hold_every_mutant_once_each_run_by_a_recipe(self):
        # The floor no mutant falls through: a mutant in no part, a mutant in
        # two, and a part no recipe runs are each named, of each recipe that
        # runs a part.
        gap = Z.replace("PARTS = [(0, 2), (2, 3)]", "PARTS = [(0, 1), (2, 3)]")
        one = Z1.replace("a refusal is not told [core]: KILLED (2 of 4 tests fail)\n", "").replace(
            "2 of 2 mutants killed", "1 of 1 mutants killed"
        )
        self.assertEqual(
            {r: [what for _, _, what in said] for r, said in self.parted(z=gap, z1=one).items()},
            {
                "e14-z": ["z_mutations.py: its parts leave 1 of its 3 mutants to none"],
                "e14-z-2": ["z_mutations.py: its parts leave 1 of its 3 mutants to none"],
            },
        )
        overlap = Z.replace("PARTS = [(0, 2), (2, 3)]", "PARTS = [(0, 2), (1, 3)]")
        two = Z2.replace(
            "an announcer says nothing [browser]",
            "a refusal is not told [core]: KILLED (1 of 6 tests fail)\nan announcer says nothing [browser]",
        ).replace("1 of 1 mutants killed", "2 of 2 mutants killed")
        self.assertEqual(
            {r: [what for _, _, what in said] for r, said in self.parted(z=overlap, z2=two).items()},
            {
                "e14-z": ["z_mutations.py: its parts hold 1 of its 3 mutants twice"],
                "e14-z-2": ["z_mutations.py: its parts hold 1 of its 3 mutants twice"],
            },
        )
        alone = PARTED.split("e14-z-2:")[0]
        self.assertEqual(
            [what for _, _, what in self.parted(justfile=alone)["e14-z"]],
            ["z_mutations.py: part 2 of 2 is run by no recipe"],
        )

    def test_a_count_and_a_verdict_of_a_retired_mutant_are_named(self):
        # As privacy-by-resolution.txt said, of a script that plants three.
        evidence = AGREES.replace(
            "3 of 3 mutants killed\n",
            "the body's label is read by spelling: KILLED (2 of 4 tests fail)\n4 of 4 mutants killed\n",
        )
        self.assertEqual(
            self.found(evidence),
            {
                "e14-x": [
                    ("docs/evidence/E14/x.txt", 6, "x_mutations.py: counts 4 mutants; its script defines 3"),
                    (
                        "docs/evidence/E14/x.txt",
                        5,
                        "x_mutations.py: \"the body's label is read by spelling\" names no mutant of its script",
                    ),
                ]
            },
        )

    def test_a_mutant_named_twice_and_a_verdict_short_are_named(self):
        twice = AGREES.replace(
            "PW1 speaks where PW2 does [server]: KILLED (1 of 4 tests fail)\n",
            "a sink is read [core]: KILLED (1 of 4 tests fail)\n",
        )
        self.assertEqual(
            [what for _, _, what in self.found(twice)["e14-x"]],
            ["x_mutations.py: 'a sink is read [core]' names a mutant named before"],
        )
        short = AGREES.replace("PW1 speaks where PW2 does [server]: KILLED (1 of 4 tests fail)\n", "")
        self.assertEqual(
            [what for _, _, what in self.found(short)["e14-x"]],
            [
                "x_mutations.py: counts 3 mutants above 2 verdicts",
                "x_mutations.py: counts 3 killed; 2 verdicts say KILLED",
            ],
        )

    def test_a_verdict_that_says_what_killed_its_mutant_is_read(self):
        # The guide's script (ADR-0343) says what killed each mutant: a test,
        # the spec, the checker. Until train-10's landing such a verdict was
        # read as none, and the guide's evidence named none of its mutants.
        said = (
            AGREES.replace("[core]: KILLED (1 of 4", "[core]: KILLED by a_test_of_sinks (1 of 4")
            .replace("[core]: KILLED (3 of 4", "[core]: KILLED by the spec (3 of 4")
            .replace("[server]: KILLED (1 of 4 tests fail)", "[server]: KILLED by the checker (PW5048)")
        )
        self.assertEqual(self.found(said), {})
        # The control: a kill that says nothing in parentheses is no verdict.
        bare = said.replace("KILLED by the checker (PW5048)", "KILLED by the checker")
        self.assertEqual(
            [what for _, _, what in self.found(bare)["e14-x"]],
            [
                "x_mutations.py: counts 3 mutants above 2 verdicts",
                "x_mutations.py: counts 3 killed; 2 verdicts say KILLED",
            ],
        )

    def test_a_verdict_that_says_only_killed_is_read(self):
        # A producer's script says `KILLED` and no more (the session reader's).
        said = AGREES.replace("[server]: KILLED (1 of 4 tests fail)", "[server]: KILLED")
        self.assertEqual(self.found(said), {})

    def test_its_killed_are_the_verdicts_that_say_killed(self):
        evidence = AGREES.replace("[server]: KILLED (1 of 4 tests fail)", "[server]: SURVIVED")
        self.assertEqual(
            [what for _, _, what in self.found(evidence)["e14-x"]],
            ["x_mutations.py: counts 3 killed; 2 verdicts say KILLED"],
        )
        # The control: a survivor counted as one disagrees with nothing here
        # (`evidence_survivors.py` names it).
        self.assertEqual(self.found(evidence.replace("3 of 3", "2 of 3")), {})

    def test_two_scripts_blocks_are_read_by_the_mutants_they_name(self):
        self.assertEqual(self.found(Y_AGREES + AGREES, BOTH, "both.txt"), {})
        # A script the recipe runs, whose mutants no block counts.
        self.assertEqual(
            [what for _, _, what in self.found(AGREES, BOTH, "both.txt")["e14-both"]],
            ["counts none of y_mutations.py's mutants, which the recipe runs"],
        )
        # A script's mutants counted twice.
        self.assertEqual(
            [what for _, _, what in self.found(AGREES + AGREES, RECIPE)["e14-x"]],
            ["x_mutations.py's mutants are counted twice"],
        )

    def test_a_description_is_read_beside_its_words_its_suite_and_separators(self):
        x = ("a sink is read", "core", pathlib.Path("src.rs"), "a", "b")
        self.assertTrue(counts.names("a sink is read", x))
        self.assertTrue(counts.names("a sink is read [core]", x))
        # A suite's tag the script works out from the path, not a word.
        self.assertTrue(counts.names("a sink is read [cargo]", x))
        self.assertTrue(counts.names("V1  a sink is read", ("V1", "a sink is read", *x[2:])))
        # A description inside a longer one names nothing.
        self.assertFalse(counts.names("a sink is read by spelling", x))
        self.assertFalse(counts.names("a sink is read twice [core]", x))
        # One description, two stacks: each verdict names its own.
        react = ("next-react", "the count is distinct items", pathlib.Path("s.ts"), "g", "h")
        svelte = ("sveltekit", "the count is distinct items", pathlib.Path("s.ts"), "i", "j")
        self.assertTrue(counts.names("next-react: the count is distinct items", react))
        self.assertFalse(counts.names("next-react: the count is distinct items", svelte))

    def campaign(self, evidence: str) -> dict:
        root = self.tree(
            {
                "justfile": CAMPAIGN_RECIPE,
                "scripts/c_mutations.py": C,
                "docs/evidence/E14/c.txt": evidence,
            }
        )
        return counts.disagreements(root, plan)

    def test_a_campaigns_controls_are_counted_by_their_identifiers(self):
        # Two controls, three edits: the campaign counts its controls, each
        # said by its identifier; its unit tests' lines are no count of it.
        self.assertEqual(self.campaign(C_AGREES), {})
        def whats(found: dict) -> list[str]:
            return [what for _, _, what in found.get("e14-c", [])]

        short = C_AGREES.replace("controls=2/2", "controls=2/3")
        self.assertIn("c_mutations.py: counts 3 mutants; its campaign defines 2", whats(self.campaign(short)))
        # A run that was not whole, valid and restored is counted as none killed.
        whole = "scope=FULL, controls=2/2, valid=True, restored=True"
        for bad in (
            "scope=PARTIAL, controls=2/2, valid=True, restored=True",
            "scope=FULL, controls=2/2, valid=False, restored=True",
            "scope=FULL, controls=2/2, valid=True, restored=False",
        ):
            told = whats(self.campaign(C_AGREES.replace(whole, bad)))
            self.assertIn("c_mutations.py: counts 0 killed; 2 verdicts say KILLED", told, bad)
        failed = C_AGREES.replace("live-inspection: KILLED", "live-inspection: INVALID OR SURVIVED")
        told = whats(self.campaign(failed))
        self.assertIn("c_mutations.py: counts 2 killed; 1 verdicts say KILLED", told)
        # The control that was not killed is a verdict still, of the two.
        self.assertNotIn("c_mutations.py: counts 2 mutants above 1 verdicts", told)
        unknown = C_AGREES.replace("live-inspection: KILLED", "an-other-control: KILLED")
        self.assertTrue(any("names no mutant of its script" in w for w in whats(self.campaign(unknown))))
        # And where the campaign's own count is missing, none of its controls are.
        gone = C_AGREES.replace("scope=FULL, controls=2/2, valid=True, restored=True\n", "")
        self.assertIn("counts none of c_mutations.py's mutants, which the recipe runs", whats(self.campaign(gone)))

    def test_a_campaigns_controls_are_its_identifiers_and_descriptions_alone(self):
        shaped = types.SimpleNamespace(CONTROLS=[
            # identifier, description, edits, expectations
            ("lease-reader", "a preview accepts another reader's lease", [], []),
            # identifier, suite, description, edits (session_command's)
            ("render-actor-cache", "memory", "render operation cache ignores actor generation", []),
        ])
        self.assertEqual(
            counts.controls_of(shaped),
            [
                ("lease-reader", "a preview accepts another reader's lease", None, None, None),
                ("render-actor-cache", "render operation cache ignores actor generation", None, None, None),
            ],
        )
        # head_to_head's integrity controls are no campaign's: prose first.
        prose = types.SimpleNamespace(CONTROLS=[
            ("a run count of one", None, None, ["--stacks", "react"], "fewer than 5"),
            ("one", "two", "three", "four"),
        ])
        self.assertEqual(counts.controls_of(prose), [])

    def test_a_disagreement_fails_unless_a_trains_push_records_it_again(self):
        found = {"e14-x": [("x.txt", 1, "?")], "e14-y": [("y.txt", 1, "?")]}
        self.assertEqual(counts.failing(found, {"e14-x"}), ["e14-y"])
        self.assertEqual(counts.failing(found, {"e14-x", "e14-y"}), [])


class PlannedAgain(unittest.TestCase):
    """Which disagreement a train's push records again, as the planner
    judges the tree here: a git tree of its own, with the planner in it."""

    def git(self, *args: str) -> str:
        return subprocess.run(
            ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", *args],
            cwd=self.root, check=True, capture_output=True, text=True,
        ).stdout.strip()

    def setUp(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="pw-planned-"))
        self.addCleanup(shutil.rmtree, self.root, True)
        (self.root / "scripts").mkdir()
        shutil.copy(SCRIPTS / "ci_plan.py", self.root / "scripts/ci_plan.py")
        (self.root / "scripts/x_mutations.py").write_text(X)
        (self.root / "src.rs").write_text("a c e\n")
        # One recipe that CI runs, one recorded on the development machine.
        local = next(iter(sorted(plan.LOCAL_ONLY)))
        (self.root / "justfile").write_text(
            RECIPE + RECIPE.replace("e14-x:", f"{local}:").replace("x.txt", "local.txt")
        )
        self.local = local
        self.git("init", "-q")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "a script")
        recorded = self.git("rev-parse", "HEAD")
        lying = f"commit: {recorded}\nci: https://example.invalid/run/1 (ubuntu)\n" + AGREES.replace("3 of 3", "4 of 4")
        for name in ("x.txt", "local.txt"):
            path = self.root / "docs/evidence/E14" / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(lying)
        self.git("add", ".")
        self.git("commit", "-q", "-m", "its evidence")
        self.plan = counts.planner(self.root)

    def again(self) -> set[str]:
        return counts.planned_again(["e14-x", self.local], self.root, self.plan)

    def test_evidence_current_in_the_tree_here_is_recorded_again_by_no_plan(self):
        self.assertEqual(self.again(), set())

    def test_evidence_no_run_stamped_is_planned_again(self):
        # A local run's file, committed (the review of the planner's
        # reading, 2026-11-17): its commit line has no run after it, so it
        # is no record, and the recipe CI runs is planned again.
        path = self.root / "docs/evidence/E14/x.txt"
        path.write_text("\n".join(line for line in path.read_text().splitlines() if not line.startswith("ci: ")) + "\n")
        self.git("commit", "-q", "-am", "a local run's evidence")
        self.assertEqual(self.again(), {"e14-x"})

    def test_evidence_whose_script_changed_in_the_tree_here_is_planned_again(self):
        # Not committed yet, as `just ci` runs before a commit.
        script = self.root / "scripts/x_mutations.py"
        script.write_text(script.read_text().replace('    ("PW1 speaks', '    # ("PW1 speaks'))
        # The recipe CI runs is planned again; the one recorded on the
        # development machine is not, whatever its evidence says.
        self.assertEqual(self.again(), {"e14-x"})


class Repository(unittest.TestCase):
    def test_the_repositorys_evidence_agrees_with_its_scripts_or_is_planned_again(self):
        found = counts.disagreements()
        self.assertEqual(counts.failing(found, counts.planned_again(sorted(found))), [])


if __name__ == "__main__":
    unittest.main()
