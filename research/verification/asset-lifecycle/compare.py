"""Compare two bounded searches. Keep exit codes and counterexamples in the logs."""

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
CASES = {
    "Healthy": None,
    "Replay": "ReplayIncomplete",
    "ByHash": "LiveBytes",
    "MissSlot": "RegistryExact",
}
FLAGS = ["-workers", "1", "-seed", "1", "-fp", "0", "-noGenerateSpecTE"]
SUMMARY = re.compile(
    r"^([\d,]+) states generated, ([\d,]+) distinct states found, "
    r"([\d,]+) states left on queue\.$", re.M
)
CHECKPOINTS = {2: "publish", 4: "share", 6: "dropCopy", 8: "retire",
               12: "republish", 13: "collect"}
NAMES = {1: "old", 2: "new"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def trace(output):
    blocks = re.split(r"^State (\d+):[^\n]*\n", output, flags=re.M)
    states = []
    for number, block in zip(blocks[1::2], blocks[2::2], strict=True):
        require(int(number) == len(states) + 1, "missing state")
        values = dict(re.findall(r"^\s*/\\ (\w+) = (.+)$", block, re.M))
        require({"rows", "counts", "stored", "jobs", "captured", "locked", "step"}
                <= values.keys(), "incomplete trace state")
        states.append(values)
    require(len(states) >= 2, "no counterexample transitions")
    return states


def numbers(value):
    # These finite collections contain only 0, 1 and 2.
    require(re.fullmatch(r"(?:<<[012, ]+>>|\{[012, ]*\})", value), value)
    return [int(n) for n in re.findall(r"[012]", value)]


def reachable(dump, distinct):
    """Ignore discovery order, field order, spacing and set order only."""
    fields = {"rows", "counts", "current", "issued", "retired", "stored", "jobs",
              "staged", "captured", "locked", "step"}
    states = trace(dump)
    result = set()
    for state in states:
        require(state.keys() == fields, "missing or unexpected state variables")
        for field in ("retired", "stored", "jobs"):
            state[field] = str(sorted(numbers(state[field])))
        result.add(tuple(sorted((k, v.replace(" ", "")) for k, v in state.items())))
    require(len(states) == len(result) == distinct, "incomplete or duplicate state dump")
    return result


def compare_states(tlc, candidate):
    if tlc != candidate:
        difference = min(tlc ^ candidate)
        source = "TLC" if difference in tlc else "TLA-ts"
        raise ValueError(f"state seen only by {source}: {dict(difference)}")
    digest = hashlib.sha256(json.dumps(sorted(tlc)).encode()).hexdigest()
    print(f"Matched all {len(tlc)} reachable states. Normalized SHA-256 {digest}")


def replay(states, fixture):
    require([int(s["step"]) for s in states] == list(range(16)), "partial replay")
    observations = []
    for index, name in CHECKPOINTS.items():
        state = states[index]
        rows = numbers(state["rows"])
        require(len(rows) == 4, "unexpected slots")
        refs = [f"{i}:{NAMES[g]}" for i, g in enumerate(rows, 1) if g]
        stored = [NAMES[g] for g in sorted(numbers(state["stored"]))]
        observations.append({"after": name, "refs": refs, "stored": stored})
    require(observations == fixture, f"replay differs from #146: {observations}")
    require(states[9]["locked"] == "TRUE" and states[10]["locked"] == "FALSE"
            and states[12]["captured"] == "1", "lost connection did not leave old target")
    stale, retry, final = states[13:]
    require(numbers(stale["jobs"]) == [1] and stale["captured"] == "0"
            and retry["locked"] == "TRUE" and retry["captured"] == "1"
            and numbers(retry["jobs"]) == [1], "retry must recapture the old job")
    require(final["locked"] == "FALSE" and final["captured"] == "0"
            and not numbers(final["jobs"]) and stale["rows"] == final["rows"]
            and stale["stored"] == final["stored"], "retry must be idempotent")


def validate(case, code, output, fixture):
    expected = CASES[case]
    if expected is None:
        require(code == 0 and "Model checking completed. No error has been found." in output
                and "Error:" not in output, "incomplete search")
        matches = SUMMARY.findall(output)
        require(len(matches) == 1, "missing or ambiguous final statistics")
        generated, distinct, queued = (int(n.replace(",", "")) for n in matches[0])
        require(generated >= distinct > 1 and queued == 0, "empty or truncated search")
        require(distinct == 545, f"unexpected coverage for these bounds: {distinct}")
        return distinct

    require(code == 12 and re.findall(r"^Error: Invariant (.+) is violated\.$", output, re.M)
            == [expected], f"expected a violation of {expected}")
    states = trace(output)
    if case == "Replay":
        replay(states, fixture)
    elif case == "ByHash":
        before, after = states[-2:]
        require(before["captured"] == "1" and before["locked"] == "FALSE"
                and after["captured"] == "0" and after["locked"] == "FALSE"
                and before["rows"] == after["rows"] and 2 in numbers(after["rows"])
                and numbers(before["jobs"]) == numbers(after["jobs"]) == [1]
                and sorted(numbers(before["stored"])) == [1, 2]
                and numbers(after["stored"]) == [1], "wrong cleanup counterexample")
    else:
        rows = numbers(states[-1]["rows"])
        counts = numbers(states[-1]["counts"])
        require(len(rows) == 4 and len(counts) == 2
                and any(rows[i] == rows[i+2] != 0 for i in (0, 1))
                and counts[1] < sum(bool(g) for g in rows[2:]), "wrong count counterexample")


def read(path):
    data = path.read_bytes()
    print(path.name, hashlib.sha256(data).hexdigest())
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jar", type=Path)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--default-engine", action="store_true",
                        help="reproduce the optimized TLA-ts 0.0.22 crash")
    args = parser.parse_args()
    # An explicit maximum selects TLA-ts's ordinary engine. It limits the
    # size of an enumerated set, not the number of reachable states.
    flags = FLAGS if args.default_engine else [*FLAGS, "-maxSetSize", "1000000"]
    print("Checker options", *flags)
    tools = {
        "TLC": ["java", "-XX:+UseParallelGC", "-jar", str(args.jar.resolve())],
        "TLA-ts": ["node", str(args.cli.resolve())],
    }
    fixture = json.loads(read(ROOT.parent / "asset-replay.json"))
    model = read(ROOT / "AssetLifecycle.tla")
    failures = []
    counts = {}
    graphs = {}
    for case in CASES:
        config = read(ROOT / f"{case}.cfg")
        dump = case == "Healthy" and not args.default_engine
        options = [*flags, "-dump", "reachable.dump"] if dump else flags
        for name, command in tools.items():
            label = f"{name} {case}"
            print(f"\n=== {label} ===", flush=True)
            with tempfile.TemporaryDirectory() as work:
                (Path(work) / "AssetLifecycle.tla").write_bytes(model)
                (Path(work) / "AssetLifecycle.cfg").write_bytes(config)
                started = time.monotonic()
                try:
                    proc = subprocess.run(
                        [*command, *options, "AssetLifecycle.tla"], cwd=work, text=True,
                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60,
                        check=False,
                    )
                    print(proc.stdout)
                    print(f"{label} exit={proc.returncode} elapsed={time.monotonic()-started:.3f}s")
                    result = validate(case, proc.returncode, proc.stdout, fixture)
                    if case == "Healthy":
                        counts[name] = result
                        if dump:
                            data = (Path(work) / "reachable.dump").read_text()
                            graphs[name] = reachable(data, result)
                except (OSError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
                    failures.append(f"{label}: {error}")
    print("Completed healthy searches", counts)
    if len(counts) == 2 and len(set(counts.values())) != 1:
        failures.append("distinct state counts disagree")
    if failures:
        raise SystemExit("\n".join(failures))
    if not args.default_engine:
        compare_states(graphs["TLC"], graphs["TLA-ts"])
    print("Both searches completed, matched the six checkpoints and exposed both faults.")


if __name__ == "__main__":
    main()
