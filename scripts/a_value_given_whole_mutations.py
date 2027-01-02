#!/usr/bin/env python3
"""Mutation controls for "A value given whole gives what is in it".

Each mutant undoes one piece: what a type is made of and what is in it, which
values a log is given all of, by a call, by a function handed to one and by one
that gives another what it holds, what is known of a type, what a comparison tells,
what a shared cache and a page's handlers are given all of, what a shared key
covers, and that `subscribe X(..)` is the read that
`subscription X(..)` is. The tests in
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
INFER = ROOT / "compiler/pw-core/src/infer.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
POLICY = ROOT / "compiler/pw-core/src/policy.rs"
RESUME = ROOT / "compiler/pw-core/src/resume.rs"
SIGNATURES = ROOT / "compiler/pw-core/src/signatures.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    # What a type is made of, and what is in it.
    (
        "an opaque type is not what it is made of",
        SIGNATURES,
        "filter(|(name, _)| whole || name.is_none());\n",
        "filter(|_| whole);\n",
    ),
    (
        "a record holds nothing",
        SIGNATURES,
        "        let fields = fields.into_iter().flatten().map(|(n, t)| (Some(n), t));\n",
        "        let fields = fields.into_iter().flatten().map(|(n, t)| (Some(n), t)).take(0);\n",
    ),
    (
        "a case's payload holds nothing",
        SIGNATURES,
        "        let cases = cases.into_iter().flatten();\n"
        "        fields\n",
        "        let cases = cases.into_iter().flatten().take(0);\n"
        "        fields\n",
    ),
    (
        "what an opaque type is made of holds nothing",
        SIGNATURES,
        "            .chain(declared.and_then(|t| Some((None, t.representation.as_ref()?))))\n",
        "            .chain(None)\n",
    ),
    (
        "what a type is applied to holds nothing",
        SIGNATURES,
        "                _ if whole => next.extend(self.held(&ty).cloned()),\n",
        "                _ if whole => {}\n",
    ),
    (
        "a part is what its type declares, whatever that is applied to",
        SIGNATURES,
        "                next.extend(parts.filter(|_| first).map(|part| match soon {\n",
        "                next.extend(parts.filter(|_| first).map(|part| match soon && false {\n",
    ),
    (
        "a type is read once, whatever it is applied to",
        SIGNATURES,
        "                    of.is_none_or(|of| applied.insert((*def, of)))\n",
        "                    of.is_none_or(|of| applied.insert((*def, of[..0].to_vec())))\n",
    ),
    (
        "what is reached after much has been read holds nothing",
        SIGNATURES,
        "                    declared.insert(*def)\n",
        "                    declared.insert(*def) && false\n",
    ),
    (
        "a function in a record is what it answers",
        SIGNATURES,
        "            Ty::Builtin(Builtin::Function, _) => (&[], None),\n",
        "",
    ),
    (
        "a diagnostic does not name the field",
        SIGNATURES,
        "                        let path = path.iter().chain(name).cloned().collect();\n",
        "                        let _ = name;\n"
        "                        let path = path.clone();\n",
    ),
    (
        "a diagnostic names a field of what a type is applied to, and not where that is",
        SIGNATURES,
        "            if !matches!(&ty, Ty::Nominal(def, _) if self.says_its_parts(*def)) {\n",
        "            if true {\n",
    ),
    (
        "a diagnostic does not find what stands for a field's `T`",
        SIGNATURES,
        "substituted(&Ty::of(part), *def, args);",
        "substituted(&Ty::of(part), *def, &[]);",
    ),
    (
        "an opaque type holds none of what it does not say it is made of",
        SIGNATURES,
        "            .is_some_and(|t| t.record.is_some() || t.variants.is_some())\n",
        "            .is_some_and(|t| t.record.is_some() || t.variants.is_some() || t.representation.is_some())\n",
    ),
    (
        "a type whose cases carry nothing may hold what it is applied to",
        SIGNATURES,
        "            .is_some_and(|t| t.record.is_some() || t.variants.is_some())\n",
        "            .is_some_and(|t| {\n"
        "                let mut cases = t.variants.iter().flatten();\n"
        "                t.record.is_some() || cases.any(|(_, payload)| !payload.is_empty())\n"
        "            })\n",
    ),
    (
        "a type holds all that it is applied to",
        SIGNATURES,
        "        !self.unheld.contains(&(def, index as u32))\n",
        "        let _ = (&self.unheld, def, index);\n"
        "        true\n",
    ),
    (
        "a type holds what a function in it takes or gives",
        SIGNATURES,
        "                || ty.as_builtin() != Some(Builtin::Function)\n"
        "                    && (ty.args()",
        "                || (ty.args()",
    ),
    (
        "a type holds what one in it is only applied to",
        SIGNATURES,
        ".any(|(i, a)| held(i) && holds(a, of, unheld))",
        ".any(|(i, a)| (held(i) || true) && holds(a, of, unheld))",
    ),
    # What is known of a type.
    (
        "a type known in part is not known",
        LABELS,
        "        let known = self.types.known(body, id);\n",
        "        let known = self.types.of(body, id).map_or(Ty::Unknown, |t| Ty::of(&t));\n",
    ),
    (
        "what a function kept in a `let` gives is not known",
        LABELS,
        "                    me.lets.insert(Binder::Pattern(*pat), *init);\n",
        "                    let _ = (pat, init);\n",
    ),
    (
        "`x |> f` is the function `f`",
        VALUES,
        "                BinOp::Pipe => self.piped_to(*lhs, *rhs),\n",
        "                BinOp::Pipe => self.of(*rhs),\n",
    ),
    (
        "a call of what a field holds is the field",
        INFER,
        "                if sig.is_field() {\n"
        "                    return None;\n",
        "                if sig.is_field() && false {\n"
        "                    return None;\n",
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
        "            let given = self.given_of(says, ty).into_iter();\n",
        "            let given = self.given_of(says.filter(|_| false), ty).into_iter();\n",
    ),
    (
        "a function with no body answers for what it is given",
        LABELS,
        "                    stated(sig, at).filter(|_| !self.sigs.is_host(sig.definition))\n",
        "                    stated(sig, at)\n",
    ),
    (
        "what a type only mentions stands for its type parameter",
        LABELS,
        "                if stated.def_id().is_none_or(|def| held(def, i)) {\n",
        "                if stated.def_id().is_none_or(|def| held(def, i) || true) {\n",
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
        "            takes_any: logs && (self.sigs.is_host(sig.definition) || sig.params.iter().any(any)),\n",
        "            takes_any: logs && self.sigs.is_host(sig.definition) && sig.params.iter().any(any),\n",
    ),
    (
        "a declaration that says what it takes takes any",
        LABELS,
        "            takes_any: logs && (self.sigs.is_host(sig.definition) || sig.params.iter().any(any)),\n",
        "            takes_any: logs && (true || sig.params.iter().any(any)),\n",
    ),
    (
        "a function with no body says what it takes",
        LABELS,
        "            takes_any: logs && (self.sigs.is_host(sig.definition) || sig.params.iter().any(any)),\n",
        "            takes_any: logs && sig.params.iter().any(any),\n",
    ),
    (
        "a lambda whose types are not known says what it takes",
        LABELS,
        "                    takes_any: done.takes_any || unsaid,\n",
        "                    takes_any: done.takes_any || unsaid && false,\n",
    ),
    (
        "a lambda whose types are known takes any",
        LABELS,
        "                    takes_any: done.takes_any || unsaid,\n",
        "                    takes_any: done.takes_any || unsaid || done.logs,\n",
    ),
    (
        "a lambda that answers one that takes any does not say so",
        LABELS,
        "                    takes_any: done.takes_any || unsaid,\n",
        "                    takes_any: unsaid,\n",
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
        "        let _ = called;\n"
        "        self\n",
    ),
    # What a function handed to a call is given all of.
    (
        "a function handed to a call is given nothing whole",
        LABELS,
        "                let whole = self.handed_whole(body, &site, fed.index, &function);\n"
        "                reaching.push",
        "                let whole = Vec::new();\n"
        "                reaching.push",
    ),
    (
        "what the callee says it calls it with is not read",
        LABELS,
        "            out.extend(takes.iter().map(|t| (value(index), Ty::of(t))));\n",
        "",
    ),
    (
        "what stands for a type parameter is not read",
        LABELS,
        "                out.extend(given.map(|(_, ty)| (value(i), ty)));\n",
        "                let _ = given;\n",
    ),
    (
        "a type parameter stands for every other",
        LABELS,
        "                    (p.as_ref()).is_none_or(|p| takes.iter().any(|t| mentions(t, p)))\n",
        "                    (p.as_ref()).is_none_or(|p| true || takes.iter().any(|t| mentions(t, p)))\n",
    ),
    (
        "a function that takes a stated type is given any",
        LABELS,
        "        if !function.takes_any {\n"
        "            return Vec::new();\n"
        "        }\n",
        "",
    ),
    (
        "a callee that says nothing gives nothing",
        LABELS,
        "            held.extend(self.held(site.named, &hands, true));\n",
        "            let _ = hands;\n",
    ),
    (
        "a callee that says nothing gives all it is given, whatever its type",
        LABELS,
        "                let says = says(i).filter(|_| !host);\n",
        "                let says = says(i).filter(|_| !host && false);\n",
    ),
    (
        "one with no body answers for what it gives on",
        LABELS,
        "                let says = says(i).filter(|_| !host);\n",
        "                let says = says(i).filter(|_| !host || true);\n",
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
        "                    let _ = i;\n"
        "                    l\n",
    ),
    # What a comparison tells.
    (
        "two records are compared by what they are",
        LABELS,
        "                told.join(&self.inside(body, *lhs))\n"
        "                    .join(&self.inside(body, *rhs))\n",
        "                told\n",
    ),
    (
        "what has nothing in it tells what is in the other",
        LABELS,
        "                if self.tells_nothing(body, *lhs) || self.tells_nothing(body, *rhs) {\n",
        "                if false {\n",
    ),
    (
        "and so where neither says its type",
        LABELS,
        "                && !self.tells_nothing(body, *lhs)\n"
        "                && !self.tells_nothing(body, *rhs)\n",
        "",
    ),
    (
        "a call that compares tells nothing of what is in them",
        LABELS,
        "        self.made_of(body, id).join(&self.compared(body, id))\n",
        "        self.made_of(body, id)\n",
    ),
    (
        "a comparison of two type parameters is not seen",
        LABELS,
        "                    self.parameters(side, &mut out.compares.of);\n",
        "                    let _ = side;\n",
    ),
    (
        "a comparison of any two is not seen",
        LABELS,
        "                out.compares.any |= unsaid;\n",
        "                let _ = unsaid;\n",
    ),
    (
        "every comparison is of any two",
        LABELS,
        "                out.compares.any |= unsaid;\n",
        "                out.compares.any |= unsaid || true;\n",
    ),
    (
        "a function that calls one that compares does not",
        LABELS,
        "                self.parameters(&ty, &mut out.compares.of);\n"
        "                out.compares.any |= self.unsaid(&ty);\n",
        "                let _ = ty;\n",
    ),
    (
        "one given a function that compares does not",
        LABELS,
        "        if callee.compares.any || given.iter().any(|c| c.any || !bound(c)) {\n",
        "        if callee.compares.any || given.iter().any(|c| false && !bound(c)) {\n",
    ),
    (
        "a call compares all that it is given",
        LABELS,
        "        if callee.compares.any || given.iter().any(|c| c.any || !bound(c)) {\n",
        "        if true || given.iter().any(|c| c.any || !bound(c)) {\n",
    ),
    (
        "a function written here compares all that it is given",
        LABELS,
        "                if binds(binder) {\n"
        "                    continue;\n",
        "                if binds(binder) && false {\n"
        "                    continue;\n",
    ),
    (
        "what a `let` keeps is something, where it keeps nothing",
        LABELS,
        "                kept.is_some_and(|init| self.tells_nothing(body, *init))\n",
        "                kept.is_some_and(|init| self.tells_nothing(body, *init) && false)\n",
    ),
    (
        "what is compared is not known, and is taken for nothing",
        LABELS,
        "            if !said && !binds(binder) {\n",
        "            if !said && !binds(binder) && false {\n",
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
        "    let held = ty.map(|ty| sigs.label(ty).join(&sigs.inside(ty)));\n",
        "    let held = ty.map(|ty| sigs.label(ty));\n",
    ),
    (
        "a shared cache is given what is in a parameter, and not what it is",
        CHECK,
        "    let held = ty.map(|ty| sigs.label(ty).join(&sigs.inside(ty)));\n",
        "    let held = ty.map(|ty| sigs.inside(ty));\n",
    ),
    (
        "what is made of a tenant that a function is given may be anyone's",
        CHECK,
        "                        ungiven.retain(|p| !of_it.contains(p));\n",
        "",
    ),
    (
        "one that reads who is asking answers of what it is given alone",
        CHECK,
        "                        ungiven.extend(of_it);\n",
        "                        ungiven.retain(|p| !of_it.contains(p));\n",
    ),
    (
        "what it answers with a number is nobody's",
        CHECK,
        "                        ungiven.extend(of_it);\n",
        "",
    ),
    (
        "one that answers nothing answers of who asked",
        CHECK,
        "    decl.body.is_none() && answers.is_some() && crate::effects::row_covers(&row, \"session.read\")\n",
        "    let _ = answers;\n"
        "    decl.body.is_none() && crate::effects::row_covers(&row, \"session.read\")\n",
    ),
    (
        "one with a body answers by what its row says",
        CHECK,
        "    decl.body.is_none() && answers.is_some() && crate::effects::row_covers(&row, \"session.read\")\n",
        "    answers.is_some() && crate::effects::row_covers(&row, \"session.read\")\n",
    ),
    (
        "`!{ session }` does not read the session",
        CHECK,
        "    decl.body.is_none() && answers.is_some() && crate::effects::row_covers(&row, \"session.read\")\n",
        "    decl.body.is_none() && answers.is_some() && row.iter().any(|e| e == \"session.read\")\n",
    ),
    (
        "what a function reads to answer is not in what it answers",
        CHECK,
        "                let ungiven = me.elsewhere(*def);\n",
        "                let ungiven = BTreeSet::<String>::new();\n",
    ),
    (
        "what a tenant in the key gives is asked of the key again",
        CHECK,
        "        elsewhere.contains(p) || !has(&keyed) || !has(&itself) && has(&reads.beside(def))\n",
        "        elsewhere.contains(p) || has(&label)\n",
    ),
    (
        "a record in the key covers as much as an organization",
        CHECK,
        " || !has(&keyed) || !has(&itself) && has(&reads.beside(def))\n",
        " || !has(&keyed)\n",
    ),
    (
        "an organization in the key covers as little as a record",
        CHECK,
        " || !has(&itself) && has(&reads.beside(def))\n",
        " || has(&reads.beside(def))\n",
    ),
    (
        "a type made of an organization covers as much as one",
        CHECK,
        "                itself = itself.join(&sigs.stated(ty));\n",
        "                itself = itself.join(&sigs.label(ty));\n",
    ),
    (
        "what a function reads is followed for as long as anything else changes",
        CHECK,
        "                changed |= !ungiven.is_subset(held);\n",
        "",
    ),
    (
        "two kinds of organization are left out twice",
        CHECK,
        "    missing.dedup();\n",
        "",
    ),
    (
        "a parameter called `organization` is left its name",
        CHECK,
        "    let rename = match named.is_empty() {\n",
        "    let rename = match named.is_empty() || true {\n",
    ),
    (
        "a parameter called `organization` is the reader's own",
        CHECK,
        "    let covered = items.iter().filter(|i| !gives(i));\n",
        "    let covered = items.iter().filter(|i| !gives(i) || true);\n",
    ),
    (
        "a tenant that is not in the key is covered by one that is",
        CHECK,
        "                elsewhere.extend(partitions(&held));\n"
        "                continue;\n",
        "                continue;\n",
    ),
    (
        "what is read beside the key is covered by it",
        CHECK,
        "    let mut elsewhere = reads.elsewhere(def);\n",
        "    let mut elsewhere = BTreeSet::new();\n",
    ),
    (
        "a caller reads what is in what it gives",
        CHECK,
        "l.join(&sigs.stated(ty)));\n",
        "l.join(&sigs.inside(ty)));\n",
    ),
    (
        "a shared cache is not told what its own parameters give it",
        CHECK,
        "        self.declared(def).join(&self.through(def)).join(&given)\n",
        "        let _ = given;\n"
        "        self.declared(def).join(&self.through(def))\n",
    ),
    (
        "a function named and not called is no read",
        CHECK,
        "            Expr::Name(_) => path(),\n",
        "            Expr::Name(_) if !called.contains(&id) => continue,\n"
        "            Expr::Name(_) => path(),\n",
    ),
    (
        "a function named by its module's path and not called is no read",
        CHECK,
        "                        out.push((id, name.clone(), def));\n",
        "                        let _ = def;\n",
    ),
    (
        "a function read from a value is no read",
        CHECK,
        "                        out.push((id, name.clone(), sig.definition));\n",
        "                        let _ = sig;\n",
    ),
    (
        "a page leaves its handlers what a value is, and not what is in it",
        RESUME,
        ".fold(own.clone(), |l, (_, held, _)| l.join(held));",
        ".fold(own.clone(), |l, _| l);",
    ),
    (
        "a page leaves its handlers all of what they read a part of",
        RESUME,
        "            read.insert(path, e);\n",
        "            let whole = captured.iter().find(|(c, ..)| covers(c, &path));\n"
        "            read.extend(whole.map(|(c, _, at)| (c.clone(), *at)));\n",
    ),
    (
        "a manifest does not say where in it the private value is",
        RESUME,
        "                        let name = within(&restriction);\n",
        "                        let _ = within(&restriction);\n",
    ),
    (
        "a page leaves a view's handlers what a prop is, and not what is in it",
        RESUME,
        "            let mut held = labels.label(body, e).join(&taken.holds);\n",
        "            let mut held = labels.label(body, e);\n",
    ),
    (
        "a page leaves a view's handlers all of a prop they read a part of",
        RESUME,
        "                    taken.unsaid |= labels.known(body, *read).key().is_none();\n",
        "                    taken.unsaid |= labels.known(body, *read).key().is_none() || true;\n",
    ),
    (
        "a page leaves its handlers what a member function makes, by its type alone",
        RESUME,
        "labels.all_of(body, *e), ",
        "labels.inside(body, *e), ",
    ),
    (
        "and so a view's handlers",
        RESUME,
        ".join(&labels.all_of(body, *read));",
        ".join(&labels.inside(body, *read));",
    ),
    (
        "what a view does not say the type of has nothing in it",
        RESUME,
        "            if taken.unsaid {\n",
        "            if taken.unsaid && false {\n",
    ),
    (
        "what a view gives one inside it is not followed",
        RESUME,
        "            taken.holds = taken.holds.join(&more.holds);\n",
        "",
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
    (
        "`subscription` may be kept longer than what reads it",
        CHECK,
        '                "observe" | "subscribe" | "subscription" | "resource"\n',
        '                "observe" | "subscribe" | "resource"\n',
    ),
    (
        "who is in what the host is given says whose the session is",
        CHECK,
        "    let given = given.any(|ty| !without_secrets(&sigs.label(ty)).is_public());\n",
        "    let given = given\n"
        "        .any(|ty| !without_secrets(&sigs.label(ty).join(&sigs.inside(ty))).is_public());\n",
    ),
    (
        "no clause is read in a `subscription`'s block",
        POLICY,
        '        "observe" | "subscribe" | "subscription" => &["scope"],\n',
        '        "observe" | "subscribe" => &["scope"],\n',
    ),
    (
        "what a block is of is not known where its statement reads a declaration",
        NAMES,
        "                    self.opens = Some(keyword);\n                    self.expr(b);\n",
        "                    let _ = keyword;\n                    self.expr(b);\n",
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
