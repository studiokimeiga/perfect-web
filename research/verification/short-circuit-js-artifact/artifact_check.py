"""Bind exact emitted JS module bytes to the actual HIR/SSA certificates.
No JavaScript body is reconstructed from the expected source or SSA.
The Lean decoder consumes the whole literal, including the pinned helpers.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

NAMES = [f"Case{i}" for i in range(42)] + ["Order", "Renamed"]


def balanced(text, opening, closing):
    if not text.startswith(opening):
        raise ValueError(f"expected {opening}: {text}")
    depth = 0
    for i, ch in enumerate(text):
        if ch == opening:
            depth += 1
        elif ch == closing:
            depth -= 1
            if depth == 0:
                return text[: i + 1], text[i + 1 :].strip()
    raise ValueError("unbalanced certificate")


def read_cases(path):
    actual = path.read_text().splitlines()
    assert actual[0] == "import Certificate"
    cases = {}
    for line in actual[1:]:
        match = re.fullmatch(
            r"theorem actual_(\w+) : Pleris\.Certificate\.validate (.+) = true := by decide",
            line,
        )
        if not match:
            raise ValueError(f"unsupported certificate: {line}")
        name, args = match.groups()
        assert name not in cases
        p, tail = balanced(args, "⟨", "⟩")
        e, tail = balanced(tail, "(", ")")
        c, tail = balanced(tail, "(", ")")
        assert not tail
        cases[name] = (line, p, e, c)
    assert set(cases) == set(NAMES)
    return cases


def literal(text):
    # These compiler modules have an ASCII-only closed grammar. Reject
    # unprintable bytes rather than silently normalizing or escaping them.
    assert text.isascii() and all(ch == "\n" or 32 <= ord(ch) < 127 for ch in text)
    return "[" + ", ".join(str(ord(ch)) for ch in text) + "]"


def regex_change(pattern, replacement, text):
    mutated, n = re.subn(pattern, replacement, text, count=1, flags=re.MULTILINE)
    assert n == 1 and mutated != text, pattern
    return mutated


def mutation(out, label, text, p, c, decodes):
    out.append(f"def mutant_{label} : Bytes := {literal(text)}")
    out.append(
        f"theorem reject_{label} : matchesArtifact {literal('logic.Case1')} "
        f"mutant_{label} {p} {c} = false := by decide"
    )
    if decodes:
        out.append(
            f"example : (decode {literal('logic.Case1')} mutant_{label}).isSome = true := by decide"
        )
    else:
        out.append(f"example : decode {literal('logic.Case1')} mutant_{label} = none := by decide")


def baseline(cases, artifacts, proof_dir):
    assert {p.name for p in artifacts.iterdir()} == {f"{n}.mjs" for n in NAMES}
    out = ["import JsArtifact", "open Pleris Pleris.Certificate Pleris.Certificate.JsArtifact",
           "set_option maxRecDepth 100000", "set_option maxHeartbeats 50000000"]
    manifest = {}
    for name in NAMES:
        line, p, e, c = cases[name]
        data = (artifacts / f"{name}.mjs").read_bytes()
        text = data.decode("ascii")
        manifest[name] = hashlib.sha256(data).hexdigest()
        out.extend([
            line,
            f"def js_{name} : Bytes := {literal(text)}",
            f"theorem actual_{name}_jsMatch : matchesArtifact {literal('logic.' + name)} js_{name} {p} {c} = true := by decide",
            f"theorem actual_{name}_jsSound (ρ : Env) : decodedExecution {literal('logic.' + name)} js_{name} ρ "
            f"= some ((eval ρ {e}).map Raw.Concrete.bool) := "
            f"artifactSound {literal('logic.' + name)} js_{name} {p} {e} {c} ρ actual_{name}_jsMatch actual_{name}",
            f"#print axioms actual_{name}_jsSound",
        ])
    # Mutate the actual exported Case1 bytes, not a fabricated sample.
    _, p, _, c = cases["Case1"]
    original = (artifacts / "Case1.mjs").read_bytes().decode("ascii")
    head, body = original.split("export function run(", 1)
    body = "export function run(" + body
    flag, x, y = [int(n) for n in re.findall(r"\d+", p)]
    mutation(out, "wrong_operand", head + regex_change(
        rf"add\(v{x}, (v\d+)\)", rf"add(v{y}, \1)", body), p, c, True)
    mutation(out, "wrong_return", head + regex_change(
        r"^  return v\d+;$", f"  return v{flag};", body), p, c, True)
    mutation(out, "wrong_condition", head + regex_change(
        rf"if \(v{flag}\)", f"if (v{x})", body), p, c, True)
    mutation(out, "wrong_comparison", head + regex_change(
        r"(const v\d+ = v\d+) > (v\d+;)", r"\1 < \2", body), p, c, False)
    mutation(out, "wrong_yield", head + regex_change(
        r"^(    )v\d+( = v\d+;)$", rf"\1v{flag}\2", body), p, c, False)
    mutation(out, "changed_helper", regex_change(
        r"BigInt\.asIntN\(64, v\)", "BigInt.asIntN(63, v)", original), p, c, False)
    mutation(out, "extra_statement", original + "export const unexpected = 0;\n", p, c, False)
    header = head.split("\n\n", 1)[0] + "\n\n"
    assert head != header
    mutation(out, "missing_helper", header + body, p, c, False)
    (proof_dir / "Instances.lean").write_text("\n".join(out) + "\n", encoding="utf-8")
    (proof_dir / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

    # Source oracle, never derived from the emitted JavaScript. Cross the
    # canonical Number/BigInt representation boundary and signed i64 limits.
    expressions = ",\n  ".join(f'("{name}", {cases[name][2]})' for name in NAMES)
    oracle = """import ShortCircuit
