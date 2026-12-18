import json
import unittest

from compare import ROOT, replay, validate

SUCCESS = """Model checking completed. No error has been found.
1,734 states generated, 545 distinct states found, 0 states left on queue.
"""


class ComparisonTests(unittest.TestCase):
    def test_complete_search(self):
        self.assertEqual(validate("Healthy", 0, SUCCESS, []), 545)

    def test_empty_partial_or_failed_search(self):
        for code, output in ((0, ""), (1, SUCCESS), (0, SUCCESS.replace("0 states", "1 states")),
                             (0, SUCCESS.replace("545 distinct", "544 distinct")),
                             (0, SUCCESS.replace("1,734 states", "Progress(1) 1,734 states"))):
            with self.subTest(code=code, output=output), self.assertRaises(ValueError):
                validate("Healthy", code, output, [])

    def test_a_failure_is_not_automatically_a_counterexample(self):
        for code, output in ((11, "Error: Deadlock reached."),
                             (12, "Error: Invariant RegistryExact is violated."),
                             (12, "Error: Invariant LiveBytes is violated.\nState 1: <Init>")):
            with self.subTest(code=code, output=output), self.assertRaises(ValueError):
                validate("ByHash", code, output, [])

    def test_wrong_hash_must_destroy_the_live_replacement(self):
        example = r"""Error: Invariant LiveBytes is violated.
State 1: <Before>
/\ rows = <<0, 2, 0, 0>>
/\ counts = <<1, 0>>
/\ stored = {1, 2}
/\ jobs = {1}
/\ captured = 1
/\ locked = FALSE
/\ step = 0
State 2: <Collect>
/\ rows = <<0, 2, 0, 0>>
/\ counts = <<1, 0>>
/\ stored = {1}
/\ jobs = {1}
/\ captured = 0
/\ locked = FALSE
/\ step = 0
"""
        validate("ByHash", 12, example, [])
        for changed in (example.replace("stored = {1}", "stored = {2}"),
                        example.replace("stored = {1}", "stored = {}"),
                        example.replace("0, 2, 0, 0", "0, 0, 0, 0", 1),
                        example.replace("jobs = {1}", "jobs = {}")):
            with self.subTest(output=changed), self.assertRaises(ValueError):
                validate("ByHash", 12, changed, [])

    def test_replay_must_reach_the_retry(self):
        with self.assertRaisesRegex(ValueError, "partial replay"):
            replay([{"step": str(i)} for i in range(14)],
                   json.loads((ROOT.parent / "asset-replay.json").read_bytes()))
