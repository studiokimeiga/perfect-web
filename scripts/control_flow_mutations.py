#!/usr/bin/env python3
"""Mutation controls for ADR-0051: an early `return`, `?`, and `for` loops
with `let mut` bindings compile, and the checker says what may be assigned.

Each mutant undoes one piece of the lowering, of an encoder, or of the
checker's rules for assignment, and the tests must then fail.

Run from the repository root; `just e10-control-flow` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
WASM = ROOT / "compiler/pw-core/src/backend/wasm.rs"
JS = ROOT / "compiler/pw-core/src/backend/js_pure.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a name a block binds is still bound after it",
        LOWER,
        """                let value = self.block(body, stmts, expected, span);
                self.locals = scope;
""",
        """                let value = self.block(body, stmts, expected, span);
                let _ = scope;
""",
    ),
    (
        "a block that says nothing is refused",
        LOWER,
        "            None if matches!(expected, None | Some(Type::Unit)) => Lowering::Lowered(self.unit()),\n",
        "",
    ),
    (
        "a `return` does not leave the component's function",
        WASM,
        """                self.ops.push(I::Return);
                let placeholder = match ty {""",
        """                let placeholder = match ty {""",
    ),
    (
        "a `return` leaves without its value",
        WASM,
        """            Instr::Return { result, value, ty } => {
                match self.leave(*value) {
                    Encoding::Encoded(()) => {}
                    other => return other,
                }""",
        """            Instr::Return { result, value, ty } => {
                let _ = value;""",
    ),
    (
        "a module's `return` is dropped",
        JS,
        """                self.line(&format!("return {};", val(*value)));""",
        """                let _ = value;""",
    ),
    (
        "`?` returns its failure without the failure's payload",
        LOWER,
        """            payload: e,
            ty: ret,
        });""",
        """            payload: None,
            ty: ret,
        });""",
    ),
    (
        "a callee that returns early is inlined",
        LOWER,
        "if self.inlining.contains(&callee) || exits_early(callee_body) {",
        "if self.inlining.contains(&callee) || (false && exits_early(callee_body)) {",
    ),
    (
        "a read of a variable is the variable itself",
        LOWER,
        "Some(v) if self.vars.contains(&v) => Lowering::Lowered(self.read(v)),",
        "Some(v) if false => Lowering::Lowered(self.read(v)),",
    ),
    (
        "the component's read is not a copy",
        WASM,
        """                let copy = self.holder(rt);
                match self.move_into(*local, &copy) {
                    Encoding::Encoded(()) => {}
                    other => return other,
                }
                self.held.insert(*result, copy);""",
        """                let _ = rt;
                let same = self.held.get(local).cloned().expect("bound");
                self.held.insert(*result, same);""",
    ),
    (
        "a `for` body runs once",
        WASM,
        """                I::LocalSet(i),
                I::Br(0),
                I::End,
                I::End,
            ]);
            self.held.insert(result, Held::Nothing);
            return Encoding::Encoded(());""",
        """                I::LocalSet(i),
                I::End,
                I::End,
            ]);
            self.held.insert(result, Held::Nothing);
            return Encoding::Encoded(());""",
    ),
    (
        "a module's `for` runs over the first element only",
        JS,
        """self.line(&format!("for (const {} of {xs}) {{", val(params[0])));""",
        """self.line(&format!("for (const {} of {xs}.slice(0, 1)) {{", val(params[0])));""",
    ),
    (
        "a branch that returns keeps its placeholder's type",
        LOWER,
        """            (_, Some(b)) if diverges(&then) => b,""",
        """            (_, Some(b)) if false && diverges(&then) => b,""",
    ),
    (
        "an assignment to a binding that is not `mut` is not refused",
        NAMES,
        "                            self.immutable.push((self.body.expr_span(lhs), n));",
        "                            let _ = n;",
    ),
    (
        "a module-level `let mut` is not assignable",
        NAMES,
        "            mutable: vec![module_mutable.clone(), BTreeSet::new()],",
        "            mutable: vec![BTreeSet::new(), BTreeSet::new()],",
    ),
    (
        "an assignment's value is not related to the binding",
        VALUES,
        "            BinOp::Assign => return self.assignment(id, lhs, rhs),",
        "            BinOp::Assign => return Vec::new(),",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-conformance", "--test", "control_flow"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-conformance", "--test", "computation"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-conformance", "--test", "javascript"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "assignments"],
]


def run_tests():
    """(built, passed, failed) over every test command."""
    built, passed, failed = True, 0, 0
    for cmd in TESTS:
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        out = r.stdout + r.stderr
        m = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if m is None:
            built = False
            continue
        passed += int(m.group(1))
        failed += int(m.group(2))
    return built, passed, failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    built, passed, failed = run_tests()
    print(f"baseline: {passed} passed, {failed} failed")
    if not built or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = run_tests()
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
