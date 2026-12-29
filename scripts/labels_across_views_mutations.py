#!/usr/bin/env python3
"""Mutation controls for "What a page passes, shows or keeps in a signal
carries its label".

Each mutant undoes one piece: what a view's use gives it and what decides that
it is shown, what a module's signal holds and which bodies share it, what a
handler is told by where it is, what an event hands back, a function named as a
handler, what the device rule reads, and who a diagnostic names. The tests in `labels_across_views.rs` must then fail.

Run from the repository root; `just e14-labels-across-views` records the
output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
DEVICE = ROOT / "compiler/pw-core/src/device_store.rs"
CONTROLS_RS = ROOT / "compiler/pw-core/src/controls.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    # What a use gives a view.
    (
        "a prop's label stays with the page",
        LABELS,
        "                used.props.insert(i, told);\n",
        "                let _ = (i, told);\n",
    ),
    (
        "a prop goes to the parameter after its own",
        LABELS,
        "used.props.insert(i, told)",
        "used.props.insert(i + 1, told)",
    ),
    (
        "a view is read as its own text says",
        CHECK,
        "    let labels = crate::labels::Labels::of_decl_as_used(sigs, hir, id, body, &imports, summaries);\n"
        "\n"
        "    let mut told",
        "    let labels = crate::labels::Labels::of_decl(sigs, hir, id, body, &imports, Some(summaries));\n"
        "\n"
        "    let mut told",
    ),
    (
        "a view gives another only what its own text says",
        CHECK,
        "        let labels = crate::labels::Labels::of_decl_as_used(sigs, hir, id, body, of, out);\n",
        "        let labels = crate::labels::Labels::of_decl(sigs, hir, id, body, of, Some(out));\n",
    ),
    (
        "the first use to give a view anything speaks for every one",
        LABELS,
        "        for (r, by) in &other.0 {\n",
        "        for (r, by) in other.0.iter().filter(|_| before == 0) {\n",
    ),
    (
        "a second use's props are dropped",
        LABELS,
        "            grew |= self.props.entry(*i).or_default().join(given);\n",
        "            let held = self.props.entry(*i).or_default();\n"
        "            grew |= held.label().is_public() && held.join(given);\n",
    ),
    (
        "a second use's condition is dropped",
        LABELS,
        "        let mut grew = self.shown.join(&other.shown);\n",
        "        let mut grew = self.shown.label().is_public() && self.shown.join(&other.shown);\n",
    ),
    (
        "what shows a view is not told it",
        LABELS,
        "                used.shown = self.told(name, body.node_span(node), decided, shown);\n",
        "                let _ = self.told(name, body.node_span(node), decided, shown);\n",
    ),
    (
        "a view begins under nothing",
        LABELS,
        "        let shown = self.used.map(|u| u.shown.label()).unwrap_or_default();\n",
        "        let shown = self.used.map(|_| Label::public()).unwrap_or_default();\n",
    ),
    (
        "a view is not read again when it is given more",
        CHECK,
        "                grew = true;\n"
        "                left.insert(view);\n",
        "                grew = true;\n",
    ),
    (
        "a function in a view is read once",
        CHECK,
        "        if crossed && !nested {\n",
        "        let _ = nested;\n"
        "        if crossed {\n",
    ),
    # What a module's signal holds, and whose it is.
    (
        "a module's signal is public",
        LABELS,
        "        let held = held.flat_map(|(s, def)| s.held(def, signal));\n",
        "        let held = held.flat_map(|(s, def)| s.held(def, signal)).filter(|_| false);\n",
    ),
    (
        "a signal's path is read by its last name alone",
        LABELS,
        "let Some(label) = self.signal(&crate::infer::path_of(body, id))\n",
        "let Some(label) = self.signal(&crate::infer::path_of(body, id)).filter(|_| false)\n",
    ),
    (
        "a signal is told its value and not what decided it",
        LABELS,
        "                told.join(&self.told(name, body.expr_span(id), decided, shown));\n",
        "                let _ = self.told(name, body.expr_span(id), decided, shown);\n",
    ),
    (
        "a field put in a signal is lost",
        LABELS,
        "                    Expr::Field { base, .. } => target = *base,\n"
        "                    _ => break None,\n",
        "                    _ => break None,\n",
    ),
    (
        "a local binding is taken for the module's signal",
        LABELS,
        "            || !self.types.lexical().unbound_path(body, e)\n",
        "",
    ),
    (
        "a signal is each body's own",
        LABELS,
        "        by.get(&def).cloned().unwrap_or_default()\n",
        "        let _ = by;\n"
        "        BTreeSet::from([def])\n",
    ),
    (
        "a signal is one for every page",
        LABELS,
        "        by.get(&def).cloned().unwrap_or_default()\n",
        "        let _ = def;\n"
        "        by.values().flatten().copied().collect()\n",
    ),
    (
        "a view shown by a view is on no page",
        CHECK,
        "                left.extend(shows(&def));\n",
        "                if def == whose {\n"
        "                    left.extend(shows(&def));\n"
        "                }\n",
    ),
    (
        "a view that provides a signal reads the page's",
        CHECK,
        "            if (def == whose || !own.contains(&def)) && by",
        "            if (def == whose || !own.contains(&def) || true) && by",
    ),
    (
        "a view that provides a signal has none",
        CHECK,
        "            .chain(own.iter().filter(|v| out.roots.contains_key(v)))\n",
        "            .chain(own.iter().filter(|_| false))\n",
    ),
    (
        "a view no page shows shares its signal with what one does",
        CHECK,
        "            .chain(own.iter().filter(|v| out.roots.contains_key(v)))\n",
        "            .chain(own.iter())\n",
    ),
    (
        "a view no page shows is not read",
        CHECK,
        "            by.entry(*view).or_insert_with(|| BTreeSet::from([*view]));\n",
        "            by.entry(*view).or_default();\n",
    ),
    (
        "a body that only assigns gives nothing",
        CHECK,
        "            if assigns || !used.is_empty() || !held.controls.is_empty() {\n",
        "            if !used.is_empty() || !held.controls.is_empty() {\n",
    ),
    (
        "a body that only shows a view gives nothing",
        CHECK,
        "            if assigns || !used.is_empty() || !held.controls.is_empty() {\n",
        "            if assigns || !held.controls.is_empty() {\n",
    ),
    (
        "a body that only holds a control gives nothing",
        CHECK,
        "            if assigns || !used.is_empty() || !held.controls.is_empty() {\n",
        "            if assigns || !used.is_empty() {\n",
    ),
    (
        "a body is not read again when a signal it names holds more",
        CHECK,
        "                    left.extend(markup.sharing(whose, signal));\n",
        "",
    ),
    # What a handler is told by where it is.
    (
        "a block tells what it holds nothing",
        LABELS,
        "                    Node::Block { .. } | Node::Branch { .. } => inner = deeper(&inner, &told, e),\n",
        "                    Node::Block { .. } => {}\n"
        "                    Node::Branch { .. } => inner = deeper(&inner, &told, e),\n",
    ),
    (
        "an `{:else if}` tells what follows it nothing",
        LABELS,
        "                Node::Branch { .. } => pc = inner,\n",
        "                Node::Branch { .. } => {}\n",
    ),
    (
        "a stream's parts are told nothing",
        LABELS,
        "                        if tag != \"stream\" && !crate::controls::switches(named) {\n",
        "                        if !crate::controls::switches(named) {\n",
    ),
    (
        "a stream's placeholder is told what it answered",
        LABELS,
        "                            _ if waits => &pc,\n",
        "                            _ if waits => &inner,\n",
    ),
    (
        "every attribute decides what its element holds",
        LABELS,
        "                        if tag != \"stream\" && !crate::controls::switches(named) {\n",
        "                        if tag != \"stream\" && !crate::controls::switches(named) && false {\n",
    ),
    (
        "what is disabled holds what can be used",
        CONTROLS_RS,
        "matches!(name, \"disabled\" | \"hidden\" | \"inert\" | \"open\")",
        "matches!(name, \"hidden\" | \"inert\" | \"open\")",
    ),
    (
        "what is hidden holds what can be used",
        CONTROLS_RS,
        "matches!(name, \"disabled\" | \"hidden\" | \"inert\" | \"open\")",
        "matches!(name, \"disabled\" | \"inert\" | \"open\")",
    ),
    (
        "what is inert holds what can be used",
        CONTROLS_RS,
        "matches!(name, \"disabled\" | \"hidden\" | \"inert\" | \"open\")",
        "matches!(name, \"disabled\" | \"hidden\" | \"open\")",
    ),
    (
        "what is not open holds what can be used",
        CONTROLS_RS,
        "matches!(name, \"disabled\" | \"hidden\" | \"inert\" | \"open\")",
        "matches!(name, \"disabled\" | \"hidden\" | \"inert\")",
    ),
    (
        "an attribute after the handler decides nothing",
        LABELS,
        "            held.sort_by_key(|(at, _)| *at == crate::hir::Position::Handler);\n",
        "            held.sort_by_key(|_| false);\n",
    ),
    (
        "a hole decides what is beside it",
        LABELS,
        "                    Node::Text(_) | Node::Interpolation(_) => {}\n"
        "                }\n",
        "                    Node::Text(_) | Node::Interpolation(_) => pc = deeper(&pc, &told, e),\n"
        "                }\n",
    ),
    (
        "a node is under nothing",
        LABELS,
        "            out.insert(n.into(), deeper(&pc, &left.0, left.1));\n",
        "            out.insert(n.into(), (Label::public(), body.root));\n",
    ),
    # What an event hands back.
    (
        "an input hands back nobody's value",
        LABELS,
        "                && a.name.strip_prefix(\"bind:\").unwrap_or(&a.name) == \"value\"\n",
        "                && a.name == \"values\"\n",
    ),
    (
        "which option was chosen is nobody's",
        CONTROLS_RS,
        "        \"selected\" | \"readonly\" |",
        "        \"readonly\" |",
    ),
    (
        "a box that was checked can only be unchecked",
        CONTROLS_RS,
        "            tag == \"input\" && of.and_then(|a| a.value.text()) != Some(\"checkbox\")\n",
        "            tag == \"input\" || of.is_some()\n",
    ),
    (
        "an option's text is nobody's",
        LABELS,
        "        if tag == \"option\" && attrs.iter().all(|a| a.name != \"value\") {\n",
        "        if false && attrs.iter().all(|a| a.name != \"value\") {\n",
    ),
    (
        "an option's text is told where it states a value",
        LABELS,
        "        if tag == \"option\" && attrs.iter().all(|a| a.name != \"value\") {\n",
        "        if tag == \"option\" {\n",
    ),
    (
        "every event hands back a value",
        LABELS,
        "        if fields.is_some_and(|f| f.iter().all(|(name, _)| name != \"value\")) {\n",
        "        if fields.is_some_and(|f| f.iter().all(|(name, _)| name != \"value\") && false) {\n",
    ),
    (
        "an event hands back nothing a view in it shows",
        LABELS,
        "                way.value.push(told(&handed.value));\n",
        "",
    ),
    (
        "an event hands back nothing a view in that view shows",
        LABELS,
        "        for v in summaries.markup.all_shown([view]) {\n",
        "        for v in [view] {\n",
    ),
    (
        "an event hands back nothing a view shows of what the device keeps",
        LABELS,
        "                label = label.join(&self.sigs.kept_label(*signal).unwrap_or_default());\n",
        "",
    ),
    (
        "a control of its own is there whatever is",
        LABELS,
        "        out.decided.extend(self.uses_of(body, n, &[control.is]));\n",
        "",
    ),
    (
        "a control is there where its block is not",
        LABELS,
        "            ..Way::default()\n"
        "        };\n"
        "        out.decided.extend(self.reached(n));\n",
        "            ..Way::default()\n"
        "        };\n",
    ),
    (
        "a view's control is there where the view is not",
        LABELS,
        "                way.decided.extend(self.reached(shown.at));\n",
        "",
    ),
    (
        "a view does not say what decided its control",
        LABELS,
        "                way.decided.push(told(&handed.decided));\n",
        "",
    ),
    (
        "a handler is not told what decided its event",
        LABELS,
        "                out.extend(ways.into_iter().flat_map(|w| w.decided));\n",
        "                out.extend(ways.into_iter().take(0).flat_map(|w| w.decided));\n",
    ),
    (
        "a control that is always there is not looked for",
        LABELS,
        "                if raised != Raised::Somehow && ways.iter().any(|w| w.always) {\n",
        "                if false && ways.iter().any(|w| w.always) {\n",
    ),
    (
        "a layout shows all its pages at once",
        LABELS,
        "        pages => pages.iter().map(Some).collect(),\n",
        "        pages => pages.iter().take(1).map(Some).collect(),\n",
    ),
    (
        "an event does not tell which value it may have",
        LABELS,
        "            parts.extend(decided.filter(|(l, ..)| l.join(&around) != around));\n",
        "            let _ = (decided, &around);\n",
    ),
    (
        "what an option is under is not told of its select",
        LABELS,
        "                    out.decided.extend(option.decided);\n",
        "                    let _ = option.decided;\n",
    ),
    (
        "what an option holds is not told of its select",
        LABELS,
        "                out.value.extend(option.value);\n",
        "                let _ = option.value;\n",
    ),
    (
        "a key is pressed on a select only where it has an option",
        LABELS,
        "        if control.is != Kind::Focus\n"
        "            && let Some",
        "        if let Some",
    ),
    (
        "a view's controls are always there",
        LABELS,
        "                    always: shown.always && summaries.markup.always.contains(&(shown.is, *kind)),\n",
        "                    always: shown.always,\n",
    ),
    (
        "a view that is always shown never holds what it always does",
        CHECK,
        "            if out.always.insert((*def, kind)) {\n",
        "            if false && out.always.insert((*def, kind)) {\n",
    ),
    (
        "what a view holds is not said the first time",
        CHECK,
        "            if held.entry(kind).or_default().join(&handed) | first {\n",
        "            let _ = first;\n"
        "            if held.entry(kind).or_default().join(&handed) {\n",
    ),
    (
        "what is in a block is always there",
        CONTROLS_RS,
        "                Node::Block { children, .. } => (false, children),\n",
        "                Node::Block { children, .. } => (reached, children),\n",
    ),
    (
        "what a switch is around is always there",
        CONTROLS_RS,
        "                    (reached && !shut, children)\n",
        "                    let _ = shut;\n"
        "                    (reached, children)\n",
    ),
    (
        "a control is always there whatever it says of itself",
        CONTROLS_RS,
        "                            && attrs.iter().all(|a| leaves_on(tag, attrs, *k, a))\n",
        "",
    ),
    (
        "a select of one option can be changed",
        CONTROLS_RS,
        "offers.iter().filter(always).count() > 1",
        "offers.iter().filter(always).count() > 0",
    ),
    (
        "an input that is only read can be changed",
        CONTROLS_RS,
        "                \"type\" | \"required\" |",
        "                \"readonly\" | \"type\" | \"required\" |",
    ),
    (
        "a radio that is set can be set",
        CONTROLS_RS,
        "                \"type\" | \"required\" |",
        "                \"checked\" | \"type\" | \"required\" |",
    ),
    (
        "a button of another form sends this one",
        CONTROLS_RS,
        "                \"type\" | \"required\" |",
        "                \"form\" | \"type\" | \"required\" |",
    ),
    (
        "a button that sends nothing sends its form",
        CONTROLS_RS,
        "            (\"input\" | \"button\", \"button\" | \"reset\") => &[Kind::Focus],\n",
        "            (\"input\" | \"button\", \"button\" | \"reset\") => &[Kind::Submit, Kind::Focus],\n",
    ),
    (
        "an input sends a form that has a button",
        CONTROLS_RS,
        "            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Input]],\n",
        "            Raised::BySubmitting => &[&[Kind::Submit, Kind::Input]],\n",
    ),
    (
        "an input sends no form",
        CONTROLS_RS,
        "            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Input]],\n",
        "            Raised::BySubmitting => &[&[Kind::Submit]],\n",
    ),
    (
        "a key is pressed on nothing",
        CONTROLS_RS,
        "            Raised::ByFocus => &[&[Kind::Focus]],\n",
        "            Raised::ByFocus => &[],\n",
    ),
    (
        "Escape does not close a modal dialog",
        CONTROLS_RS,
        "            \"close\" if attrs.iter().all(|a| a.name != \"open\") => Raised::ByDismissing,\n",
        "",
    ),
    (
        "a button outside a form that names it is in none",
        CONTROLS_RS,
        "        if handlers.iter().any(submits) {\n",
        "        if false && handlers.iter().any(submits) {\n",
    ),
    (
        "a button outside a form is in each",
        CONTROLS_RS,
        "        (Some(Some(id)), Some(named)) => id == named,\n",
        "        (Some(Some(_)), Some(_)) => true,\n",
    ),
    (
        "a list suggests nothing",
        CONTROLS_RS,
        "        if tag == \"input\"\n"
        "            && let Some(list)",
        "        if tag == \"inputs\"\n"
        "            && let Some(list)",
    ),
    (
        "a length is not said to decide",
        CONTROLS_RS,
        "        | \"maxlength\" | \"pattern\"",
        "        | \"pattern\"",
    ),
    (
        "a type is not said to decide",
        CONTROLS_RS,
        "        \"type\" => true,\n",
        "",
    ),
    (
        "the legend of what is disabled is too",
        CONTROLS_RS,
        "        (\"fieldset\", \"disabled\") => \"legend\",\n",
        "",
    ),
    (
        "the summary of what is not open is not shown",
        CONTROLS_RS,
        "        (\"details\", \"open\") => \"summary\",\n",
        "",
    ),
    (
        "any legend is the first",
        CONTROLS_RS,
        "            Node::Block { .. } => return None,\n",
        "            Node::Block { .. } => {}\n",
    ),
    (
        "a details that is not open is not pressed",
        LABELS,
        "                    (Node::Element { tag, .. }, Some((_, under))) if tag == \"details\" => {\n",
        "                    (Node::Element { tag, .. }, Some((_, under))) if tag == \"detail\" => {\n",
    ),
    (
        "a layout's slot shows no page",
        LABELS,
        "            return pages.map(|p| Shown::Page(*p)).collect();\n",
        "            return pages.take(0).map(|p| Shown::Page(*p)).collect();\n",
    ),
    (
        "a body is not read again when a view in it shows more",
        CHECK,
        "            if held.entry(kind).or_default().join(&handed) | first {\n"
        "                grew = true;\n"
        "                left.extend(out.markup.shown_in.get(&def).into_iter().flatten());\n",
        "            if held.entry(kind).or_default().join(&handed) | first {\n"
        "                grew = true;\n",
    ),
    # A function named as a handler.
    (
        "a function named as a handler is no call",
        LABELS,
        "in self.named_handlers(body) {\n",
        "in self.named_handlers(body).into_iter().take(0) {\n",
    ),
    (
        "a function named as a handler is given nothing",
        LABELS,
        "        told.map(|(label, at)| (at, label)).collect()\n",
        "        told.take(0).map(|(label, at)| (at, label)).collect()\n",
    ),
    (
        "a function named as a handler logs whatever it is given",
        LABELS,
        "(e, self.let_through(sig, true, 0, l))",
        "(e, l)",
    ),
    (
        "a function named as a handler is a command",
        DEVICE,
        "            if self.sigs.kind_of(named.sig.definition) != Some(DeclKind::Command) {\n",
        "            if false {\n",
    ),
    (
        "a command named as a handler is sent nothing",
        DEVICE,
        "                Some((value, _)) => self.given(named.at, *value, named.at, out),\n",
        "                Some(_) => {}\n",
    ),
    (
        "nothing decides that a command named as a handler is sent",
        DEVICE,
        "                None => self.decided(named.at, named.at, out),\n",
        "                None => {}\n",
    ),
    # Who a diagnostic names.
    (
        "a diagnostic does not say who gave the value",
        CHECK,
        "                .find_map(|r| labels.giver(body, value, r))\n",
        "                .find_map(|r| labels.giver(body, value, r).filter(|_| false))\n",
    ),
    (
        "a diagnostic does not say who shows the view",
        LABELS,
        "        raises.or_else(|| Some((self.shower(to)?, \"this\")))\n",
        "        raises.or_else(|| Some((self.shower(to).filter(|_| false)?, \"this\")))\n",
    ),
    (
        "a diagnostic does not say who shows what raises the event",
        LABELS,
        "        let raises = self.hander(*cause, to, |h| &h.decided);\n",
        "        let raises = self.hander(*cause, to, |h| &h.decided).filter(|_| false);\n",
    ),
    (
        "the view that passes a value on is said to give it",
        LABELS,
        "        let part = |r: &Restriction| match from(r) {\n",
        "        let part = |r: &Restriction| match from(r).filter(|_| false) {\n",
    ),
    (
        "a diagnostic does not say which view passed the value on",
        LABELS,
        "                by_way_of: Some(name.to_string()),\n",
        "                by_way_of: None,\n",
    ),
    (
        "a diagnostic does not name the signal",
        CHECK,
        "        if labels.names_a_signal(body, id) && !labels",
        "        if false && labels.names_a_signal(body, id) && !labels",
    ),
    (
        "the page that asks the device is any that shows the view",
        DEVICE,
        "        let (by, origin) = match self.labels.decider(e, &Restriction::Device) {\n",
        "        let (by, origin) = match label.restrictions().find_map(|r| self.labels.decider(e, r)) {\n",
    ),
    # What the device rule reads.
    (
        "the device rule reads a view as its own text says",
        DEVICE,
        "            crate::labels::Labels::of_decl_as_used(sigs, hir, id, body, &imports, summaries);\n",
        "            crate::labels::Labels::of_decl(sigs, hir, id, body, &imports, Some(summaries));\n",
    ),
    (
        "the device rule is not told what another body brings",
        DEVICE,
        "        if !names_one && !summaries.brings(def, &Restriction::Device) {\n",
        "        if !names_one {\n",
    ),
    (
        "the device rule is not told what a signal brings",
        LABELS,
        "        used.chain(held)\n",
        "        used.chain(held.take(0))\n",
    ),
    (
        "the device rule is not told what a page shows",
        LABELS,
        "        used.chain(held)\n",
        "        used.take(0).chain(held)\n",
    ),
    (
        "the device rule is not told what a view in an element brings",
        LABELS,
        "            .chain(handed.map(|(_, handed)| &handed.value))\n",
        "            .chain(handed.take(0).map(|(_, handed)| &handed.value))\n",
    ),
    (
        "a form ends where the view in it begins",
        DEVICE,
        "            in_a_form: summaries.markup.in_a_form.contains(&def),\n",
        "            in_a_form: false,\n",
    ),
    (
        "a form ends where a view in that view begins",
        CHECK,
        "    out.in_a_form = out.all_shown(out.in_a_form.iter().copied());\n",
        "",
    ),
    (
        "a control outside a form is in none",
        DEVICE,
        "|| (control && attrs.iter().any(|a| a.name == \"form\"))",
        "|| (control && attrs.iter().any(|a| a.name == \"form\") && false)",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "labels_across_views"],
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
