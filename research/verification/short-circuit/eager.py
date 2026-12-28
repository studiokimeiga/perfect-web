#!/usr/bin/env python3
"""Check HEAD in a disposable tree. A build failure never counts as a kill."""

from pathlib import Path
import os
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
LOWER = Path("compiler/pw-core/src/backend/lower.rs")
ANCHOR = """            let (then, els) = match op {
                B::And => (right, self.constant(Const::Bool(false), Type::Bool)),"""
TEST = "short_circuit::short_circuit_matches_the_source_interpreter"


def run(tree, fault=None):
    result = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pw-conformance", "--test",
         "javascript", "--", "--exact", TEST, "--nocapture"],
        cwd=tree, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        env={**os.environ, "CARGO_TERM_COLOR": "never"},
    )
    log = result.stdout
    if fault is None:
        ok = (result.returncode == 0 and "1 passed; 0 failed" in log
              and "2100 calls per backend, 418 overflows each" in log)
        marker = "baseline"
    else:
        # A skipped addition for each operator. Expect BOTH engines
        # to overflow, with the source still returning the deciding flag.
        case, flag = {"And": (1, "false"), "Or": (22, "true")}[fault]
        marker = (
            f"both backends vs source logic.Case{case}[Bool({flag}), "
            "S64(9223372036854775807), S64(-9223372036854775808)]: "
            '{"trap":"Int overflow"} vs {"b":' + flag + "}"
        )
        ok = (result.returncode == 101 and "0 passed; 1 failed" in log
              and "shared lowering disagrees with source" in log and marker in log)
    if not ok:
        raise SystemExit(f"expected {marker}\n{log}")
    print(log[-1400:], flush=True)
    print(f"{fault or 'baseline'}: confirmed {marker}", flush=True)


def main():
    rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    print(f"Testing committed source {rev}", flush=True)
    with tempfile.TemporaryDirectory(prefix="pw-logic-") as tmp:
        tree = Path(tmp)
        with tempfile.TemporaryFile() as archive:
            subprocess.run(["git", "archive", rev], cwd=ROOT, stdout=archive, check=True)
            archive.seek(0)
            subprocess.run(["tar", "-xf", "-"], cwd=tree, stdin=archive, check=True)
        path = tree / LOWER
        original = path.read_text()
        if original.count(ANCHOR) != 1:
            raise SystemExit("expected one short-circuit lowering site")
        run(tree)
        for op in ["And", "Or"]:
            # Hoist the right region's instructions in front of the branch.
            # The selected arm still returns the original SSA value.
            eager = f"""            let mut right = right;
            if matches!(op, B::{op}) {{
                self.instrs.append(&mut right.instrs);
            }}
"""
            path.write_text(original.replace(ANCHOR, eager + ANCHOR))
            run(tree, op)


if __name__ == "__main__":
    main()
