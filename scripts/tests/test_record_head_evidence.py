"""ADR-0467 requires a complete green baseline and every mutant's verdict."""
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import ci_plan
import evidence_counts
import record_head_mutations as records


def valid_report(report):
    if "produced by: just e14-record-heads\n" not in report or not ci_plan.RECORDED_AT.search(report):
        return False
    baseline, _, controls = report.partition("== mutation controls")
    inventory = records.inventory(0, baseline)
    if not inventory or f"baseline: {len(inventory[0])} passed, 0 failed\n" not in controls:
        return False
    blocks = evidence_counts.blocks(controls)
    if len(blocks) != 1:
        return False
    _, killed, total, verdicts = blocks[0]
    return killed == total and not evidence_counts.disagree(records.MUTANTS, killed, total, verdicts)


class RecordHeads(unittest.TestCase):
    def test_report_is_committed_and_planned(self):
        path = "docs/evidence/E14/record-heads.txt"
        body = ci_plan.bodies()["e14-record-heads"]
        self.assertEqual(ci_plan.evidence_files(body), [path])
        report = ci_plan.shown("HEAD", path)
        self.assertIsNotNone(report)
        self.assertTrue(valid_report(report))
        self.assertFalse(valid_report(report.rsplit("mutants killed", 1)[0]))
        self.assertFalse(valid_report(report.replace("KILLED", "SURVIVED", 1)))
        self.assertFalse(valid_report(report.replace("0 ignored", "1 ignored", 1)))
        self.assertFalse(valid_report(report.replace("commit: ", "commit: dirty ")))
        if ci_plan.recorded_commit(report) is None:
            self.assertIn("e14-record-heads", ci_plan.stale(["e14-record-heads"], "HEAD"))

    def test_stopped_or_incomplete_cargo_run_cannot_kill_a_mutant(self):
        output = "".join(
            f"Running tests/{target}.rs (target/debug/deps/{target})\n"
            f"test {target} ... FAILED\n"
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
            for target in sorted(records.TARGETS)
        )
        self.assertEqual(records.inventory(101, output), (sorted(records.TARGETS), 4))
        self.assertIsNone(records.inventory(101, output[output.index("Running tests/", 1):]))
        self.assertIsNone(records.inventory(-9, output))
        self.assertIsNone(records.inventory(101, output + "error: could not compile pw-core"))
        self.assertIsNone(records.inventory(0, output))
