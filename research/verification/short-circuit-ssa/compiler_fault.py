#!/usr/bin/env python3
"""Change the actual compiler, export its actual SSA, require Lean to reject it.

No build/compile failure is a kill. The mutated compiler must successfully
lower the same corpus. A theorem that the designated output is rejected and
a theorem that an unaffected OR neighbor is accepted must both check.
"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

LOWER = Path("compiler/pw-core/src/backend/lower.rs")
ANCHOR = "                B::And => (right, self.constant(Const::Bool(false), Type::Bool)),"
REPLACEMENT = "                B::And => (self.constant(Const::Bool(false), Type::Bool), right),"


def main():
    root, proof_dir = map(Path, sys.argv[1:])
    rev = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=root, text=True
    ).strip()
    with tempfile.TemporaryDirectory(prefix="pw-ssa-fault-") as tmp:
        tree = Path(tmp)
        with tempfile.TemporaryFile() as archive:
            subprocess.run(["git", "archive", rev], cwd=root, stdout=archive, check=True)
            archive.seek(0)
            subprocess.run(["tar", "-xf", "-", "-C", tmp], stdin=archive, check=True)
        compiler = tree / LOWER
        text = compiler.read_text()
        if text.count(ANCHOR) != 1:
            raise SystemExit("expected exactly one AND lowering anchor")
        compiler.write_text(text.replace(ANCHOR, REPLACEMENT))
        mutant = proof_dir / "Mutant.lean"
        env = {**os.environ, "PLERIS_SSA_ACTUAL": str(mutant)}
        env.pop("PLERIS_SSA_CORRUPTED", None)
        # Reuse dependencies, not compiler evidence: the source tree differs.
        env["CARGO_TARGET_DIR"] = str(root / "target")
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "pw-core", "--test",
             "formal_short_circuit_ssa", "--", "--exact",
             "export_actual_certificates", "--nocapture"],
            cwd=tree, env=env, check=True,
        )
        rows = [line for line in mutant.read_text().splitlines() if line.startswith("theorem ")]
        if len(rows) != 44:
            raise SystemExit("mutant failed to export the whole corpus")

        def get(name):
            hits = [line for line in rows if line.startswith(f"theorem {name} : ")]
            if len(hits) != 1 or not hits[0].endswith(" = true := by decide"):
                raise SystemExit(f"missing actual candidate {name}")
            return hits[0]

        bad = get("actual_Case1").removesuffix(" = true := by decide") + " = false := by decide"
        neighbor = get("actual_Case22")
        witness = proof_dir / "FaultWitness.lean"
        witness.write_text("import Certificate\n" + bad + "\n" + neighbor + "\n")
        # A successful proof of false admission, not a failing proof of true:
        # malformed terms, missing imports, or other errors cannot pass.
        subprocess.run(
            ["lean", "-DwarningAsError=true", witness.name], cwd=proof_dir, check=True
        )
        print(f"{rev}: Lean rejects compiler-mutated Case1 and accepts unchanged OR Case22")


if __name__ == "__main__":
    main()
