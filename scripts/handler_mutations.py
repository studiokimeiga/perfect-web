#!/usr/bin/env python3
"""Mutation controls for ADR-0058: handlers that compute.

Each mutant undoes one piece of how a handler's body is lowered, how its
captures are read, how its commands are sent and awaited, or what it refuses,
and the handler tests, which run each module under Node, must then fail.

Run from the repository root; `just e10-handlers-compute` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
JS_PURE = ROOT / "compiler/pw-core/src/backend/js_pure.rs"
JS = ROOT / "compiler/pw-core/src/backend/js.rs"
PURE = ROOT / "compiler/pw-core/src/backend/js_pure.rs"
COMPUTED = ROOT / "compiler/pw-core/src/backend/computed.rs"

# Where the lowering asks what a declaration is: of a callee, and of a name held as a value.
ASKS = """        if let Some(refused) = self.not_compiled_here(decl, &span) {
            return refused;
        }
"""
INLINED = ASKS + "        let Some(body_id) = decl.body else {\n"
HELD = ASKS + "        if crate::backend::intrinsic_binding(decl).is_some()\n"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a captured path is not its value",
        LOWER,
        "            && let Some(Capture { value, .. }) = self.captured.get(&path).copied()",
        "            && let Some(Capture { value, .. }) = None::<Capture>",
    ),
    (
        "a command is sent without its arguments",
        LOWER,
        # Re-anchored by ADR-0157: the command's answer is typed.
        "                command,\n                args: lowered,\n                ty,",
        "                command,\n                args: Vec::new(),\n                ty,",
    ),
    (
        "a command inside a function value is let through",
        LOWER,
        "            if self.in_lambda > 0 || !self.handler {",
        "            if self.in_lambda > 0 {",
    ),
    (
        "a query called from a handler is let through",
        LOWER,
        "            DeclKind::Query => (\n                \"a query answered in the browser\",",
        "            DeclKind::Query if false => (\n                \"a query answered in the browser\",",
    ),
    (
        "a query's body is compiled for the browser",
        LOWER,
        "            _ if !self.internal.borrow().in_browser => return None,\n",
        "            _ => return None,\n",
    ),
    (
        "a command's body is run where it is named",
        LOWER,
        "            DeclKind::Command => (\n                \"a command's body run",
        "            DeclKind::Command if false => (\n                \"a command's body run",
    ),
    (
        "a materialization is run where it is named",
        LOWER,
        "            DeclKind::Materialize => (\n                \"a materialization run",
        "            DeclKind::Materialize if false => (\n                \"a materialization run",
    ),
    (
        "a resource that acquires is called for its own lines",
        LOWER,
        "            DeclKind::Resource if decl.policies.iter().any(is_held) => (",
        "            DeclKind::Resource if false && decl.policies.iter().any(is_held) => (",
    ),
    (
        "a resource that only releases is called for its own lines",
        LOWER,
        "matches!(&*p.name, \"acquire\" | \"release\");",
        "matches!(&*p.name, \"acquire\");",
    ),
    (
        "a resource with no clause is called by nothing",
        LOWER,
        "            DeclKind::Resource if decl.policies.iter().any(is_held) => (",
        "            DeclKind::Resource => (",
    ),
    (
        "a callee and a name given to a list operation are not asked what they are",
        LOWER,
        INLINED,
        INLINED.replace("if let", "if false && let"),
    ),
    (
        "a part that the browser computes is refused twice",
        COMPUTED,
        "        if (computed.iter().filter_map(part)).any(|d| compiled.refuses(d)) {\n",
        "        if (computed.iter().filter_map(part)).any(|d| false && compiled.refuses(d)) {\n",
    ),
    (
        "a name held as a function value is not asked what it is",
        LOWER,
        HELD,
        HELD.replace("if let", "if false && let"),
    ),
    (
        "a handler is compiled as the server's",
        LOWER,
        "        in_browser: true,\n        ..Internal::default()",
        "        in_browser: false,\n        ..Internal::default()",
    ),
    (
        "an optimistic value is compiled as the server's",
        LOWER,
        "        f.internal.borrow_mut().in_browser = true;\n",
        "",
    ),
    (
        "a part the browser computes is compiled as the server's",
        LOWER,
        "        match hole(cx, d, in_browser.contains(d.component_id.as_str())) {",
        "        match hole(cx, d, false) {",
    ),
    (
        "every computed part is compiled as the browser's",
        LOWER,
        "        match hole(cx, d, in_browser.contains(d.component_id.as_str())) {",
        "        match hole(cx, d, true) {",
    ),
    (
        "a step between kept versions is compiled as the server's",
        COMPUTED,
        "lower::function(cx, target.unit, decl, span, true)",
        "lower::function(cx, target.unit, decl, span, false)",
    ),
    (
        "a result with nothing in it is not sent",
        LOWER,
        "            .all(|t| **t == Type::Unit || sendable_within(cx, t, on_the_way)),",
        "            .all(|t| sendable_within(cx, t, on_the_way)),",
    ),
    (
        "nothing is sent as a payload",
        PURE,
        "                [] | [Type::Unit] => format!(\"{{ $case: {wire} }}\"),",
        "                [] => format!(\"{{ $case: {wire} }}\"),",
    ),
    (
        "a captured nothing is built",
        PURE,
        "            if *t == Type::Unit {\n                return Err(format!(\"`{path}`, which",
        "            if false {\n                return Err(format!(\"`{path}`, which",
    ),
    (
        "a captured value read in a function value is not named",
        LOWER,
        "                None if self.out_of_reach.contains(n) => Lowering::Unsupported {",
        "                None if false => Lowering::Unsupported {",
    ),
    (
        # Re-anchored by ADR-0433: an Int is the JSON number it arrives as,
        # and a value the page holds is read as it is, not copied.
        "a value the page holds is copied as it is read",
        JS_PURE,
        "        if !self.outside && self.same_on_wire(ty) && (self.own || !self.holds(ty, &Type::Float)) {\n"
        "            return Ok(expr.to_string());\n        }\n",
        "",
    ),
    (
        "a list a host writes is read as it is, whatever decimals it holds",
        JS_PURE,
        "self.same_on_wire(ty) && (self.own || !self.holds(ty, &Type::Float)) {\n",
        "self.same_on_wire(ty) {\n",
    ),
    (
        "a signal's decimals are read again as numbers",
        JS_PURE,
        "                (self.graphs, self.own) = (true, true);\n",
        "                (self.graphs, self.own) = (true, false);\n",
    ),
    (
        # Re-anchored by ADR-0433: one past 2^53 is a BigInt.
        "an Int past 2^53 is sent as it is",
        JS_PURE,
        'if (typeof v === \\"bigint\\") trap(',
        "if (false) trap(",
    ),
    # ADR-0427: a list of literals is a value of the handler's module.
    (
        "a handler's list of literals is made at each call",
        JS_PURE,
        "                    Some(xs) if !xs.is_empty() => {\n",
        "                    Some(xs) if false => {\n",
    ),
    (
        "the literals a handler's list of its module read are written",
        JS_PURE,
        "        self.line(&format!(\"return {};\", val(*result)));\n        self.unread_dropped();\n        self.unmade_unread()\n    }\n\n    /// An instance's shape",
        "        self.line(&format!(\"return {};\", val(*result)));\n        self.unmade_unread()\n    }\n\n    /// An instance's shape",
    ),
    # The merge of a callee's lists into the handler's module has no control:
    # the inliner copies each callee's first call into the handler, list and
    # all (ADR-0427).
    (
        "an opaque argument is sent as it is held",
        JS_PURE,
        "                Some(Shape::Alias(of)) => self.wire(v, &of),",
        "                Some(Shape::Alias(_)) => Ok(v.to_string()),",
    ),
    (
        "a command is not awaited",
        JS_PURE,
        # Re-anchored by ADR-0157: the answer is bound, then decoded; and by
        # ADR-0173: how it is sent again follows its arguments.
        '"const {answered} = await context.command({}, [{}]{how});"',
        '"const {answered} = context.command({}, [{}]{how});"',
    ),
    (
        "a handler that calls no command is compiled",
        JS,
        # Re-anchored by ADR-0133: a handler may change a signal instead.
        "    if commands.is_empty() && !changes_a_signal {",
        "    if false && commands.is_empty() && !changes_a_signal {",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "handlers"],
    # What answers on the server stays there (ADR-0058, amended 2026-12-31).
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core",
     "--test", "server_code_stays_on_the_server"],
    # What a handler reads of a signal (ADR-0133).
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "signals", "a_signals_float"],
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
