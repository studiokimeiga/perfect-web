import json
import unittest

from compare import (ROOT, attest, compare_states, compare_traces, reachable, replay,
                     trace, typed_reachable, validate)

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
/\ current = 2
/\ issued = 2
/\ retired = {1}
/\ staged = 0
State 2: <Collect>
/\ rows = <<0, 2, 0, 0>>
/\ counts = <<1, 0>>
/\ stored = {1}
/\ jobs = {1}
/\ captured = 0
/\ locked = FALSE
/\ step = 0
/\ current = 2
/\ issued = 2
/\ retired = {1}
/\ staged = 0
"""
        validate("ByHash", 12, example, [])
        for changed in (example.replace("stored = {1}", "stored = {2}"),
                        example.replace("stored = {1}", "stored = {}"),
                        example.replace("0, 2, 0, 0", "0, 0, 0, 0", 1),
                        example.replace("jobs = {1}", "jobs = {}")):
            with self.subTest(output=changed), self.assertRaises(ValueError):
                validate("ByHash", 12, changed, [])

    def test_reachable_states_compare_contents_even_when_counts_match(self):
        example = r"""/\ rows = <<0, 0, 0, 0>>
/\ counts = <<0, 0>>
/\ captured = 0
/\ locked = FALSE
/\ step = 0
/\ current = 0
/\ staged = 0
/\ issued = 2
/\ retired = {1, 2}
/\ stored = {1, 2}
/\ jobs = {1, 2}
"""
        other = example.replace("captured = 0", "captured = 1")
        dump = "State 1:\n" + example + "State 2:\n" + other
        shuffled = "State 1:\n" + other + "State 2:\n" + example
        expected = reachable(dump, 2)
        compare_states(expected, reachable(shuffled.replace("{1, 2}", "{2, 1}"), 2))
        with self.assertRaisesRegex(ValueError, "state seen only by"):
            compare_states(expected, reachable(dump.replace("captured = 1", "captured = 2"), 2))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            reachable(dump.replace("captured = 1", "captured = 0"), 2)

    def test_engine_must_be_accepted_not_just_requested(self):
        attest("PLERIS_ENGINE typed\n", "typed")
        attest("PLERIS_ENGINE ordinary\n", "ordinary")
        for invalid in ("", "PLERIS_ENGINE ordinary\n",
                        "PLERIS_ENGINE typed\nPLERIS_ENGINE typed\n"):
            with self.subTest(output=invalid), self.assertRaisesRegex(ValueError, "acceptance"):
                attest(invalid, "typed")
        with self.assertRaisesRegex(ValueError, "evidence"):
            attest("PLERIS_ENGINE typed\n", "typed", captures=True)

    def test_typed_evidence_checks_all_fields_and_completeness(self):
        state = {"rows": "<<0, 0, 0, 0>>", "counts": "<<0, 0>>", "current": "0",
                 "issued": "0", "retired": "{}", "stored": "{}", "jobs": "{}",
                 "staged": "0", "captured": "0", "locked": "FALSE", "step": "0"}
        other = {**state, "staged": "1"}
        def evidence(*states):
            return "\n".join("PLERIS_TYPED_STATE " + json.dumps(s) for s in states)
        expected = typed_reachable(evidence(state, other), 2)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            typed_reachable(evidence(state, state), 2)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            typed_reachable(evidence(state), 2)
        for bad in ({k: v for k, v in other.items() if k != "issued"},
                    {**other, "stored": "{12}"}, {**other, "locked": "false"}):
            with self.subTest(state=bad), self.assertRaises(ValueError):
                typed_reachable(evidence(state, bad), 2)
        with self.assertRaisesRegex(ValueError, "state seen only by"):
            compare_states(expected, typed_reachable(evidence(state, {**other, "issued": "1"}), 2))
        with self.assertRaisesRegex(ValueError, "different trace"):
            compare_traces([state, other], [state, {**other, "issued": "1"}], "Replay", "typed")

    def test_trace_rejects_missing_and_duplicate_fields(self):
        state = {"rows": "<<0, 0, 0, 0>>", "counts": "<<0, 0>>", "current": "0",
                 "issued": "0", "retired": "{}", "stored": "{}", "jobs": "{}",
                 "staged": "0", "captured": "0", "locked": "FALSE", "step": "0"}
        body = "\n".join(f"/\\ {key} = {value}" for key, value in state.items()) + "\n"
        good = "State 1:\n" + body + "State 2:\n" + body
        self.assertEqual(len(trace(good)), 2)
        for bad in (good.replace("/\\ issued = 0\n", "", 1),
                    good.replace("/\\ issued = 0\n", "/\\ issued = 0\n/\\ issued = 1\n", 1)):
            with self.assertRaises(ValueError):
                trace(bad)

    def test_replay_must_reach_the_retry(self):
        with self.assertRaisesRegex(ValueError, "partial replay"):
            replay([{"step": str(i)} for i in range(14)],
                   json.loads((ROOT.parent / "asset-replay.json").read_bytes()))