open Pleris
set_option maxRecDepth 10000
set_option maxHeartbeats 20000000
def jsCases : List (String × Expr) := [
  """ + expressions + """]
def jsOracle : IO Unit := do
  let values : List Int := [-9223372036854775808, -9223372036854775807,
    -9007199254740993, -9007199254740992, -9007199254740991,
    -1, 0, 1, 9007199254740991, 9007199254740992, 9007199254740993,
    9223372036854775806, 9223372036854775807]
  let mut args : List Env := []
  for flag in [false, true] do
    for x in values do
      for y in values do
        args := args ++ [⟨flag, x, y⟩]
        IO.println s!"I\\t{flag}\\t{x}\\t{y}"
  for (name, expr) in jsCases do
    let results := String.join (args.map fun ρ => mark (eval ρ expr))
    IO.println s!"O\\t{name}\\t{results}"
#eval jsOracle
"""
    (proof_dir / "Oracle.lean").write_text(oracle, encoding="utf-8")


def compiler_fault(root, proof_dir, actual, artifacts, cases):
    # Build a real encoder mutant in a disposable git archive. Never
    # accept build failure, changed source/SSA, or missing output as a kill.
    rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    with tempfile.TemporaryDirectory(prefix="pw-js-artifact-fault-") as tmp:
        tree = Path(tmp)
        with tempfile.TemporaryFile() as archive:
            subprocess.run(["git", "archive", rev], cwd=root, stdout=archive, check=True)
            archive.seek(0)
            subprocess.run(["tar", "-xf", "-", "-C", tmp], stdin=archive, check=True)
        compiler = tree / "compiler/pw-core/src/backend/js_pure.rs"
        original = compiler.read_text()
        anchor = '(Type::Int, BinaryOp::Add) => format!("{}({a}, {b})", self.uses("add")),'
        replacement = '(Type::Int, BinaryOp::Add) => format!("{}({a}, {a})", self.uses("add")),'
        assert original.count(anchor) == 1
        compiler.write_text(original.replace(anchor, replacement))
        mutant = proof_dir / "Mutant.lean"
        emitted = proof_dir / "mutant-js"
        env = {**os.environ, "PLERIS_SSA_ACTUAL": str(mutant), "PLERIS_JS_ARTIFACTS": str(emitted)}
        env.pop("PLERIS_SSA_CORRUPTED", None)
        env["CARGO_TARGET_DIR"] = str(root / "target")
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "pw-core", "--test",
             "formal_short_circuit_ssa", "--", "--exact", "export_actual_certificates", "--nocapture"],
            cwd=tree, env=env, check=True,
        )
        assert mutant.read_bytes() == actual.read_bytes(), "encoder mutation changed the SSA evidence"
        assert {p.name for p in emitted.iterdir()} == {f"{n}.mjs" for n in NAMES}
        out = ["import JsArtifact", "open Pleris Pleris.Certificate Pleris.Certificate.JsArtifact",
           "set_option maxRecDepth 100000", "set_option maxHeartbeats 50000000"]
        for name, expected in [("Case1", "false"), ("Case0", "true")]:
            _, p, _, c = cases[name]
            data = (emitted / f"{name}.mjs").read_bytes()
            before = (artifacts / f"{name}.mjs").read_bytes()
            assert (data == before) == (expected == "true")
            out.append(f"def emitted_{name} : Bytes := {literal(data.decode('ascii'))}")
            out.append(f"example : (decode {literal('logic.' + name)} emitted_{name}).isSome = true := by decide")
            out.append(f"theorem encoder_{name} : matchesArtifact {literal('logic.' + name)} emitted_{name} {p} {c} = {expected} := by decide")
        witness = proof_dir / "EncoderFault.lean"
        witness.write_text("\n".join(out) + "\n", encoding="utf-8")
        subprocess.run(["lean", "-DwarningAsError=true", witness.name], cwd=proof_dir, check=True)
        print(f"{rev}: actual JS-only add-operand encoder fault rejected, unchanged SSA and Case0 accepted")


def main():
    mode, root, proof_dir, actual, artifacts = sys.argv[1:]
    root, proof_dir, actual, artifacts = map(Path, (root, proof_dir, actual, artifacts))
    cases = read_cases(actual)
    if mode == "baseline":
        baseline(cases, artifacts, proof_dir)
    elif mode == "fault":
        compiler_fault(root, proof_dir, actual, artifacts, cases)
    else:
        raise ValueError(mode)


if __name__ == "__main__":
    main()
