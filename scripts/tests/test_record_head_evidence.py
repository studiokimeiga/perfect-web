"""ADR-0467 requires a complete green baseline and every mutant's verdict."""
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import ci_plan
import record_head_mutations as records


class RecordHeads(unittest.TestCase):
    def test_changed_program_inputs_require_fresh_evidence(self):
        recipe = ["e14-record-heads"]
        for path in (
            "packages/pw-platform-web/capability.pw", "packages/pw-std/types.pw",
            "examples/lib/new.pw", "examples/domain.pw",
        ):
            with self.subTest(path=path):
                self.assertEqual(ci_plan.recipes_for({path: [(1, 1)]}, 0, recipe), recipe)
        self.assertEqual(ci_plan.recipes_for({"examples/feed/app.pw": [(1, 1)]}, 0, recipe), [])

    def test_report_is_committed_and_planned(self):
        path = "docs/evidence/E14/record-heads.txt"
        body = ci_plan.bodies()["e14-record-heads"]
        self.assertEqual(ci_plan.evidence_files(body), [path])
        report = ci_plan.shown("HEAD", path)
        self.assertIsNotNone(report)
        self.assertTrue(ci_plan.RECORDED_AT.search(report))
        self.assertTrue(records.valid_report(report))
        self.assertFalse(records.valid_report(report.rsplit("mutants killed", 1)[0]))
        self.assertFalse(records.valid_report(report.replace("KILLED", "SURVIVED", 1)))
        self.assertFalse(records.valid_report(report.replace("0 ignored", "1 ignored", 1)))
        self.assertFalse(records.valid_report(report.replace("KILLED (1 of", "KILLED (0 of", 1)))
        self.assertFalse(records.valid_report(report + "memory bound: a process was stopped\n"))
        self.assertIsNone(ci_plan.recorded_commit(report.replace("ci: ", "local: ")))

    def test_stopped_or_incomplete_cargo_run_cannot_kill_a_mutant(self):
        output = "".join(
            f"     Running tests/{target}.rs (target/debug/deps/{target})\n"
            f"test {target} ... FAILED\n"
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
            for target in sorted(records.TARGETS)
        )
        self.assertEqual(records.inventory(101, output), ([(t, t) for t in sorted(records.TARGETS)], 4))
        self.assertIsNone(records.inventory(101, "".join(output.splitlines(keepends=True)[3:])))
        self.assertIsNone(records.inventory(101, output.replace("0 passed; 1 failed", "1 passed; 0 failed", 1)))
        self.assertIsNone(records.inventory(-9, output))
        self.assertIsNone(records.inventory(101, output + "error: could not compile pw-core"))
        self.assertIsNone(records.inventory(0, output))
