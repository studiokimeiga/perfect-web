#!/usr/bin/env python3
"""Mutation controls for ADR-0048: a read names a member its value's type has.

Each mutant undoes one piece of the member relation, the rule for an opaque
type's `.value`, the reading of an optional's contents, the one-finding
deduplication, a rule that follows a member as it does a call, or what a
handler and a view are given of one (amended 2026-12-31; ADR-0217), and the
member tests must then fail.

Run from the repository root; `just e10-members` records the output. The
source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
VALUES = ROOT / "compiler/pw-core/src/values.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
EFFECTS = ROOT / "compiler/pw-core/src/effects.rs"
PREDICATES = ROOT / "compiler/pw-core/src/predicates.rs"
LAYOUT = ROOT / "compiler/pw-core/src/layout.rs"
PAGES = ROOT / "compiler/pw-core/src/page_values.rs"
TEMPLATE = ROOT / "compiler/pw-core/src/template_ir.rs"
SPECULATION = ROOT / "compiler/pw-core/src/backend/speculation.rs"
CONTRACT = ROOT / "compiler/pw-core/src/contract.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "no member relation is recorded",
        VALUES,
        "Expr::Field { base, name } => out.extend(self.member(id, *base, name)),",
        "Expr::Field { .. } => {}",
    ),
    (
        "every known type has every member",
        VALUES,
        "            Some(r) if self.sigs.member_by_in(self.module(), r, name).is_some() => Outcome::Agree,\n",
        "            Some(_) if true => Outcome::Agree,\n",
    ),
    (
        "a declaration taking the type is not a member",
        VALUES,
        "            Some(r) if self.sigs.member_by_in(self.module(), r, name).is_some() => Outcome::Agree,\n",
        # Only a record's fields: a field's signature is defined by the type,
        # which has no callable signature of its own.
        "            Some(r) if self.sigs.member_by_in(self.module(), r, name).is_some_and(|s| self.sigs.by_def(s.definition).is_none()) => Outcome::Agree,\n",
    ),
    (
        "a unit on a number is read as a member",
        VALUES,
        """            || matches!(
                self.body.expr(base),
                Expr::Literal(Literal::Int(_) | Literal::Float(_))
            )
        {
            return None;
        }
        let receiver = self.of(base);
        let outcome = match receiver.receiver() {""",
        """        {
            return None;
        }
        let receiver = self.of(base);
        let outcome = match receiver.receiver() {""",
    ),
    (
        "a module path is recorded as a member",
        VALUES,
        """        if self.resolves_as_path(id)
            || matches!(
                self.body.expr(base),""",
        """        if false
            || matches!(
                self.body.expr(base),""",
    ),
    (
        "an opaque type's value is readable from any module",
        VALUES,
        "                Some((def, _)) if def.unit == self.at => Outcome::Agree,\n",
        "                Some((_def, _)) => Outcome::Agree,\n",
    ),
    (
        "an opaque type's value is refused in its own module",
        VALUES,
        "                Some((def, _)) if def.unit == self.at => Outcome::Agree,\n",
        "",
    ),
    (
        "an opaque type's value has no type",
        VALUES,
        """            return match self.representation(&receiver, name) {
                Some((def, rep)) if def.unit == self.at => rep,
                _ => Ty::Unknown,
            };""",
        """            return Ty::Unknown;""",
    ),
    (
        "an optional's contents are an ordinary missing member",
        VALUES,
        "                None if self.contents_have(&receiver, name) => Outcome::Disagree {",
        "                None if false => Outcome::Disagree {",
    ),
    (
        "one defect is reported by every rule that reaches it",
        CHECK,
        """    let mut seen = BTreeSet::new();
    out.retain(|d| seen.insert((d.code, d.primary_span.start, d.primary_span.end)));
""",
        "",
    ),
    # --- a rule that follows what is called follows a member (a_member_is_called.rs)
    (
        "a command read as a member is no call to it",
        CHECK,
        "            let Some(command) = named.or_else(|| member(e)) else {\n",
        "            let Some(command) = named.or_else(|| member(e).filter(|_| false)) else {\n",
    ),
    (
        "a field with a command's name is the command",
        CHECK,
        "            (_, None) => None,\n        };\n        for e in body.walk() {\n",
        "            (name, None) => Some(name.clone()),\n        };\n        for e in body.walk() {\n",
    ),
    (
        "the `v.f` of `v.f()` is one more",
        EFFECTS,
        "                _ if callees.contains(&id) => return None,\n                _ => id,\n",
        "                _ if callees.contains(&id) && false => return None,\n                _ => id,\n",
    ),
    (
        "a host runs a materialization that a part reads as a member",
        PAGES,
        "        if let Some(what) = what {\n            return Err(format!(\"`.{read}` is {what}\"));\n",
        "        if let Some(what) = what.filter(|_| false) {\n            return Err(format!(\"`.{read}` is {what}\"));\n",
    ),
    (
        "a query that requires is read as a member unasked",
        PREDICATES,
        "                    if let Some(query) = guarded(hirs, *def) {\n",
        "                    if let Some(query) = guarded(hirs, *def).filter(|_| false) {\n",
    ),
    (
        "an element is changed by a member unseen",
        LAYOUT,
        "        Expr::Field { .. } => (id, [].as_slice()),\n",
        "        Expr::Field { .. } if false => (id, [].as_slice()),\n",
    ),
    (
        "one change of an element is told twice",
        LAYOUT,
        "    for id in body.walk().into_iter().filter(|id| !callees.contains(id)) {\n",
        "    for id in body.walk().into_iter().filter(|_| callees.len() < usize::MAX) {\n",
    ),
    (
        "a loop is keyed on a function of its row",
        TEMPLATE,
        "                if ctx.types.runs_a_member_in(body, k) {\n",
        "                if false && ctx.types.runs_a_member_in(body, k) {\n",
    ),
    (
        "a contract imports no member",
        CONTRACT,
        "    for def in named.chain(members.filter_map(|(_, run)| run)) {\n",
        "    for def in named.chain(members.filter_map(|(_, run)| run.filter(|_| false))) {\n",
    ),
    (
        "nothing is computed for a handler",
        PAGES,
        "            let chunks = &template.chunks;\n            match captured(",
        "            let chunks = &template.chunks;\n"
        "            if !chunks.is_empty() {\n"
        "                continue;\n"
        "            }\n"
        "            match captured(",
    ),
    (
        "a refusal of what a handler is given is not told",
        PAGES,
        "            match captured(hirs, sigs, inference, chunks, &found, read, &mut members)? {",
        "            let given = captured(hirs, sigs, inference, chunks, &found, read, &mut members);\n"
        "            let Ok(given) = given else {\n"
        "                continue;\n"
        "            };\n"
        "            match given {",
    ),
    (
        "a row's handler is given no member",
        PAGES,
        "    } else if let Some(row) = row_read(hirs, sigs, chunks, found, part, path, &mut run)? {",
        "    } else if let Some(row) =\n"
        "        row_read(hirs, sigs, chunks, found, part, path, &mut run)?.filter(|_| false)\n"
        "    {",
    ),
    (
        "an arm's handler is given no member",
        PAGES,
        "    } else if let Some(arm) = arm_read(hirs, sigs, chunks, found, part, path, &mut run)? {",
        "    } else if let Some(arm) =\n"
        "        arm_read(hirs, sigs, chunks, found, part, path, &mut run)?.filter(|_| false)\n"
        "    {",
    ),
    (
        "what a handler is given may perform an effect",
        PAGES,
        "    if let Some(effect) = run.iter().find_map(performed) {",
        "    if let Some(effect) = run.iter().find_map(performed).filter(|_| false) {",
    ),
    (
        "one that the page shows is computed again",
        PAGES,
        "                Captured::Page(part) if parts.iter().all(|p| p.path != part.path) => {",
        "                Captured::Page(part) => {",
    ),
    (
        "one that a row shows is computed again",
        PAGES,
        "                    if !(rows.iter())",
        "                    if !(rows.iter().take(0))",
    ),
    (
        "one that an attribute reads is computed again",
        PAGES,
        "                arm_part(&mut derived_values, part)?;\n"
        "                continue;\n",
        "                derived_values.push(part);\n"
        "                continue;\n",
    ),
    (
        "a value's member is looked for where it is written alone",
        PAGES,
        "        given || calls_a_member(hirs, ws, sigs, &mut typed, origin, at)",
        "        let _ = given;\n        calls_a_member(hirs, ws, sigs, &mut typed, origin, at)",
    ),
    (
        "a view forgets that it is given one",
        TEMPLATE,
        "        if ctx.types.runs_a_member_in(body, e) {",
        "        if false && ctx.types.runs_a_member_in(body, e) {",
    ),
    (
        "a view in a view forgets it",
        TEMPLATE,
        "    let mut through_a_member = ctx.given.clone();",
        "    let mut through_a_member = BTreeSet::new();",
    ),
    (
        "what a view's text computes forgets it",
        TEMPLATE,
        "                    given: ctx.gives_one_of(&inputs),",
        "                    given: false,",
    ),
    (
        "what a view's attribute computes forgets it",
        TEMPLATE,
        "                    read.given |= ctx.gives_one_of(inputs.iter().flatten());\n",
        "",
    ),
    (
        "what a view's block decides by forgets it",
        TEMPLATE,
        "        read.given = ctx.gives_one_of(&inputs);\n        read.inputs",
        "        read.inputs",
    ),
    (
        "the browser is asked to compute with one",
        PAGES,
        "    if browsers && given {",
        "    if false && browsers && given {",
    ),
    (
        "a row the browser computes is asked for one",
        PAGES,
        "            if given {\n                return given_by_the_browser();\n",
        "            if false {\n                return given_by_the_browser();\n",
    ),
    (
        "a field of one is no part of it",
        TEMPLATE,
        "        (self.given.iter()).any(|g| path == g || path.starts_with(&format!(\"{g}.\")))",
        "        self.given.contains(path)",
    ),
    (
        "a view that contains itself is given none",
        TEMPLATE,
        "        for (e, prop) in props.iter().filter(|(_, prop)| given.is_given(prop)) {",
        "        for (e, prop) in props.iter().filter(|(_, prop)| false && given.is_given(prop)) {",
    ),
    (
        "a capture is read where its handler begins",
        TEMPLATE,
        "crate::resume::capture_read(body, ctx.types.lexical(), *e, c).unwrap_or(*e);",
        "crate::resume::capture_read(body, ctx.types.lexical(), *e, c).map_or(*e, |_| *e);",
    ),
    (
        "the browser gives a row's view nothing computed",
        SPECULATION,
        "                through\n                    || crate::page_values::calls_a_member(",
        "                (through && false)\n                    || crate::page_values::calls_a_member(",
    ),
    (
        "an arm's member that a view is given passes",
        SPECULATION,
        "                        && (*given\n",
        "                        && ((*given && false)\n",
    ),
    (
        "the browser gives a handler nothing computed",
        SPECULATION,
        "                if through_a_member(&r.path, r.origin, e).is_some() {",
        "                if false && through_a_member(&r.path, r.origin, e).is_some() {",
    ),
    (
        "the browser gives a view's attribute nothing computed",
        SPECULATION,
        "            None if r.given => {\n                reads_by_path.push((r.part.0, &r.path, r.origin));",
        "            None if r.given => {\n                let _ = &reads_by_path;",
    ),
    (
        "the browser gives a view's text nothing computed",
        SPECULATION,
        "h.given => {\n                reads_by_path.push((h.part.0, &h.path, h.origin));",
        "h.given => {\n                let _ = &reads_by_path;",
    ),
    (
        "the browser computes one value for each reader",
        SPECULATION,
        "        if in_regions.iter().any(|(_, given, _)| given == path) {",
        "        if in_regions.iter().any(|(_, given, _)| given == path) && path.is_empty() {",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "members"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "a_member_is_called"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "captured_members"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "speculated_rows"],
]


def run_tests():
    """(built, passed, failed) over the test commands, to the first that fails."""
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
        if failed:
            break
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
