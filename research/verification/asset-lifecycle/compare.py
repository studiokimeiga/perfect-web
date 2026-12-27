"""Compare TLC and both TLA-ts tiers on the same bounded model."""

import argparse
import hashlib
import json
import os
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
FIELDS = {"rows", "counts", "current", "issued", "retired", "stored", "jobs",
          "staged", "captured", "locked", "step"}
SET_FIELDS = {"retired", "stored", "jobs"}
LIMIT = ["-maxSetSize", "1000000"]
ENGINE = re.compile(r"^PLERIS_ENGINE (\w+)$", re.M)
STATE_PREFIX = "PLERIS_TYPED_STATE "



def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_fields(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate state variable")
    return result


def trace(output):
    blocks = re.split(r"^State (\d+):[^\n]*\n", output, flags=re.M)
    states = []
    for number, block in zip(blocks[1::2], blocks[2::2], strict=True):
        require(int(number) == len(states) + 1, "missing state")
        values = unique_fields(re.findall(r"^\s*/\\ (\w+) = (.+)$", block, re.M))
        normalize(values)
        states.append(values)
    require(len(states) >= 2, "no counterexample transitions")
    return states


def numbers(value):
    # These finite collections contain only 0, 1 and 2.
    match = re.fullmatch(r"(<<|\{)([012, ]*)(>>|\})", value)
    require(match is not None, f"invalid collection: {value}")
    left, members, right = match.groups()
    require((left, right) in {("<<", ">>"), ("{", "}")}, value)
    tokens = [token.strip() for token in members.split(",")] if members.strip() else []
    require(all(token in {"0", "1", "2"} for token in tokens), value)
    result = [int(token) for token in tokens]
    if left == "{":
        require(len(set(result)) == len(result), "duplicate set element")
    return result


def normalize(state):
    require(state.keys() == FIELDS, "missing or unexpected state variables")
    require(all(isinstance(value, str) for value in state.values()), "non-string state value")
    state = dict(state)
    for field in SET_FIELDS:
        require(state[field].startswith("{"), f"{field} is not a set")
        state[field] = str(sorted(numbers(state[field])))
    for field, size in (("rows", 4), ("counts", 2)):
        require(state[field].startswith("<<") and len(numbers(state[field])) == size,
                f"invalid {field}")
    require(state["locked"] in {"TRUE", "FALSE"}, "invalid locked flag")
    for field in FIELDS - SET_FIELDS - {"rows", "counts", "locked"}:
        require(re.fullmatch(r"\d+", state[field]), f"invalid scalar {field}")
    return tuple(sorted((k, v.replace(" ", "")) for k, v in state.items()))


def state_set(states, distinct):
    result = {normalize(state) for state in states}
    require(len(states) == len(result) == distinct, "incomplete or duplicate state dump")
    return result


def reachable(dump, distinct):
    """Ignore discovery order, field order, spacing and set order only."""
    return state_set(trace(dump), distinct)


def typed_reachable(output, distinct):
    states = [json.loads(line[len(STATE_PREFIX):], object_pairs_hook=unique_fields)
              for line in output.splitlines() if line.startswith(STATE_PREFIX)]
    return state_set(states, distinct)


def attest(output, expected, captures=False):
    markers = ENGINE.findall(output)
    require(markers == ([expected] if expected else []),
            f"engine acceptance mismatch: expected {expected}, got {markers}")
    require(any(line.startswith(STATE_PREFIX) for line in output.splitlines()) == captures,
            "unexpected or missing typed state evidence")


def compare_states(tlc, candidate, name="TLA-ts"):
    if tlc != candidate:
        difference = min(tlc ^ candidate)
        source = "TLC" if difference in tlc else name
        raise ValueError(f"state seen only by {source}: {dict(difference)}")
    digest = hashlib.sha256(json.dumps(sorted(tlc)).encode()).hexdigest()
    print(f"{name}: matched all {len(tlc)} reachable states. Normalized SHA-256 {digest}")


def compare_traces(reference, candidate, case, name):
    # Replay is deterministic. The injected faults can have different valid
    # shortest witnesses; each has already passed the independent fault oracle.
    left, right = list(map(normalize, reference)), list(map(normalize, candidate))
    if left == right:
        print(f"{name} {case}: all {len(left)} trace states matched")
        return
    first = next((i for i, (a, b) in enumerate(zip(left, right), 1) if a != b),
                 min(len(left), len(right)) + 1)
    message = f"{name} {case}: different trace at state {first} ({len(left)} vs {len(right)} states)"
    require(case != "Replay", message)
    print(message + "; both independently validated the expected fault")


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
    return states


def read(path):
    data = path.read_bytes()
    print(path.name, hashlib.sha256(data).hexdigest())
    return data


def invoke(label, command, options, model, config, evidence, dump=False):
    print(f"\n=== {label} ===", flush=True)
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        (work / "AssetLifecycle.tla").write_bytes(model)
        (work / "AssetLifecycle.cfg").write_bytes(config)
        env = dict(os.environ)
        env.pop("PLERIS_TYPED_EVIDENCE", None)
        # Keep the Node compile cache from favoring later invocations.
        env["NODE_DISABLE_COMPILE_CACHE"] = "1"
        if evidence:
            env["PLERIS_TYPED_EVIDENCE"] = evidence
        started = time.monotonic()
        try:
            proc = subprocess.run(
                [*command, *options, "AssetLifecycle.tla"], cwd=work, env=env, text=True,
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60, check=False,
            )
        except subprocess.TimeoutExpired as error:
            print(error.stdout or "")
            raise
        elapsed = time.monotonic() - started
        print(proc.stdout)
        print(f"{label} exit={proc.returncode} elapsed={elapsed:.3f}s", flush=True)
        data = (work / "reachable.dump").read_text() if dump and proc.returncode == 0 else None
        return proc.returncode, proc.stdout, data, elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jar", type=Path)
    parser.add_argument("cli", type=Path, help="instrumented build from the pinned commit")
    args = parser.parse_args()
    java = ["java", "-XX:+UseParallelGC", "-jar", str(args.jar.resolve())]
    node = ["node", str(args.cli.resolve())]
    tools = {
        "TLC": (java, LIMIT, None),
        "TLA-ts ordinary": (node, LIMIT, "ordinary"),
        "TLA-ts typed": (node, [], "typed"),
    }
    fixture = json.loads(read(ROOT.parent / "asset-replay.json"))
    model = read(ROOT / "AssetLifecycle.tla")
    failures, graphs, times, results = [], {}, {}, {}
    for case in CASES:
        config = read(ROOT / f"{case}.cfg")
        traces = {}
        for name, (command, flags, engine) in tools.items():
            label = f"{name} {case} timed"
            try:
                # Identical inputs and worker/seed/fp; no dump or per-state
                # capture for any timing. The typed tier requires no explicit limit.
                code, output, _, elapsed = invoke(label, command, [*FLAGS, *flags],
                                                   model, config, "marker" if engine else None)
                attest(output, engine)
                result = validate(case, code, output, fixture)
                times[name, case] = elapsed
                results[name, case] = result
                if case != "Healthy":
                    traces[name] = result
            except (OSError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
                failures.append(f"{label}: {error}")
            if case != "Healthy":
                continue

            label = f"{name} {case} evidence (untimed)"
            try:
                typed = engine == "typed"
                options = [*FLAGS, *flags] if typed else [*FLAGS, *flags, "-dump", "reachable.dump"]
                evidence = "states" if typed else "marker" if engine else None
                code, output, dump, _ = invoke(label, command, options, model, config, evidence,
                                                dump=not typed)
                attest(output, engine, captures=typed)
                distinct = validate(case, code, output, fixture)
                if (name, case) in results:
                    require(distinct == results[name, case], "timed/evidence coverage differs")
                graphs[name] = typed_reachable(output, distinct) if typed else reachable(dump, distinct)
            except (OSError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
                failures.append(f"{label}: {error}")

        if case != "Healthy" and "TLC" in traces:
            for name in ("TLA-ts ordinary", "TLA-ts typed"):
                if name in traces:
                    try:
                        compare_traces(traces["TLC"], traces[name], case, name)
                    except ValueError as error:
                        failures.append(str(error))

    if "TLC" in graphs:
        for name in ("TLA-ts ordinary", "TLA-ts typed"):
            if name in graphs:
                try:
                    compare_states(graphs["TLC"], graphs[name], name)
                except ValueError as error:
                    failures.append(str(error))

    print("\nWall-time seconds (one run, includes startup; no state capture)")
    print("Case | TLC | TLA-ts ordinary | TLA-ts typed")
    for case in CASES:
        print(case, *(f"{times[name, case]:.3f}" if (name, case) in times else "FAILED"
                      for name in tools), sep=" | ")
    if failures:
        raise SystemExit("\n".join(failures))
    require(len(graphs) == 3 and len(times) == len(CASES) * 3, "missing comparison evidence")
    print("All three searches completed, matched reachable states and replay, and exposed both faults.")


if __name__ == "__main__":
    main()
