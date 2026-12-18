"""Compare two bounded searches. Keep exit codes and counterexamples in the logs."""

import hashlib
import json
import re
import subprocess
import sys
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
               12: "republish", 15: "collect"}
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
    require(numbers(states[13]["jobs"]) == [1] and numbers(states[13]["stored"]) == [2]
            and not numbers(states[15]["jobs"]), "stale cleanup or retry disagrees")


def validate(case, code, output, fixture):
    expected = CASES[case]
    if expected is None:
        require(code == 0 and "Model checking completed. No error has been found." in output
                and "Error:" not in output, "incomplete search")
        matches = SUMMARY.findall(output)
        require(len(matches) == 1, "missing or ambiguous final statistics")
        generated, distinct, queued = (int(n.replace(",", "")) for n in matches[0])
        require(generated >= distinct > 1 and queued == 0, "empty or truncated search")
        return distinct

    require(code == 12 and re.findall(r"^Error: Invariant (.+) is violated\.$", output, re.M)
            == [expected], f"expected a violation of {expected}")
    states = trace(output)
    if case == "Replay":
        replay(states, fixture)
    elif case == "ByHash":
        before, after = states[-2:]
        require(before["captured"] == "1" and before["locked"] == "FALSE"
                and 2 in numbers(before["stored"]) and 2 in numbers(after["rows"])
                and 2 not in numbers(after["stored"]), "wrong cleanup counterexample")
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


def main(jar, cli):
    tools = {
        "TLC": ["java", "-XX:+UseParallelGC", "-jar", str(Path(jar).resolve())],
        "TLA-ts": ["node", str(Path(cli).resolve())],
    }
    fixture = json.loads(read(ROOT.parent / "asset-replay.json"))
    model = read(ROOT / "AssetLifecycle.tla")
    failures = []
    counts = {}
    for case in CASES:
        config = read(ROOT / f"{case}.cfg")
        for name, command in tools.items():
            label = f"{name} {case}"
            print(f"\n=== {label} ===", flush=True)
            with tempfile.TemporaryDirectory() as work:
                (Path(work) / "AssetLifecycle.tla").write_bytes(model)
                (Path(work) / "AssetLifecycle.cfg").write_bytes(config)
                started = time.monotonic()
                try:
                    proc = subprocess.run(
                        [*command, *FLAGS, "AssetLifecycle.tla"], cwd=work, text=True,
                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60,
                        check=False,
                    )
                    print(proc.stdout)
                    print(f"{label} exit={proc.returncode} elapsed={time.monotonic()-started:.3f}s")
                    result = validate(case, proc.returncode, proc.stdout, fixture)
                    if case == "Healthy":
                        counts[name] = result
                except (OSError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
                    failures.append(f"{label}: {error}")
    print("Completed healthy searches", counts)
    if len(counts) == 2 and len(set(counts.values())) != 1:
        failures.append("distinct state counts disagree")
    if failures:
        raise SystemExit("\n".join(failures))
    print("Both searches completed, matched the six checkpoints and exposed both faults.")


if __name__ == "__main__":
    main(*sys.argv[1:])
