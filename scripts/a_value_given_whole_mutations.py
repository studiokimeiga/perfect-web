#!/usr/bin/env python3
"""Mutation controls for "A value given whole gives what is in it".

Each mutant undoes one piece: what a type is made of and what is in it, which
values a log is given all of, by a call, by a function handed to one and by one
that gives another what it holds, what a comparison tells, what a shared cache
and a page's handlers are given all of, and that `subscribe X(..)` is the read
that `subscription X(..)` is. The tests in
`a_value_given_whole.rs` and `subscribe_reads_what_it_names.rs` must then fail.

Run from the repository root; `just e14-a-value-given-whole` records the
output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"
RESUME = ROOT / "compiler/pw-core/src/resume.rs"
SIGNATURES = ROOT / "compiler/pw-core/src/signatures.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    # What a type is made of, and what is in it.
    (
        "an opaque type is not what it is made of",
        SIGNATURES,
        "                label = label.join(&self.label_seen(made_of, seen));\n",
        "                let _ = made_of;\n",
    ),
    (
        "a record holds nothing",
        SIGNATURES,
        "        for part in fields.chain(payloads).chain(&declared.representation) {\n",
        "        for part in fields.take(0).chain(payloads).chain(&declared.representation) {\n",
    ),
    (
        "a case's payload holds nothing",
        SIGNATURES,
        "        for part in fields.chain(payloads).chain(&declared.representation) {\n",
        "        for part in fields.chain(payloads.take(0)).chain(&declared.representation) {\n",
    ),
    (
        "what an opaque type is made of holds nothing",
        SIGNATURES,
        "        for part in fields.chain(payloads).chain(&declared.representation) {\n",
        "        for part in fields.chain(payloads) {\n",
    ),
    (
        "what a type is applied to holds nothing",
        SIGNATURES,
        "            self.inside_seen(arg, seen, told);\n",
        "            let _ = arg;\n",
    ),
    (
        "a function in a record is what it answers",
        SIGNATURES,
        "        if ty.as_builtin() == Some(Builtin::Function) {\n"
        "            return;\n"
        "        }\n",
        "",
    ),
    (
        "a diagnostic does not name the field",
        SIGNATURES,
        "            Some(name.cloned().into_iter().chain(path).collect::<Vec<_>>())\n",
        "            let _ = name;\n            Some(path)\n",
    ),
    # What a log is given all of.
    (
        "a call gives a log nothing whole",
        LABELS,
        "                    whole: self.whole(body, &site, &callee),\n",
        "                    whole: Vec::new(),\n",
    ),
    (
        "a whole value is not reported",
        CHECK,
        "        if !refused && let Some(whole) = sink.whole.first() {\n",
        "        if !refused && false && let Some(whole) = sink.whole.first() {\n",
    ),
    (
        "a parameter's stated type is not its body's to answer for",
        LABELS,
        "                Some(p) => stands_for(p, &ty, &mut bound),\n"
        "                None => bound.push((ty.clone(), ty)),\n"
        "            }\n"
        "            out.extend(bound.into_iter().map(|(_, ty)| (g.value, ty)));\n",
        "                Some(_) | None => bound.push((ty.clone(), ty)),\n"
        "            }\n"
        "            out.extend(bound.into_iter().map(|(_, ty)| (g.value, ty)));\n",
    ),
    (
        "a parameter that reaches no log is written to one",
        LABELS,
        "                    if !self.writes(sig, site.called, at) {\n"
        "                        continue;\n"
        "                    }\n",
        "",
    ),
    (
        "a function value's parameters all say what they take",
        LABELS,
        "                (Callee::Value(_), _) if !callee.takes_any => continue,\n",
        "                (Callee::Value(_), _) => continue,\n",
    ),
    (
        "no function value's parameter says what it takes",
        LABELS,
        "                (Callee::Value(_), _) if !callee.takes_any => continue,\n",
        "",
    ),
    (
        "a declaration that takes any says what it takes",
        LABELS,
        "            takes_any: logs && sig.params.iter().any(any),\n",
        "            takes_any: logs && !sig.params.iter().any(any) && false,\n",
    ),
    (
        "a declaration that says what it takes takes any",
        LABELS,
        "            takes_any: logs && sig.params.iter().any(any),\n",
        "            takes_any: logs && (sig.params.iter().any(any) || true),\n",
    ),
    (
        "a lambda whose types are not known says what it takes",
        LABELS,
        "                    takes_any: done.logs && body.walk_from(*inner).into_iter().any(unsaid),\n",
        "                    takes_any: done.logs && body.walk_from(*inner).into_iter().any(unsaid) && false,\n",
    ),
    (
        "a lambda whose types are known takes any",
        LABELS,
        "                    takes_any: done.logs && body.walk_from(*inner).into_iter().any(unsaid),\n",
        "                    takes_any: done.logs || body.walk_from(*inner).into_iter().any(unsaid),\n",
    ),
    (
        "one of two functions says it for both",
        LABELS,
        "            takes_any: self.takes_any || other.takes_any,\n",
        "            takes_any: self.takes_any && other.takes_any,\n",
    ),
    (
        "a written row says nothing of what is logged",
        LABELS,
        "        called && sig.effects.iter().any(|e| is_public_log(e))\n"
        "            || self\n",
        "        let _ = called;\n        self\n",
    ),
    # What a function handed to a call is given all of.
    (
        "a function handed to a call is given nothing whole",
        LABELS,
        "                let whole = self.handed_whole(body, &site, fed.index, &function);\n"
        "                reaching.push",
        "                let whole = Vec::new();\n                reaching.push",
    ),
    (
        "what the callee says it calls it with is not read",
        LABELS,
        "            out.extend(takes.iter().map(|t| (value(index), t.clone())));\n",
        "",
    ),
    (
        "what stands for a type parameter is not read",
        LABELS,
        "                out.extend(bound.into_iter().map(|(_, ty)| (value(i), ty)));\n",
        "",
    ),
    (
        "a type parameter stands for every other",
        LABELS,
        "                bound.retain(|(p, _)| given(p));\n",
        "                let _ = given;\n",
    ),
    (
        "a function that takes a stated type is given any",
        LABELS,
        "        if !function.takes_any {\n            return Vec::new();\n        }\n",
        "",
    ),
    (
        "a callee that says nothing gives nothing",
        LABELS,
        "            held.extend(self.held(site.named, &hands, true));\n",
        "            let _ = hands;\n",
    ),
    (
        "what another function there gives it is not read",
        LABELS,
        "            held.extend(self.held(value(i), &hands, true));\n",
        "            let _ = hands;\n",
    ),
    (
        "a function is given what one like it holds, whatever it takes",
        LABELS,
        "                        whole: Vec::from_iter(self.held(value, &function.hands_whole, fed.any)),\n",
        "                        whole: Vec::from_iter(self.held(value, &function.hands_whole, true)),\n",
    ),
    (
        "one given a logger gives it nothing whole",
        LABELS,
        "                        whole: Vec::from_iter(self.held(value, &function.hands_whole, fed.any)),\n",
        "                        whole: Vec::new(),\n",
    ),
    (
        "a function passed on is given nothing whole",
        LABELS,
        "                    l.join(&self.inside(body, values[i].0))\n"
        "                        .join(&values[i].1.hands_whole)\n",
        "                    let _ = i;\n                    l\n",
    ),
    # What a comparison tells.
    (
        "two records are compared by what they are",
        LABELS,
        "                    .join(&self.inside(body, *side))\n",
        "",
    ),
    (
        "a call that compares tells nothing of what is in them",
        LABELS,
        "        self.made_of(body, id).join(&self.compared(body, id))\n",
        "        self.made_of(body, id)\n",
    ),
    (
        "a comparison of any two is not seen",
        LABELS,
        "                out.compares |= of_any(*lhs) || of_any(*rhs);\n",
        "                let _ = (lhs, rhs);\n",
    ),
    (
        "every comparison is of any two",
        LABELS,
        "                out.compares |= of_any(*lhs) || of_any(*rhs);\n",
        "                let _ = (lhs, rhs);\n                out.compares = true;\n",
    ),
    (
        "a function that calls one that compares does not",
        LABELS,
        "            out.compares |= (callee.compares || values.iter().any(|(_, f)| f.compares))\n"
        "                && values.iter().any(|(v, _)| of_any(*v));\n",
        "",
    ),
    (
        "one given a function that compares does not",
        LABELS,
        "        if !self.called(body, &site).compares && !site.given.iter().any(given) {\n",
        "        let _ = given;\n        if !self.called(body, &site).compares {\n",
    ),
    # What else is given away whole.
    (
        "a shared cache keeps what an answer is, and not what is in it",
        CHECK,
        "                    me.results.insert(def, whole);\n",
        "                    let _ = whole;\n"
        "                    me.results.insert(def, sig.label.clone());\n",
    ),
    (
        "a shared cache is given what a parameter is, and not what is in it",
        CHECK,
        "            .inside(ty)\n            .restrictions()\n",
        "            .label(ty)\n            .restrictions()\n",
    ),
    (
        "a page leaves its handlers what a value is, and not what is in it",
        RESUME,
        "labels.label(body, expr).join(&labels.inside(body, expr))",
        "labels.label(body, expr)",
    ),
    (
        "a page leaves a view's handlers what a prop is, and not what is in it",
        RESUME,
        "labels.label(body, e).join(&labels.inside(body, e))",
        "labels.label(body, e)",
    ),
    # One read, written two ways.
    (
        "`subscribe` reads no declaration",
        HIR,
        '    matches!(keyword, "query" | "subscription" | "subscribe")\n',
        '    matches!(keyword, "query" | "subscription")\n',
    ),
    (
        "`subscription` reads no declaration",
        HIR,
        '    matches!(keyword, "query" | "subscription" | "subscribe")\n',
        '    matches!(keyword, "query" | "subscribe")\n',
    ),
    (
        "`subscribe` may name a query",
        CHECK,
        '                "subscription" | "subscribe" => (&[DeclKind::Subscription], "a subscription"),\n',
        '                "subscription" => (&[DeclKind::Subscription], "a subscription"),\n',
    ),
]

TESTS = [
    [
        "cargo",
        "test",
        "--quiet",
        "--locked",
        "-p",
        "pw-core",
        "--test",
        "a_value_given_whole",
    ],
    [
        "cargo",
        "test",
        "--quiet",
        "--locked",
        "-p",
        "pw-core",
        "--test",
        "subscribe_reads_what_it_names",
    ],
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
        # A mutant that does not build shows nothing about the tests.
        if not built:
            verdict = "INVALID (does not build)"
            survivors += 1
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
