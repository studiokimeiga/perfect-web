#!/usr/bin/env python3
"""Mutation controls for "What a page passes, shows or keeps in a signal
carries its label".

Each mutant undoes one piece: what a view's use gives it and what decides that
it is shown, what a module's signal holds and which bodies share it, what a
handler is told by where it is, what an event hands back, a function named as a
handler, what the device rule reads, and who a diagnostic names. The test that
each names must then fail: one of `labels_across_views.rs`, or of the file before
its `::`.

Run from the repository root: `just e14-labels-across-views` records part 1 of
`PARTS`, and `-2` after its name part 2, each `--part i/2` (`mutation_parts.py`).
With no part every mutant runs, and words given as arguments run those alone
whose description holds one of them. The source is restored after every mutant,
whatever happens.
"""

import pathlib
import re
import subprocess
import sys

import mutation_parts

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
DEVICE = ROOT / "compiler/pw-core/src/device_store.rs"
CONTROLS_RS = ROOT / "compiler/pw-core/src/controls.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"
RESUME = ROOT / "compiler/pw-core/src/resume.rs"
SIGNALS = ROOT / "compiler/pw-core/src/signals.rs"

# (what is undone, the test that holds it, file, anchor, replacement)
MUTANTS = [
    # What a use gives a view.
    (
        "a prop's label stays with the page",
        "a_function_in_a_view_reads_what_its_uses_give_it",
        LABELS,
        "                used.props.insert(i, told);\n",
        "                let _ = (i, told);\n",
    ),
    (
        "a prop goes to the parameter after its own",
        "a_function_in_a_view_reads_what_its_uses_give_it",
        LABELS,
        "used.props.insert(i, told)",
        "used.props.insert(i + 1, told)",
    ),
    (
        "a view is read as its own text says",
        "a_layout_is_told_what_its_pages_show_in_it",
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
        "a_name_is_of_one_page",
        CHECK,
        "        let labels = crate::labels::Labels::of_decl_as_used(sigs, hir, id, body, of, out);\n",
        "        let labels = crate::labels::Labels::of_decl(sigs, hir, id, body, of, Some(out));\n",
    ),
    (
        "the first use to give a view anything speaks for every one",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "        for (r, by) in &other.0 {\n",
        "        for (r, by) in other.0.iter().filter(|_| before == 0) {\n",
    ),
    (
        "a second use's props are dropped",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "            grew |= self.props.entry(*i).or_default().join(given);\n",
        "            let held = self.props.entry(*i).or_default();\n"
        "            grew |= held.label().is_public() && held.join(given);\n",
    ),
    (
        "a second use's condition is dropped",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "        let mut grew = self.shown.join(&other.shown);\n",
        "        let mut grew = self.shown.label().is_public() && self.shown.join(&other.shown);\n",
    ),
    (
        "what shows a view is not told it",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "                used.shown = self.told(name, body.node_span(node), decided, shown);\n",
        "                let _ = self.told(name, body.node_span(node), decided, shown);\n",
    ),
    (
        "a view begins under nothing",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "        let shown = self.used.map(|u| u.shown.label()).unwrap_or_default();\n",
        "        let shown = self.used.map(|_| Label::public()).unwrap_or_default();\n",
    ),
    (
        "a view is not read again when it is given more",
        "a_handler_is_told_what_decided_that_it_is_shown",
        CHECK,
        "                grew = true;\n"
        "                left.insert(view);\n",
        "                grew = true;\n",
    ),
    (
        "a function in a view is read once",
        "a_function_in_a_view_reads_what_its_uses_give_it",
        CHECK,
        "        if crossed && !nested {\n",
        "        let _ = nested;\n"
        "        if crossed {\n",
    ),
    # What a module's signal holds, and whose it is.
    (
        "a module's signal is public",
        "a_function_in_a_view_reads_what_its_uses_give_it",
        LABELS,
        "        let held = held.flat_map(|(s, def)| s.held(def, signal));\n",
        "        let held = held.flat_map(|(s, def)| s.held(def, signal)).filter(|_| false);\n",
    ),
    (
        "a signal's path is read by its last name alone",
        "a_modules_signal_carries_what_any_body_beside_it_put_there",
        LABELS,
        "let Some(label) = self.signal(&crate::infer::path_of(body, id))\n",
        "let Some(label) = self.signal(&crate::infer::path_of(body, id)).filter(|_| false)\n",
    ),
    (
        "a signal is told its value and not what decided it",
        "a_handler_is_told_what_decided_that_it_is_shown",
        LABELS,
        "                told.join(&self.told(name, body.expr_span(id), decided, shown));\n",
        "                let _ = self.told(name, body.expr_span(id), decided, shown);\n",
    ),
    (
        "a field put in a signal is lost",
        "a_modules_signal_carries_what_any_body_beside_it_put_there",
        LABELS,
        "                    Expr::Field { base, .. } => target = *base,\n"
        "                    _ => break None,\n",
        "                    _ => break None,\n",
    ),
    (
        "a local binding is taken for the module's signal",
        "a_modules_signal_carries_what_any_body_beside_it_put_there",
        LABELS,
        "            || !self.types.lexical().unbound_path(body, e)\n",
        "",
    ),
    (
        "a signal is each body's own",
        "a_function_in_a_view_reads_what_its_uses_give_it",
        LABELS,
        "        by.get(&def).cloned().unwrap_or_default()\n",
        "        let _ = by;\n"
        "        BTreeSet::from([def])\n",
    ),
    (
        "a signal is one for every page",
        "a_signal_a_view_provides_is_its_own",
        LABELS,
        "        by.get(&def).cloned().unwrap_or_default()\n",
        "        let _ = def;\n"
        "        by.values().flatten().copied().collect()\n",
    ),
    (
        "a view shown by a view is on no page",
        "a_modules_signal_carries_what_any_body_beside_it_put_there",
        CHECK,
        "                left.extend(shows(&def));\n",
        "                if def == whose {\n"
        "                    left.extend(shows(&def));\n"
        "                }\n",
    ),
    (
        "a view that provides a signal reads the page's",
        "a_signal_a_view_provides_is_its_own",
        CHECK,
        "            if (def == whose || !own.contains(&def)) && by",
        "            if (def == whose || !own.contains(&def) || true) && by",
    ),
    (
        "a view that provides a signal has none",
        "a_signal_a_view_provides_is_its_own",
        CHECK,
        "            .chain(own.iter().filter(|v| out.roots.contains_key(v)))\n",
        "            .chain(own.iter().filter(|_| false))\n",
    ),
    (
        "a view no page shows shares its signal with what one does",
        "a_signal_a_view_provides_is_its_own",
        CHECK,
        "            .chain(own.iter().filter(|v| out.roots.contains_key(v)))\n",
        "            .chain(own.iter())\n",
    ),
    (
        "a view no page shows is not read",
        "a_signal_a_view_provides_is_its_own",
        CHECK,
        "            by.entry(*view).or_insert_with(|| BTreeSet::from([*view]));\n",
        "            by.entry(*view).or_default();\n",
    ),
    (
        "a body that only assigns gives nothing",
        "a_modules_signal_carries_what_any_body_beside_it_put_there",
        CHECK,
        "            if assigns || !used.is_empty() || holds {\n",
        "            let _ = assigns;\n"
        "            if !used.is_empty() || holds {\n",
    ),
    (
        "a body that only shows a view gives nothing",
        "a_handler_is_told_what_decided_that_it_is_shown",
        CHECK,
        "            if assigns || !used.is_empty() || holds {\n",
        "            if assigns || holds {\n",
    ),
    (
        "a body that only holds a control gives nothing",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        CHECK,
        "            if assigns || !used.is_empty() || holds {\n",
        "            let _ = holds;\n"
        "            if assigns || !used.is_empty() {\n",
    ),
    (
        "a body is not read again when a signal it names holds more",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        CHECK,
        "                    left.extend(markup.sharing(whose, signal));\n",
        "",
    ),
    # What a handler is told by where it is.
    (
        "a block tells what it holds nothing",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "                    Node::Block { .. } | Node::Branch { .. } => {\n",
        "                    Node::Block { .. } => {}\n"
        "                    Node::Branch { .. } => {\n",
    ),
    (
        "an `{:else if}` tells what follows it nothing",
        "a_handler_is_told_what_decided_that_it_is_shown",
        LABELS,
        "                Node::Branch { .. } => pc = inner,\n",
        "                Node::Branch { .. } => {}\n",
    ),
    (
        "a stream's parts are told nothing",
        "a_handler_is_told_what_decided_that_it_is_shown",
        LABELS,
        'if !crate::controls::switches(body, n, named) {',
        'if tag == "stream" || !crate::controls::switches(body, n, named) {',
    ),
    (
        "a stream's placeholder is told what it answered",
        "a_handler_is_told_what_decided_that_it_is_shown",
        LABELS,
        "                            _ if waits => &pc,\n",
        "                            _ if waits => &inner,\n",
    ),
    (
        'every attribute decides what its element holds',
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        'if !crate::controls::switches(body, n, named) {',
        'if !crate::controls::switches(body, n, named) && false {',
    ),
    (
        "what a handler does decides what its element holds",
        "what_a_browser_raises_tells",
        LABELS,
        "attrs.iter().find(of).filter(|a| a.event().is_none())\n",
        "attrs.iter().find(of)\n",
    ),
    (
        'what is disabled holds what can be used',
        "a_legend_and_a_summary_are_not_switched_off",
        CONTROLS_RS,
        '    !idle(name) && bears_on(name).is_none() && (tag',
        '    !idle(name) && name != "disabled" && bears_on(name).is_none() && (tag',
    ),
    (
        'what is hidden holds what can be used',
        "a_layout_is_told_what_its_pages_show_in_it",
        CONTROLS_RS,
        '    !idle(name) && bears_on(name).is_none() && (tag',
        '    !idle(name) && name != "hidden" && bears_on(name).is_none() && (tag',
    ),
    (
        'what is inert holds what can be used',
        "a_handler_is_told_what_decided_that_it_is_shown",
        CONTROLS_RS,
        '    !idle(name) && bears_on(name).is_none() && (tag',
        '    !idle(name) && name != "inert" && bears_on(name).is_none() && (tag',
    ),
    (
        "a hole decides what is beside it",
        "a_handler_is_told_what_decided_that_it_is_shown",
        LABELS,
        "                    Node::Text(_) | Node::Interpolation(_) => {}\n"
        "                }\n",
        "                    Node::Text(_) | Node::Interpolation(_) => pc = deeper(&pc, &told, e),\n"
        "                }\n",
    ),
    (
        "a node is under nothing",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "            out.insert(n.into(), deeper(&pc, &left.0, left.1));\n",
        "            out.insert(n.into(), (Label::public(), body.root));\n",
    ),
    # What an event hands back.
    (
        "an input hands back nobody's value",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        '            is("value") || bounded',
        '            is("values") || bounded',
    ),
    (
        "which option was chosen is nobody's",
        "an_event_hands_back_what_its_element_was_shown",
        LABELS,
        "        if tag == \"option\"\n"
        "            && let Some(a) =",
        "        if tag == \"options\"\n"
        "            && let Some(a) =",
    ),
    (
        "a box that was checked can only be unchecked",
        "what_is_checked_can_still_be_changed",
        CONTROLS_RS,
        'type_of(attrs) != "checkbox" {\n'
        "        return false;",
        'type_of(attrs) != "check" {\n'
        "        return false;",
    ),
    (
        "an option's text is nobody's",
        "a_value_handed_back_tells_which_values_there_were",
        LABELS,
        "\"output\" | \"textarea\") || tag == \"option\" && !stated {",
        "\"output\" | \"textarea\") || tag == \"options\" && !stated {",
    ),
    (
        "an option's text is told where it states a value",
        "a_value_handed_back_tells_which_values_there_were",
        LABELS,
        "\"output\" | \"textarea\") || tag == \"option\" && !stated {",
        "\"output\" | \"textarea\") || tag == \"option\" && (!stated || true) {",
    ),
    (
        "an event hands back nothing a view in it shows",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "                way.value.push(elsewhere(&handed.value, by));\n",
        "",
    ),
    (
        "an event hands back nothing a view in that view shows",
        "a_value_handed_back_tells_which_values_there_were",
        LABELS,
        "        for v in summaries.markup.all_shown([view]) {\n",
        "        for v in [view] {\n",
    ),
    (
        "an event hands back nothing a view shows of what the device keeps",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        LABELS,
        "                label = label.join(&self.sigs.kept_label(*signal).unwrap_or_default());\n",
        "",
    ),
    (
        "a control of its own is there whatever is",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "        out.decided.extend(self.uses_of(body, n, &[control.is]));\n",
        "",
    ),
    (
        "a control is there where its block is not",
        "a_message_names_what_decides_and_not_what_the_handler_sets",
        LABELS,
        "            ..Way::default()\n"
        "        };\n"
        "        out.decided.extend(self.reached(n));\n",
        "            ..Way::default()\n"
        "        };\n",
    ),
    (
        "a view's control is there where the view is not",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "                way.decided.extend(self.reached(shown.at));\n",
        "",
    ),
    (
        "a view does not say what decided its control",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "                way.decided.push(elsewhere(&handed.decided, by));\n",
        "",
    ),
    (
        "a layout shows all its pages at once",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "        pages => pages.iter().map(Some).collect(),\n",
        "        pages => pages.iter().take(1).map(Some).collect(),\n",
    ),
    (
        "an event does not tell which value it may have",
        "a_value_handed_back_tells_which_values_there_were",
        LABELS,
        "            parts.extend(decided.filter(|(l, ..)| l.join(&around) != around));\n",
        "            let _ = (decided, &around);\n",
    ),
    (
        "what an option is under is not told of its select",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "                    out.decided.extend(option.decided);\n",
        "                    let _ = option.decided;\n",
    ),
    (
        "what an option holds is not told of its select",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "                out.value.extend(option.value);\n",
        "                let _ = option.value;\n",
    ),
    (
        "a key is pressed on a select only where it has an option",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "        if !matches!(control.is, Kind::Focus | Kind::Seen) {\n",
        "        if true {\n",
    ),
    (
        "a view's controls are always there",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "always: there && always,",
        "always: there,",
    ),
    (
        "a view that is always shown never holds what it always does",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CHECK,
        "            if out.always.insert((*def, kind)) {\n",
        "            if false && out.always.insert((*def, kind)) {\n",
    ),
    (
        'what a view holds is not said the first time',
        "enter_presses_a_button_that_a_view_has",
        CHECK,
        '            if held.entry(kind).or_default().join(&handed) | first {\n                grew = true;',
        '            let _ = first;\n            if held.entry(kind).or_default().join(&handed) {\n                grew = true;',
    ),
    (
        "what is in a block is always there",
        "a_layout_is_told_what_its_pages_show_in_it",
        CONTROLS_RS,
        "                        reached: false,\n"
        "                        offered,\n",
        "                        reached,\n"
        "                        offered,\n",
    ),
    (
        "what a switch is around is always there",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "                        reached: reached && plain,\n",
        "                        reached,\n",
    ),
    (
        'a select of one option can be changed',
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        'options().count() > 1',
        'options().count() > 0',
    ),
    (
        "an input that is only read can be changed",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "        \"tabindex\" | \"href\" | \"required\" | ",
        "        \"readonly\" | \"tabindex\" | \"href\" | \"required\" | ",
    ),
    (
        "a radio that is set can be set",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        '    if name == "checked" && k == Kind::Input && tag == "input"',
        '    if false && k == Kind::Input && tag == "input"',
    ),
    (
        "a button that sends nothing sends its form",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "            (\"input\" | \"button\", \"button\" | \"reset\") => vec![Kind::Focus, Kind::Seen],\n",
        "            (\"input\" | \"button\", \"button\" | \"reset\") => SUBMITS.to_vec(),\n",
    ),
    (
        "an input sends a form that has a button",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Default], &[Kind::Input]],\n",
        "            Raised::BySubmitting => &[&[Kind::Input], &[Kind::Submit], &[Kind::Default]],\n",
    ),
    (
        "an input sends no form",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Default], &[Kind::Input]],\n",
        "            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Default]],\n",
    ),
    (
        "a key is pressed on nothing",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "            Raised::ByFocus => &[&[Kind::Focus], &[Kind::Seen]],\n",
        "            Raised::ByFocus => &[&[Kind::Seen]],\n",
    ),
    (
        "nothing is pressed to be given a key",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "            Raised::ByFocus => &[&[Kind::Focus], &[Kind::Seen]],\n",
        "            Raised::ByFocus => &[&[Kind::Focus]],\n",
    ),
    (
        "Tab goes everywhere",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "t.trim().parse::<i32>().is_ok_and(|at| at >= 0)",
        "t.trim().parse::<i32>().is_ok()",
    ),
    (
        "a focus that is lost was always there",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "            \"blur\" if is_a_control(tag) || tabbed(attrs).unwrap_or(tag != \"dialog\") => {\n",
        "            \"blur\" => {\n",
    ),
    (
        "a button that Tab passes by has nothing to press",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "            \"blur\" if is_a_control(tag) || tabbed(attrs)",
        "            \"blur\" if tabbed(attrs)",
    ),
    (
        "a dialog always has the focus itself",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "tabbed(attrs).unwrap_or(tag != \"dialog\") => {\n",
        "tabbed(attrs).unwrap_or(true) => {\n",
    ),
    (
        "a select is seen by what it offers",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "        if !matches!(control.is, Kind::Focus | Kind::Seen) {\n",
        "        if !matches!(control.is, Kind::Focus) {\n",
    ),
    (
        "Escape does not close a modal dialog",
        "a_value_handed_back_tells_which_values_there_were",
        CONTROLS_RS,
        "                Raised::ByDismissing\n"
        "            }\n",
        "                Raised::Somehow\n"
        "            }\n",
    ),
    (
        'a button outside a form that names it is in none',
        "a_name_is_of_one_page",
        LABELS,
        '        if !here.is_empty() {\n',
        '        if !here.is_empty() && false {\n',
    ),
    (
        "a button outside a form is in each",
        "a_value_handed_back_tells_which_values_there_were",
        CONTROLS_RS,
        "        | (Name::Of(a), Name::Of(b)) => a.is_none() || b.is_none() || a == b,\n",
        "        | (Name::Of(a), Name::Of(b)) => {\n"
        "            let _ = (a, b);\n"
        "            true\n"
        "        }\n",
    ),
    (
        "a list suggests nothing",
        "a_value_handed_back_tells_which_values_there_were",
        CONTROLS_RS,
        "        if tag == \"input\"\n"
        "            && let Some(list)",
        "        if tag == \"inputs\"\n"
        "            && let Some(list)",
    ),
    (
        "a length is not said to decide",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "    \"minlength\",\n"
        "    \"maxlength\",\n"
        "];",
        "    \"minlength\",\n"
        "];",
    ),
    (
        "a type is not said to decide",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "        \"type\" => &Kind::ALL,\n",
        "        \"type\" => &[],\n",
    ),
    (
        "the legend of what is disabled is too",
        "a_legend_and_a_summary_are_not_switched_off",
        CONTROLS_RS,
        "        (\"fieldset\", \"disabled\") => \"legend\",\n",
        "",
    ),
    (
        "the summary of what is not open is not shown",
        "a_legend_and_a_summary_are_not_switched_off",
        CONTROLS_RS,
        "        (\"details\", \"open\") => \"summary\",\n",
        "",
    ),
    (
        'any legend is the first',
        "a_legend_and_a_summary_are_not_switched_off",
        CONTROLS_RS,
        '            node if shows_more(node) => return None,\n',
        '            node if shows_more(node) && false => return None,\n',
    ),
    (
        "a details that is not open is not pressed",
        "a_legend_and_a_summary_are_not_switched_off",
        CONTROLS_RS,
        "        && let AttrValue::Expr(e) = open.value\n"
        "    {\n"
        "        by.insert(0, e);\n",
        "        && let AttrValue::Expr(e) = open.value\n"
        "    {\n"
        "        let _ = e;\n",
    ),
    (
        "a layout's slot shows no page",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "            return pages.map(|p| Shown::Page(*p)).collect();\n",
        "            return pages.take(0).map(|p| Shown::Page(*p)).collect();\n",
    ),
    (
        "a body is not read again when a view in it shows more",
        "a_choice_of_one_option_is_none",
        CHECK,
        "            if held.entry(kind).or_default().join(&handed) | first {\n"
        "                grew = true;\n"
        "                left.extend(out.markup.shown_in.get(&def).into_iter().flatten());\n",
        "            if held.entry(kind).or_default().join(&handed) | first {\n"
        "                grew = true;\n",
    ),
    # What HTML makes of what is written (the review of 2026-12-30).
    (
        "a name is read as it is spelled",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "    name.to_ascii_lowercase()\n"
        "}\n"
        "\n"
        "/// Is `a` the attribute",
        "    name.to_string()\n"
        "}\n"
        "\n"
        "/// Is `a` the attribute",
    ),
    (
        "a type is read as it is spelled",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "    written.unwrap_or(\"\").to_ascii_lowercase()\n",
        "    written.unwrap_or(\"\").to_string()\n",
    ),
    (
        "a type is read without the spaces around it",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "    written.unwrap_or(\"\").to_ascii_lowercase()\n",
        "    written.unwrap_or(\"\").trim().to_ascii_lowercase()\n",
    ),
    (
        "an output's text is nobody's",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        LABELS,
        "matches!(tag.as_str(), \"output\" | \"textarea\")",
        "matches!(tag.as_str(), \"textarea\")",
    ),
    (
        "one input submits a form of two",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        LABELS,
        "x.form && !kinds.contains(&Kind::Input)",
        "x.form",
    ),
    (
        "Enter submits a form whose button is off",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "&[&[Kind::Submit], &[Kind::Default], &[Kind::Input]]",
        "&[&[Kind::Submit], &[Kind::Input]]",
    ),
    (
        "a button that is off is not the form's",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "    if idle(&name) || k == Kind::Default && name == \"disabled\" {\n",
        "    if idle(&name) {\n",
    ),
    (
        "Enter does not press a button that is hidden",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "    if idle(&name) || k == Kind::Default && name == \"disabled\" {\n",
        "    if idle(&name) || k == Kind::Default && matches!(&*name, \"disabled\" | \"hidden\") {\n",
    ),
    (
        "one button that is not hidden is all of them",
        "what_a_browser_raises_tells",
        LABELS,
        "(all.clone().all(|w| w.always), all.next()",
        "(all.clone().any(|w| w.always), all.next()",
    ),
    (
        "a hidden button outside a form is not pressed",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "let mut all = ways.iter().chain(&outside);",
        "let mut all = ways.iter();",
    ),
    (
        "one button of a view's is all of them",
        "what_a_browser_raises_tells",
        CHECK,
        "            if !held.views.is_empty() || !buttons.all(|c| c.always) {\n",
        "            if !held.views.is_empty() || !buttons.all(|_| true) {\n",
    ),
    (
        "a view's button is all that its views have",
        "what_a_browser_raises_tells",
        CHECK,
        "            if !held.views.is_empty() || !buttons.all(|c| c.always) {\n",
        "            if !buttons.all(|c| c.always) {\n",
    ),
    (
        "a view of a view's button is all it has",
        "what_a_browser_raises_tells",
        CHECK,
        "        let there = there.get(&view).filter(|_| kind != Kind::Default);\n",
        "        let there = there.get(&view);\n",
    ),
    (
        "what is around an element leaves all of it to be used",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "            apart: apart.contains(&n),\n",
        "            apart: false,\n",
    ),
    (
        'what is around a view leaves all of it to be used',
        "what_most_pages_hold_is_read_as_it_is",
        LABELS,
        'x.apart || self.is_shown(|m| &m.apart)',
        'x.apart',
    ),
    (
        "a field can be filled in where no key types",
        "what_a_browser_raises_tells",
        LABELS,
        "                    true => &[Kind::Limited, Kind::Filled],\n",
        "                    true => &[Kind::Limited],\n",
    ),
    (
        "a form of any method closes its dialog",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "        let closes = tag == \"form\" && computed(\"method\") || computed(\"formmethod\");\n",
        "        let closes = computed(\"formmethod\");\n",
    ),
    (
        "a button of any method closes its dialog",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "        let closes = tag == \"form\" && computed(\"method\") || computed(\"formmethod\");\n",
        "        let closes = tag == \"form\" && computed(\"method\");\n",
    ),
    (
        "a button in no form submits one",
        "what_a_browser_raises_tells",
        LABELS,
        "            Raised::BySubmitting => x.form && ",
        "            Raised::BySubmitting => ",
    ),
    (
        "a form is submitted whatever is in its fields",
        "a_message_names_what_decides_and_not_what_the_handler_sets",
        LABELS,
        "            if raised == Raised::BySubmitting && !x.takes_all {\n",
        "            if false && raised == Raised::BySubmitting && !x.takes_all {\n",
    ),
    (
        "a form that refuses nothing refuses its fields",
        "what_most_pages_hold_is_read_as_it_is",
        LABELS,
        "            if raised == Raised::BySubmitting && !x.takes_all {\n",
        "            if raised == Raised::BySubmitting {\n",
    ),
    (
        "whether a form refuses its fields is not told",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "        also(Kind::Limited, tag == \"form\" && computed(\"novalidate\"));\n",
        "",
    ),
    (
        "no field can be filled in",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "            also(if fills { Kind::Filled } else { Kind::Limited }, true);\n",
        "            let _ = fills;\n"
        "            also(Kind::Limited, true);\n",
    ),
    (
        "every field can be filled in",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "            also(if fills { Kind::Filled } else { Kind::Limited }, true);\n",
        "            let _ = fills;\n"
        "            also(Kind::Filled, true);\n",
    ),
    (
        'a range with nothing in it holds a number',
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        '(Some(Some(least)), Some(Some(most))) => least <= most,',
        '(Some(Some(_)), Some(Some(_))) => true,',
    ),
    (
        "a field nobody can reach is filled in",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "Kind::Filled if around.hid => Kind::Limited,",
        "Kind::Filled if false => Kind::Limited,",
    ),
    (
        "a change is heard past what stops it",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "modifiers.contains(&\"stop\") && !known || ",
        "",
    ),
    (
        "a press submits a form past what prevents it",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        " || modifiers.contains(&\"prevent\") && event != \"submit\"",
        "",
    ),
    (
        "what a form does with its own event hides what is in it",
        "a_layout_is_told_what_its_pages_show_in_it",
        CONTROLS_RS,
        "modifiers.contains(&\"stop\") && !known || modifiers.contains(&\"prevent\") && event != \"submit\"",
        "modifiers.contains(&\"stop\") || modifiers.contains(&\"prevent\")",
    ),
    (
        "an element with nothing in it is pressed",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "Raised::ByPressing | Raised::ByPressingTwice => &[&[Kind::Seen]],",
        "Raised::ByPressing | Raised::ByPressingTwice => &[],",
    ),
    (
        "text is nothing to press",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "                    if !text.trim().is_empty() {\n",
        "                    if false && !text.trim().is_empty() {\n",
    ),
    (
        'every element shows what it holds',
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        '        tag => HOLDS.contains(&tag),\n',
        '        _ => true,\n',
    ),
    (
        "a button that commands another submits its form",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "            &[Kind::Submit, Kind::Default, Kind::Commands, Kind::Names]\n",
        "            &[Kind::Commands, Kind::Names]\n",
    ),
    (
        "what is edited always has the focus",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "control || tag == \"dialog\" || shown && tabbed(attrs).unwrap_or(tag == \"a\")",
        "control || tag == \"dialog\" || shown && tabbed(attrs).unwrap_or(true)",
    ),
    (
        "any tabindex takes the focus",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "t.trim().parse::<i32>().is_ok_and(|at| at >= 0)",
        "t.trim().parse::<i32>().map_or(true, |at| at >= 0)",
    ),
    (
        "what closes a dialog hands back nothing",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "vec![Kind::Submit, Kind::Commands]",
        "vec![Kind::Submit]",
    ),
    (
        "what closes a dialog from outside it hands back nothing",
        "what_names_an_element_tells_it_what_decided_that_it_could",
        LABELS,
        "                    _ => self.naming(body, &x.names, x.at, &kinds, h.at),\n",
        "                    _ => Vec::new(),\n",
    ),
    (
        "Escape closes every dialog",
        "what_names_an_element_tells_it_what_decided_that_it_could",
        CONTROLS_RS,
        "                                    && matches!(by.as_str(), \"any\" | \"closerequest\")\n",
        "                                    && !by.is_empty()\n",
    ),
    (
        "Escape closes no dialog that says how",
        "what_names_an_element_tells_it_what_decided_that_it_could",
        CONTROLS_RS,
        "                                    && matches!(by.as_str(), \"any\" | \"closerequest\")\n",
        "                                    && by.is_empty()\n",
    ),
    (
        "a popover is open",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "if crate::controls::is_opened(body, n) {",
        "if false && crate::controls::is_opened(body, n) {",
    ),
    (
        'what is in a popover opens it',
        "what_acts_on_a_control_tells_it",
        LABELS,
        'if within.contains(at) || around',
        'if around',
    ),
    (
        "what another view names is not looked for",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "if def == own || !markup.together(def, own) {",
        "if true || def == own || !markup.together(def, own) {",
    ),
    (
        "another view names everything",
        "a_value_handed_back_tells_which_values_there_were",
        CONTROLS_RS,
        "        (Name::Id(a), Name::Id(b))\n"
        "        | (Name::Group(a)",
        "        (Name::Id(_), Name::Id(_)) => true,\n"
        "        (Name::Group(a)",
    ),
    (
        'a view that names another element is always shown',
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        LABELS,
        '                handed.decided.join(&told);\n                handed.value.join(&told);\n            }\n        }\n        out\n',
        '                let _ = (told, handed);\n            }\n        }\n        out\n',
    ),
    (
        "another view's list suggests nothing",
        "what_names_an_element_tells_it_what_decided_that_it_could",
        LABELS,
        'out.push((id.name, Kind::Option, self.handed(body, name, &ways)));',
        'let _ = (id.name, ways);',
    ),
    (
        'a body is not read again when another names what is in it',
        "what_names_an_element_tells_it_what_decided_that_it_could",
        CHECK,
        '(grew, again) = (true, true);',
        'grew = true;',
    ),
    (
        "what a view is given decides what is written in it",
        "what_names_an_element_tells_it_what_decided_that_it_could",
        LABELS,
        "                    Node::Element { .. } if !self.shows_at(body, n).is_empty() => {}\n",
        "",
    ),
    (
        "the device rule is not told what names an element",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        LABELS,
        "        let handed = handed.chain(self.named.values().flatten());\n"
        "        used",
        "        let handed = handed.chain(self.named.values().flatten().take(0));\n"
        "        used",
    ),
    # A function named as a handler.
    (
        "a function named as a handler is no call",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "in self.named_handlers(body) {\n",
        "in self.named_handlers(body).into_iter().take(0) {\n",
    ),
    (
        "a function named as a handler is given nothing",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "        told.map(|(label, at)| (at, label)).collect()\n",
        "        told.take(0).map(|(label, at)| (at, label)).collect()\n",
    ),
    (
        "a function named as a handler logs whatever it is given",
        "a_function_named_as_a_handler_is_the_call_it_stands_for",
        LABELS,
        "(e, self.let_through(sig, true, 0, l))",
        "(e, l)",
    ),
    (
        "a function named as a handler is a command",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "            if self.sigs.kind_of(named.sig.definition) != Some(DeclKind::Command) {\n",
        "            if false {\n",
    ),
    (
        "a command named as a handler is sent nothing",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "                Some((value, _)) => self.given(named.at, *value, named.at, out),\n",
        "                Some(_) => {}\n",
    ),
    (
        "nothing decides that a command named as a handler is sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "                None => self.decided(named.at, named.at, out),\n",
        "                None => {}\n",
    ),
    # Who a diagnostic names.
    (
        "a diagnostic does not say who gave the value",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        CHECK,
        "                .find_map(|r| labels.giver(body, value, r))\n",
        "                .find_map(|r| labels.giver(body, value, r).filter(|_| false))\n",
    ),
    (
        "a diagnostic does not say who shows the view",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "Some((self.shower(to)?, \"this\")));",
        "Some((self.shower(to).filter(|_| false)?, \"this\")));",
    ),
    (
        "a diagnostic does not say who shows what raises the event",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "        let raises = self.hander(*cause, to, |h| &h.decided);\n",
        "        let raises = self.hander(*cause, to, |h| &h.decided).filter(|_| false);\n",
    ),
    (
        "the view that passes a value on is said to give it",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "        let part = |r: &Restriction| match from(r) {\n",
        "        let part = |r: &Restriction| match from(r).filter(|_| false) {\n",
    ),
    (
        "a diagnostic does not say which view passed the value on",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        LABELS,
        "                by_way_of: Some(name.to_string()),\n",
        "                by_way_of: None,\n",
    ),
    (
        "a diagnostic does not name the signal",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        CHECK,
        "        if labels.names_a_signal(body, id) && !labels",
        "        if false && labels.names_a_signal(body, id) && !labels",
    ),
    (
        "the page that asks the device is any that shows the view",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        DEVICE,
        "        let (by, origin) = match self.labels.decider(e, &Restriction::Device) {\n",
        "        let (by, origin) = match label.restrictions().find_map(|r| self.labels.decider(e, r)) {\n",
    ),
    # What the device rule reads.
    (
        "the device rule reads a view as its own text says",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "            crate::labels::Labels::of_decl_as_used(sigs, hir, id, body, &imports, summaries);\n",
        "            crate::labels::Labels::of_decl(sigs, hir, id, body, &imports, Some(summaries));\n",
    ),
    (
        "the device rule is not told what another body brings",
        "a_view_is_told_every_use_of_it_and_who_uses_it",
        DEVICE,
        "        let holds_one = names_one || summaries.brings(def, &Restriction::Device);\n",
        "        let holds_one = names_one;\n",
    ),
    (
        "what a view keeps of its prop is told in the view too",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "        let own = own.filter(|r| says(&alone, r) || !says(&given, r));\n",
        "        let own = own.filter(|r| says(&alone, r) || !says(&given, r) || true);\n",
    ),
    (
        "what a view has by a signal as well as by its prop is told nowhere",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "        let own = own.filter(|r| says(&alone, r) || !says(&given, r));\n",
        "        let own = own.filter(|r| says(&alone, r) && !says(&given, r));\n",
    ),
    (
        "what shows a view says nothing of what the view keeps",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "        let own = own.filter(|r| says(&alone, r) || !says(&given, r));\n",
        "        let own = own.filter(|r| says(&alone, r));\n",
    ),
    (
        "the device rule is not told what a signal brings",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        LABELS,
        "        used.chain(held)\n",
        "        used.chain(held.take(0))\n",
    ),
    (
        "the device rule is not told what a page shows",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        LABELS,
        "        used.chain(held)\n",
        "        used.take(0).chain(held)\n",
    ),
    (
        "the device rule is not told what a view in an element brings",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        LABELS,
        "            .chain(handed.map(|(_, handed)| &handed.value))\n",
        "            .chain(handed.take(0).map(|(_, handed)| &handed.value))\n",
    ),
    (
        "a form ends where the view in it begins",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "            in_a_form: summaries.markup.in_a_form.contains(&def),\n",
        "            in_a_form: false,\n",
    ),
    (
        "a control outside a form is in none",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "(control && crate::controls::attribute(attrs, \"form\").is_some())",
        "(control && crate::controls::attribute(attrs, \"forms\").is_some())",
    ),
    (
        "another page's names are this one's",
        "a_name_is_of_one_page",
        LABELS,
        "if def == own || !markup.together(def, own) {",
        "if def == own {",
    ),
    (
        'a layout is no part of the pages in it',
        "a_layout_is_told_what_its_pages_show_in_it",
        CHECK,
        'left.extend(out.slots.get(&def).into_iter().flatten());\n            }\n        }\n        all',
        '}\n        }\n        all',
    ),
    (
        "a label's `for` decides nothing",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "        \"for\" => &[Kind::Labels],\n",
        "        \"for\" => &[],\n",
    ),
    (
        "a radio button that is checked is changed alone",
        "a_group_of_radio_buttons_is_of_one_form",
        LABELS,
        "                let others = self.naming(body, group.as_slice(), n, &[Kind::Radio], by);\n"
        "                out.decided",
        "                let others = self.naming(body, group.as_slice(), n, &[], by);\n"
        "                out.decided",
    ),
    (
        "a group's name decides nothing",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'if k == Kind::Radio && name == "name" {',
        'if false {',
    ),
    (
        "every group is one",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "        | (Name::Group(a), Name::Group(b))\n"
        "        | (Name::Of(a), Name::Of(b)) =>",
        "        | (Name::Of(a), Name::Of(b)) if { let _ = (a, b); false } => false,\n"
        "        (Name::Group(_), Name::Group(_)) => true,\n"
        "        (Name::Id(a), Name::Id(b)) | (Name::Of(a), Name::Of(b)) =>",
    ),
    (
        "anyone can open every details",
        "a_handler_is_told_what_decided_that_it_is_shown",
        CONTROLS_RS,
        "                return leaves(tag, attrs, known);\n",
        "                let _ = (attrs, known);\n"
        "                return true;\n",
    ),
    (
        "nobody can open a details",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "            _ => {}\n"
        "        }\n"
        "    }\n"
        "    true\n"
        "}\n"
        "\n"
        "/// Each `<summary>`",
        "            _ => {}\n"
        "        }\n"
        "    }\n"
        "    false\n"
        "}\n"
        "\n"
        "/// Each `<summary>`",
    ),
    (
        'a summary in a block is not the first',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '            node if shows_more(node) => return false,\n',
        '            node if shows_more(node) && false => return false,\n',
    ),
    (
        "what is written open is shut",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "open.is_some_and(|a| !matches!(a.value, AttrValue::Expr(_)))\n"
        "        || has_a_summary",
        "false && open.is_some()\n"
        "        || has_a_summary",
    ),
    (
        'what a summary says of itself is not told',
        "a_handler_is_told_what_decided_that_it_is_shown",
        CONTROLS_RS,
        '                by.extend(shut.filter_map(',
        '                by.extend(shut.filter(|_| false).filter_map(',
    ),
    (
        'what shows another summary is not told',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '                by.extend(node.exprs().into_iter().map(|(_, e)| e));\n                left',
        '                left',
    ),
    (
        'a legend that may be the first is',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'if tag == "fieldset" && attribute(attrs, "disabled").is_some())\n',
        'if tag == "fieldset" && attribute(attrs, "disabled").is_some() && false)\n',
    ),
    (
        'a label is of what is not in it',
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        'around && !body.walk_markup(&[*at]).contains(&n)',
        'around && false',
    ),
    (
        'one label of two tells',
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        'let shown = !self.is_shown(|m| &m.shut) && labels.iter().any(|way| way.always);',
        'let shown = false;',
    ),
    (
        'a label that is shut is there',
        "what_can_always_be_used_is_there_to_use",
        LABELS,
        '        out.always = !self.shut.contains(&n)\n',
        '        out.always = true\n',
    ),
    (
        'a label in a block is always there',
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        '            && self.is_always_reached(body, n)\n',
        '',
    ),
    (
        'a label with nothing in it is pressed',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '        if !seen.iter().any(|way| way.always) {\n',
        '        if false {\n',
    ),
    (
        'what is shut away needs no label',
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        '            && (!control.always || shut)\n',
        '            && !control.always\n',
    ),
    (
        'a form takes what is no address',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'if field && (limits.any(|l| has(l)) || address && has("value")) {',
        'if field && limits.any(|l| has(l)) {',
    ),
    (
        'an address of any length can be typed',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'let long = || !is_an_address(&of_type) && between',
        'let long = || between',
    ),
    (
        'what a field holds decides nothing',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '            out.decided.extend(out.value.iter().cloned());\n',
        '',
    ),
    (
        "what a field holds always decides",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "            && (control.around.hid || shut || !crate::controls::is_open(tag, attrs))\n",
        "",
    ),
    (
        'an answer that is empty is one',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '                    if control.is == Kind::Limited {\n',
        '                    if false {\n',
    ),
    (
        "no number has a step",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "                \"step\" => stepped(),\n",
        "                \"step\" => false,\n",
    ),
    (
        "every number has a step",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "                \"step\" => stepped(),\n",
        "                \"step\" => true,\n",
    ),
    (
        "no day is from another on",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "\"date\" | \"month\" | \"week\" | \"datetime-local\" => match",
        "\"month\" | \"week\" | \"datetime-local\" => match",
    ),
    (
        "a day may be before the first",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "least.len() == long && most.len() == long && least <= most",
        "least.len() == long && most.len() == long",
    ),
    (
        "no length is reached",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "                \"minlength\" => long(),\n",
        "                \"minlength\" => false,\n",
    ),
    (
        "every length is reached",
        "what_can_always_be_used_is_there_to_use",
        CONTROLS_RS,
        "                \"minlength\" => long(),\n",
        "                \"minlength\" => true,\n",
    ),
    (
        "a pattern that may be left is not",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "                \"pattern\" => !required,\n",
        "                \"pattern\" => false,\n",
    ),
    (
        "a pattern can be answered",
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        "                \"pattern\" => !required,\n",
        "                \"pattern\" => true,\n",
    ),
    (
        'no choice has an answer',
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        CONTROLS_RS,
        '&& options().any(|o| answers(body, o.at)) =>',
        '&& false =>',
    ),
    (
        'every choice has an answer',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '&& options().any(|o| answers(body, o.at)) =>',
        '=>',
    ),
    (
        'an empty answer is one',
        "what_is_not_known_to_leave_a_control_as_it_was_tells",
        CONTROLS_RS,
        'a.value.text().is_some_and(|v| !v.is_empty())',
        'a.value.text().is_some()',
    ),
    (
        'a button that asks nothing tells nothing',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '                    out.extend(skips.flat_map(|w| w.decided));\n',
        '                    let _ = skips.count();\n',
    ),
    (
        'a button that asks nothing always tells',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '                if fields.peek().is_some() {\n',
        '                let _ = fields.peek();\n                if true {\n',
    ),
    (
        'Enter presses no button',
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        '                    out.extend(self.entered(body, x, page, handler));\n',
        '                    let _ = self.entered(body, x, page, handler);\n',
    ),
    (
        "Enter always tells",
        "what_can_always_be_used_is_there_to_use",
        LABELS,
        "if raised == Raised::ByPressing && (unseen || !there) {",
        "if raised == Raised::ByPressing {",
    ),
    (
        "a form's fields are not asked of where its button is shut in it",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        "(unseen || !there)",
        "({ let _ = unseen; !there })",
    ),
    (
        "a text is never empty",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "see(&mut out, reached && has_letters(body, *e), false);",
        "see(&mut out, reached, false);",
    ),
    (
        "a text is always empty",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "see(&mut out, reached && has_letters(body, *e), false);",
        "see(&mut out, reached && has_letters(body, *e) && false, false);",
    ),
    (
        'a hole is a letter',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '            _ => return holes == 0 && c.is_alphanumeric(),',
        '            _ => return c.is_alphanumeric(),',
    ),
    (
        'an empty text tells nothing',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '            out.decided.push((self.label(body, *e), *e, None));\n',
        '            let _ = e;\n',
    ),
    (
        'a link with no text is not pressed',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'if has("href") => vec![Kind::Focus, Kind::Seen],',
        'if has("href") => vec![Kind::Focus],',
    ),
    (
        "a link is there only where it has a text",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        "is_a_control(tag) || link && tabbed(attrs).unwrap_or(true)",
        "{ let _ = link; is_a_control(tag) }",
    ),
    (
        "a link that Tab passes by is pressed",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "is_a_control(tag) || link && tabbed(attrs).unwrap_or(true)",
        "is_a_control(tag) || link",
    ),
    (
        'an item takes no room',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '"fieldset" | "li" | "q"',
        '"fieldset" | "q"',
    ),
    (
        'every element takes room',
        "what_can_always_be_used_is_there_to_use",
        CONTROLS_RS,
        '            _ if empties(tag) => vec![],\n',
        '            _ if empties(tag) && false => vec![],\n',
    ),
    (
        'a details has no summary of its own to use',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '("summary" | "dialog" | "details", _) => vec![Kind::Focus, Kind::Seen],',
        '("details", _) => vec![Kind::Seen],\n            ("summary" | "dialog", _) => vec![Kind::Focus, Kind::Seen],',
    ),
    (
        'Escape closes a dialog that something keeps it from',
        "what_acts_on_a_control_tells_it",
        LABELS,
        'Raised::ByDismissing if apart => Raised::ByClosing,',
        'Raised::ByDismissing if false => Raised::ByClosing,',
    ),
    (
        'anything in a dialog may close it',
        "a_value_handed_back_tells_which_values_there_were",
        CONTROLS_RS,
        '            "close" if tag == "dialog" => Raised::ByClosing,\n',
        '',
    ),
    (
        'nothing in a dialog closes it',
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        '"close" if tag == "dialog" => Raised::ByClosing,',
        '"close" if tag == "dialog" => Raised::ByDismissing,',
    ),
    (
        'one of two that open a popover tells',
        "what_acts_on_a_control_tells_it",
        LABELS,
        'let shown = !self.is_shown(|m| &m.shut) && ways.iter().any(|way| way.always);',
        'let shown = false;',
    ),
    (
        'what hides a popover opens it',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'matches!(name.as_str(), "type" | "tabindex" | "popovertarget")',
        'matches!(name.as_str(), "type" | "tabindex" | "popovertarget" | "popovertargetaction")',
    ),
    (
        'HTML tells one case from another',
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        '            _ if tag != known && !DRAWN.contains(&tag) => Kind::ALL.to_vec(),\n',
        '',
    ),
    (
        "a picture's own name is another's",
        "what_can_always_be_used_is_there_to_use",
        CONTROLS_RS,
        'if tag != known && !DRAWN.contains(&tag)',
        'if tag != known',
    ),
    (
        'a bar shows any number',
        "what_acts_on_a_control_tells_it",
        LABELS,
        '            is("value") || bounded && (is("max") || is("min"))\n',
        '            is("value") || bounded && false\n',
    ),
    # What a form, a label and a button are, as the fifth review had them.
    (
        "a button says what is in it",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "pressed: around.pressed || is_pressed(tag, attrs),",
        "pressed: around.pressed,",
    ),
    (
        "a label is pressed by the button in it",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "acts: around.acts || is_interactive(tag, attrs) && !itself,",
        "acts: { let _ = itself; around.acts },",
    ),
    (
        "what is in a label does nothing for it",
        "a_group_that_is_off_together_is_asked_for_nothing",
        CONTROLS_RS,
        "is_interactive(tag, attrs) && !itself,",
        "{ let _ = itself; is_interactive(tag, attrs) },",
    ),
    (
        "a button there says that a text is",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "enough.contains(&(is, false)) || control && enough.contains(&(is, true));",
        "enough.contains(&(is, false)) || { let _ = control; enough.contains(&(is, true)) };",
    ),
    (
        "a picture never has the focus",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "let shown = HOLDS.contains(&tag) || SHOWN.contains(&tag);",
        "let shown = HOLDS.contains(&tag);",
    ),
    (
        "what is not shown has the focus",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "|| shown && tabbed(attrs)",
        "|| { let _ = shown; true } && tabbed(attrs)",
    ),
    (
        "no time is in a range",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "\"time\" => written(\"min\") != Some(None) && written(\"max\") != Some(None),",
        "\"time\" => false,",
    ),
    (
        "every time is in a range",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "\"time\" => written(\"min\") != Some(None) && written(\"max\") != Some(None),",
        "\"time\" => true,",
    ),
    (
        "a month is as long as a day",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "                    \"month\" => 7,\n",
        "                    \"month\" => 10,\n",
    ),
    (
        "a week is as long as a day",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "                    \"week\" => 8,\n",
        "                    \"week\" => 10,\n",
    ),
    (
        "an hour of a day is as long as a day",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "                    _ => 16,\n",
        "                    _ => 10,\n",
    ),
    (
        "a text of no length can be typed",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "long() && number(\"maxlength\") >= Some(Some(1.0))",
        "long()",
    ),
    (
        "another option may not be chosen",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "        \"selected\" => &[],\n",
        "        \"selected\" => &[Kind::Choice, Kind::Option],\n",
    ),
    (
        "a longest text is none",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "            n.is_ok_and(|n| n > 0)\n",
        "            n.is_ok_and(|_| false)\n",
    ),
    (
        "a longest text of none is some",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "            n.is_ok_and(|n| n > 0)\n",
        "            n.is_ok()\n",
    ),
    (
        "a field of some days is of none",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "name == \"step\" || of(\"min\") != of(\"max\")",
        "name == \"step\" || { let _ = &of; false }",
    ),
    (
        "a field of one day is of some",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "name == \"step\" || of(\"min\") != of(\"max\")",
        "name == \"step\" || { let _ = &of; true }",
    ),
    (
        "a button in a form opens what it names",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "\"button\" => of_type == \"button\" || !in_a_form,",
        "\"button\" => { let _ = in_a_form; true },",
    ),
    (
        "a button in no form opens nothing",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "\"button\" => of_type == \"button\" || !in_a_form,",
        "\"button\" => { let _ = in_a_form; of_type == \"button\" },",
    ),
    (
        "any field opens what it names",
        "what_most_pages_hold_is_read_as_it_is",
        CONTROLS_RS,
        "                || !in_a_form && matches!(of_type.as_str(), \"submit\" | \"image\" | \"reset\")\n",
        "                || !in_a_form\n",
    ),
    (
        "a view's button is in no form",
        "a_label_does_what_it_may",
        LABELS,
        "let in_a_form = self.in_forms.contains(&n) || self.is_shown(|m| &m.in_a_form);",
        "let in_a_form = self.in_forms.contains(&n);",
    ),
    (
        "what is in a form is in none",
        "what_most_pages_hold_is_read_as_it_is",
        LABELS,
        "let in_a_form = self.in_forms.contains(&n) || self.is_shown(|m| &m.in_a_form);",
        "let in_a_form = self.is_shown(|m| &m.in_a_form);",
    ),
    (
        "a label of a button is of its text",
        "what_is_around_a_view_is_what_is_pressed",
        LABELS,
        "let here = held.controls.iter().filter(|c| presses.contains(&c.is));",
        "let here = held.controls.iter().filter(|c| c.is == Kind::Seen);",
    ),
    (
        "a label of a view's button is of its text",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "seen.extend(self.ways(body, &held, None, &presses, by));",
        "seen.extend(self.ways(body, &held, None, &[Kind::Seen], by));",
    ),
    (
        "which was checked is not handed back",
        "what_most_pages_hold_is_read_as_it_is",
        LABELS,
        "            out.value.extend(checked.clone());\n",
        "",
    ),
    (
        "which was checked says nothing of the only one",
        "a_form_in_a_stream_is_as_one_in_a_block",
        LABELS,
        "                out.decided.extend(checked);\n",
        "",
    ),
    (
        "one that was checked may not be changed",
        "what_is_checked_can_still_be_changed",
        LABELS,
        "                out.always |= all.any(|c| c.at == n && c.is == Kind::Radio && c.always);\n",
        "                let _ = all.next();\n",
    ),
    (
        "Enter presses a button that can be seen",
        "what_most_pages_hold_is_read_as_it_is",
        LABELS,
        "if outside || self.unseen.contains(&c.at) {",
        "if outside || true {",
    ),
    (
        "Enter presses no button of a view",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "                forms.insert((self.form_of(body, shown.at), None));\n",
        "",
    ),
    (
        "a form has no field that names it",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "                    out.extend(self.naming(body, name.as_slice(), form, &asks, by));\n",
        "                    let _ = name;\n",
    ),
    (
        "a form has no field in it",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "let mut held = Held::of(body, &[form], &|n| self.shows_at(body, n));",
        "let mut held = Held::default();",
    ),
    (
        "a button that names a form is in none",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        "if names(n) || elsewhere {",
        "if { let _ = names(n); elsewhere } {",
    ),
    (
        "a view's button that names a form is in none",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "if names(n) || elsewhere {",
        "if { let _ = elsewhere; names(n) } {",
    ),
    (
        "a form around a view has no fields here",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "                    out.extend(of(&self.all, &asks));\n",
        "",
    ),
    (
        "a form around a view has no fields there",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "                        Called::by(Name::Form(None)),\n"
        "                        Called::by(Name::Of",
        "                        Called::by(Name::Of",
    ),
    (
        "a button beside a form is in it",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "filter(|f| *f != n && body.walk_markup(&[*f]).contains(&n));",
        "filter(|f| *f != n);",
    ),
    (
        "what a form asks decides that a field was changed",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        "Raised::ByChanging => self.uses_of(body, x.at, &[Kind::Input, Kind::Choice]),",
        "Raised::ByChanging => self.uses_of(body, x.at, &Kind::ALL),",
    ),
    (
        "a view that only has a text has none",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "                if handed.is_none() && !always {\n",
        "                if handed.is_none() {\n",
    ),
    (
        "a view called as a type is none",
        "a_view_may_be_called_as_a_type_or_a_query_is",
        SIGNALS,
        "sigs.workspace().resolve_in(unit, Namespace::Ui, tag)",
        "{ let _ = Namespace::Ui; sigs.workspace().resolve(unit, tag) }",
    ),
    (
        "what a view called as a type renders is not asked",
        "a_view_may_be_called_as_a_type_or_a_query_is",
        CHECK,
        "        workspace.resolve_in(unit, crate::resolve::Namespace::Ui, tag)\n    else {\n",
        "        workspace.resolve(unit, tag)\n    else {\n",
    ),
    (
        "a view called as a type captures nothing",
        "views_compose::what_a_view_captures_is_checked_where_it_is_given",
        RESUME,
        "ws.resolve_in(at, crate::resolve::Namespace::Ui, tag)",
        "ws.resolve(at, tag)",
    ),
    (
        "what an option says is not sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "&& crate::controls::says_its_value(self.body, node)",
        "&& false && crate::controls::says_its_value(self.body, node)",
    ),
    (
        "what an option of another value says is sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CONTROLS_RS,
        "if tag == \"option\" && attribute(attrs, \"value\").is_none())",
        "if tag == \"option\" && !attrs.iter().any(|_| false))",
    ),
    # What the sixth review found.
    (
        "an iframe shows what it holds",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "\"canvas\", \"details\", \"img\", \"meter\"",
        "\"canvas\", \"details\", \"iframe\", \"img\", \"meter\"",
    ),
    (
        "a text in a button is what is around it",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "(Kind::Text, true, always && !around.acts && !acts)",
        "(Kind::Text, true, always)",
    ),
    (
        "a text in a button is not told of",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "(Kind::Text, true, always && !around.acts && !acts)",
        "(Kind::Text, !around.acts && !acts, always)",
    ),
    (
        "a button that is off is out of its form",
        "enter_in_a_field_outside_a_form_that_nobody_sees",
        CONTROLS_RS,
        "let there = (reached || k == Kind::Default && around.stands)",
        "let there = reached",
    ),
    (
        "a field that is off is asked for",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "Kind::Filled if around.hid => Kind::Limited,",
        "Kind::Filled if around.shut => Kind::Limited,",
    ),
    (
        "a choice nobody can reach is made",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        CONTROLS_RS,
        "                                    && !around.hid\n",
        "",
    ),
    (
        "what hides all that a form holds hides some",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "false => plain(body, at, own) || own && hides(body, at),",
        "false => plain(body, at, own),",
    ),
    (
        "a hidden button stands in its form",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "stands: around.stands && !hid,",
        "stands: around.stands,",
    ),
    (
        "a button in a block stands in its form",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "                            stands: false,\n",
        "",
    ),
    (
        "an option in a group that is off can be chosen",
        "what_may_be_chosen_is_of_its_group",
        CONTROLS_RS,
        "    !option.around.shut && attrs_of.all(",
        "    attrs_of.all(",
    ),
    (
        "an option that is off can be chosen",
        "an_option_that_nobody_can_choose_may_be_the_one_chosen",
        CONTROLS_RS,
        "!option.around.shut && attrs_of.all(|a| leaves_on(tag, attrs, Kind::Option, a, false))",
        "!option.around.shut && attrs_of.all(|_| true)",
    ),
    (
        "which form a field is of is not told",
        "enter_in_a_colour_submits_nothing",
        CONTROLS_RS,
        "        \"form\" => !matches!(k, Kind::Submit | Kind::Default | Kind::Skips),\n",
        "",
    ),
    (
        "radio buttons of no name are a group",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "named.filter(|a| a.from.is_some() || !matches!(&a.name, Name::Group(Some(n)) if n.is_empty()))",
        "named",
    ),
    (
        "a checkbox is of a group",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CONTROLS_RS,
        "group_of(attrs).filter(|_| radio)",
        "group_of(attrs)",
    ),
    (
        "a radio button in another form is a peer",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "(Some(a), Some(b)) if a == b =>",
        "(Some(_), Some(_)) =>",
    ),
    (
        "every branch is one",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                        branch += 1;\n",
        "",
    ),
    (
        "a dialog is open",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "if tag == \"dialog\" || attribute(attrs, \"popover\").is_some())",
        "if tag != \"dialogs\" && attribute(attrs, \"popover\").is_some())",
    ),
    (
        "a button that names its form is not always there",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "let always = !self.shut.contains(&n) && (there(is) || sent);",
        "let _ = sent; let always = !self.shut.contains(&n) && there(is);",
    ),
    (
        "a button that names its form is there wherever it is",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "                    && self.is_always_reached(body, n);\n"
        "                let always",
        "                    ;\n"
        "                let always",
    ),
    (
        "a button that names its form is there whatever it says",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "        && (attrs.iter()).all(|a| is_named(a, \"form\") || leaves_on(tag, attrs, k, a, false))\n",
        "",
    ),
    (
        "a view in a button is pressed",
        "what_is_around_a_view_is_what_is_pressed",
        LABELS,
        "if *kind == Kind::Seen && shown.around.pressed {",
        "if false && *kind == Kind::Seen && shown.around.pressed {",
    ),
    (
        "a view's button that is off is out of its form",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "Kind::Default => shown.around.stands,",
        "Kind::Default => shown.always,",
    ),
    (
        "another of the group that is checked is not told of",
        "a_group_of_radio_buttons_is_of_one_form",
        LABELS,
        "                    way.decided.push((self.label(body, e), e, None));\n"
        "                }\n"
        "                way",
        "                    let _ = e;\n"
        "                }\n"
        "                way",
    ),
    (
        "a view's option that is off is no matter",
        "an_option_that_nobody_can_choose_may_be_the_one_chosen",
        LABELS,
        "                && !offers.views.iter().any(|v| partial(v.is))",
        "",
    ),
    (
        "a view's views have no option that is off",
        "a_choice_of_one_option_is_none",
        LABELS,
        "let mut shown = s.markup.all_shown([view]).into_iter();\n"
        "                shown.any(|d| s.markup.partial",
        "let mut shown = [view].into_iter();\n"
        "                shown.any(|d| s.markup.partial",
    ),
    (
        "which option is chosen is no matter",
        "an_option_that_nobody_can_choose_may_be_the_one_chosen",
        LABELS,
        "                    out.decided.push((self.label(body, e), e, None));\n"
        "                }\n"
        "            }\n"
        "            let views",
        "                    let _ = e;\n"
        "                }\n"
        "            }\n"
        "            let views",
    ),
    (
        "which option of a view is chosen is no matter",
        "an_option_that_nobody_can_choose_may_be_the_one_chosen",
        LABELS,
        "            out.decided.extend(views.into_iter().flat_map(|w| w.value));\n",
        "            let _ = views;\n",
    ),
    (
        "a form is not told that a box is checked",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "            if let Some(AttrValue::Expr(e)) = a.map(|a| &a.value) {\n"
        "                out.value.push",
        "            if false && let Some(AttrValue::Expr(e)) = a.map(|a| &a.value) {\n"
        "                out.value.push",
    ),
    (
        "a form is not told of the others of a group",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "            out.value.extend(others.into_iter().flat_map(|w| w.decided));\n",
        "            let _ = others;\n",
    ),
    (
        "a form tells what each field holds",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "                if !as_it_is {\n",
        "                if false && !as_it_is {\n",
    ),
    (
        "a form tells what each field elsewhere holds",
        "what_a_key_leaves_is_what_is_always_there",
        LABELS,
        "                for way in &mut others {\n"
        "                    way.value.clear();\n"
        "                }\n",
        "",
    ),
    (
        "what a form holds where nobody can change it is not told",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "out.extend(fields.flat_map(|w| w.decided.into_iter().chain(w.value)));",
        "out.extend(fields.flat_map(|w| w.decided));",
    ),
    (
        "a button outside that is always there is not looked for",
        "a_button_beside_its_form_sends_that_wherever_it_is",
        LABELS,
        "                    && outside.iter().any(|w| w.always)\n"
        "                {\n"
        "                    break;",
        "                    && outside.iter().any(|w| w.always)\n"
        "                {",
    ),
    (
        "a button outside that may be there is all there is",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "                    && outside.iter().any(|w| w.always)\n"
        "                {\n"
        "                    break;",
        "                    && !outside.is_empty()\n"
        "                {\n"
        "                    break;",
    ),
    (
        "Enter presses any button of its form",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "let first = first.take_while(|c| Some(c.at) != button);",
        "let first = first.take_while(|_| false && button.is_some());",
    ),
    (
        "Enter presses a button whatever is before it",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "if button.is_some() && first.iter().any(|c| c.always && c.is == Kind::Submit) {",
        "if false && button.is_some() && first.iter().any(|c| c.always && c.is == Kind::Submit) {",
    ),
    (
        "Enter stops at a button that is off",
        "enter_presses_the_first_button_there_is",
        LABELS,
        "first.iter().any(|c| c.always && c.is == Kind::Submit)",
        "first.iter().any(|c| c.always)",
    ),
    (
        "what nothing opens is kept from use by a signal",
        "a_message_names_what_decides_and_not_what_the_handler_sets",
        LABELS,
        "        if both && self.is_set(body, pc.1) && !self.is_set(body, cause) {",
        "        if false && both && self.is_set(body, pc.1) && !self.is_set(body, cause) {",
    ),
    (
        "a signal is set wherever it is read",
        "a_message_names_what_decides_and_not_what_the_handler_sets",
        LABELS,
        "e != body.root && within.any(|e| self.signal_at(body, e).is_some())",
        "e != body.root && within.any(|_| true)",
    ),
    (
        "what an option of a view says is not sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CHECK,
        "            out.said.extend(views);\n",
        "            let _ = views;\n",
    ),
    (
        "what a view in an option's view says is not sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CHECK,
        "    out.said = out.all_shown(out.said.iter().copied());\n",
        "",
    ),
    (
        "what a list suggests is sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        DEVICE,
        "&& !self.listed.contains(&node)",
        "&& (true || !self.listed.contains(&node))",
    ),
    (
        "a button names no form in another view",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        "                        Called::by(Name::Of(named.clone())),\n",
        "",
    ),
    (
        "a field elsewhere does not name the form of a button",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        "                        Called::by(Name::Id(named)),\n",
        "",
    ),
    (
        "a form whose name is computed is not the one named",
        "enter_presses_a_button_that_a_view_has",
        LABELS,
        "        Name::Of(Some(_)) => of(name.clone()).chain(of(Name::Of(None))).collect(),\n",
        "        Name::Of(Some(_)) => of(name.clone()).collect(),\n",
    ),
    (
        "a form that a view's button names is known",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        LABELS,
        "let named = named.and_then(|a| a.value.text()).map(str::to_string);",
        "let named = Some(named.and_then(|a| a.value.text()).unwrap_or_default().to_string());",
    ),
    # What is outside a form that is shut, and what is beside it.
    (
        "what is outside a form that is shut is not told",
        "what_a_browser_raises_tells",
        LABELS,
        "            out.extend(told);\n",
        "            let _ = told;\n",
    ),
    (
        "what is around a view is not around its views",
        "what_most_pages_hold_is_read_as_it_is",
        CHECK,
        "        out.all_shown(views)\n"
        "    });",
        "        views\n"
        "    });",
    ),
    (
        "what is around a slot is not around its pages",
        "what_most_pages_hold_is_read_as_it_is",
        CHECK,
        "        views.extend(pages.flatten());\n",
        "        views.extend(pages.flatten().filter(|_| false));\n",
    ),
    (
        "a view in what is not known is as it is alone",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CHECK,
        "        |body, n| !crate::controls::is_known(body, n),\n",
        "        |_, _| false,\n",
    ),
    (
        "a view in a set that is off is hidden",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CHECK,
        "        crate::controls::may_hide,\n",
        "        crate::controls::may_shut,\n",
    ),
    (
        "a view in what is hidden is seen",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CHECK,
        "        crate::controls::may_hide,\n",
        "        |_, _| false,\n",
    ),
    (
        "what shuts all of it shuts some",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        'leaves_all(body, n, &["hidden", "inert", "open", "popover", "closedby"])',
        "leaves_all(body, n, &[])",
    ),
    (
        "a set that is off shuts some",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CONTROLS_RS,
        '"closedby", "disabled"];',
        '"closedby"];',
    ),
    (
        "a part of a stream may shut some",
        "a_form_in_a_stream_is_as_one_in_a_block",
        CONTROLS_RS,
        "    is_a_part(tag)\n"
        "        || (HOLDS",
        "    false\n"
        "        || (HOLDS",
    ),
    (
        "a part of a stream may shut all of it",
        "a_form_in_a_stream_is_as_one_in_a_block",
        CONTROLS_RS,
        "        Node::Element { tag, .. } if is_a_part(tag) => false,\n",
        "",
    ),
    (
        "a label checks no box",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "self.naming(body, &names, n, &[Kind::Labels], by)",
        "self.naming(body, &names, n, &[], by)",
    ),
    (
        "a label around it is of all in it",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "(!around || crate::controls::is_first_in(body, *at, n))",
        "(!around || true)",
    ),
    (
        "a label is of what it names alone",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "        names.push(Called::by(Name::Label(None)));\n"
        "        self.naming",
        "        self.naming",
    ),
    (
        "a label in a view that is shut is always there",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "let shown = !self.is_shown(|m| &m.shut) && labels",
        "let shown = labels",
    ),
    (
        "a label elsewhere is not of what a view in a view holds",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "called: ways.iter().any(|way| way.called),",
        "called: false,",
    ),
    (
        "a group of options holds none",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        'let plain = match tag == "optgroup" {',
        'let plain = match tag == "optgroup" && false {',
    ),
    (
        "one that may be checked is not to be filled in",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        CONTROLS_RS,
        '"disabled" | "required" | "checked" | "form" => true,',
        '"disabled" | "required" | "form" => true,',
    ),
    (
        "which form asks for it may keep it from being filled in",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CONTROLS_RS,
        '"disabled" | "required" | "checked" | "form" => true,',
        '"disabled" | "required" | "checked" => true,',
    ),
    (
        "what turns fields off hides them",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "let hid = !plain && !only_disables(tag, attrs, own);",
        "let hid = !plain;",
    ),
    (
        "a hidden fieldset is only off",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "let hid = !plain && !only_disables(tag, attrs, own);",
        'let hid = !plain && tag != "fieldset";',
    ),
    (
        "what turns a view's fields off hides them",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CONTROLS_RS,
        "            if only_disables(tag, attrs, true))",
        "            if only_disables(tag, attrs, true) && false)",
    ),
    (
        "what hides one does not",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        CONTROLS_RS,
        "                        own.seen.insert(need());\n",
        "",
    ),
    (
        "what hides all in it hides itself",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        CONTROLS_RS,
        "                        inner.seen.insert(need());\n",
        "",
    ),
    (
        "one that is off may be used by its label",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                        own.on.insert(need());\n",
        "",
    ),
    (
        "a set that is off leaves its controls on",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                        inner.on.insert(need());\n",
        "",
    ),
    (
        "one that may do nothing is used",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "                        if !leaves {\n"
        "                            own.odd.insert(Need::Own(n));",
        "                        if !leaves {",
    ),
    (
        "what is not known leaves one as another",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "                if is.alone {\n",
        "                if false && is.alone {\n",
    ),
    (
        "what is known in what is not known is",
        "what_a_browser_raises_tells",
        CONTROLS_RS,
        "inner.alone |= !is_known(body, n);",
        "inner.alone = !is_known(body, n);",
    ),
    (
        "a radio button is of the form around it",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                    own.form = a.value.text().map(form_of);\n",
        "",
    ),
    (
        "a form is around none",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                    inner.form = Some(Of::Form(n));\n",
        "",
    ),
    (
        "the first of two forms of a name is the one",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "Some([form]) if !forms.contains_key(&None)",
        "Some([form, ..]) if !forms.contains_key(&None)",
    ),
    (
        "a form of any name is of none here",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "Some([form]) if !forms.contains_key(&None)",
        "Some([form])",
    ),
    (
        "a legend is off as the rest is",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        'if tag == "fieldset" && apart && inner.on != is.on {',
        'if false && tag == "fieldset" && apart && inner.on != is.on {',
    ),
    (
        "what is shut in a drawer is open",
        "what_is_beside_a_form_in_a_panel_is_shut_with_it",
        CONTROLS_RS,
        "                    if keeps {\n",
        "                    if false && keeps {\n",
    ),
    (
        "a summary is in its drawer",
        "what_a_key_leaves_is_what_is_always_there",
        CONTROLS_RS,
        "let at = if apart { i + 1 } else { 0 };",
        "let at = if apart && false { i + 1 } else { 0 };",
    ),
    (
        "a part of a stream is always there",
        "a_form_in_a_stream_is_as_one_in_a_block",
        CONTROLS_RS,
        "                    if is_a_part(tag) {\n",
        "                    if false && is_a_part(tag) {\n",
    ),
    (
        "a block asks nothing of a radio button",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "                    inner.there.insert(Need::In(n, branch));\n",
        "",
    ),
    (
        "what each says of itself is asked of it alone",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "AttrValue::Expr(e) => written(e).map(Need::Not),",
        "AttrValue::Expr(e) => written(e).map(|_| Need::Own(n)),",
    ),
    (
        "what an attribute says is no matter",
        "a_group_of_radio_buttons_is_of_one_form",
        CONTROLS_RS,
        "AttrValue::Expr(e) => written(e).map(Need::Not),",
        "AttrValue::Expr(e) => written(e).map(|_| Need::Not(String::new())),",
    ),
    (
        "every operator is one",
        "a_group_of_radio_buttons_is_of_one_form",
        LABELS,
        'Some(format!("{op:?}({lhs},{rhs})"))',
        '{ let _ = op; Some(format!("({lhs},{rhs})")) }',
    ),
    (
        "one of a name is another's",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        'Some(format!("{}@{bound:?}", crate::infer::path_of(body, e)))',
        "{ let _ = bound; Some(crate::infer::path_of(body, e)) }",
    ),
    (
        "a label uses what is off",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "let all = [Some(&self.there), Some(&self.on), odd];",
        "let all = [Some(&self.there), odd];",
    ),
    (
        "a label in a set that is off is off",
        "what_is_outside_a_shut_form_acts_on_it",
        CONTROLS_RS,
        "let all = [&self.there, &self.seen, &self.odd];",
        "let all = [&self.there, &self.on, &self.seen, &self.odd];",
    ),
    (
        "a label is pressed that nobody sees",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "let all = [&self.there, &self.seen, &self.odd];",
        "let all = [&self.there, &self.odd];",
    ),
    (
        "a label is pressed whatever is around it",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "let all = [&self.there, &self.seen, &self.odd];",
        "let all = [&self.there, &self.seen];",
    ),
    (
        "a label is pressed where it is not",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "let all = [&self.there, &self.seen, &self.odd];",
        "let all = [&self.seen, &self.odd];",
    ),
    (
        "what is not known may hide nothing",
        "what_is_beside_a_form_in_a_panel_is_shut_with_it",
        CONTROLS_RS,
        "self.seen.iter().chain(&self.odd).cloned().collect()",
        "self.seen.iter().cloned().collect()",
    ),
    (
        "a radio button of a form that is named is in none",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "            (None | Some(Of::Named(_)), _) | (_, None | Some(Of::Named(_))) => None,\n",
        "",
    ),
    (
        "one of another form may be of this",
        "a_group_asks_for_a_radio_button_though_that_is_off",
        CONTROLS_RS,
        "            _ => Some(false),\n",
        "            _ => None,\n",
    ),
    (
        "a hidden input is what a label is of",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        'is_a_control(tag) && type_of(attrs) != "hidden"',
        "is_a_control(tag)",
    ),
    (
        "a view before it is not what a label is of",
        "a_label_around_a_view_is_of_what_is_before_it",
        CONTROLS_RS,
        "                || is_a_view(tag)\n"
        "                || tag.contains('-')",
        "                || tag.contains('-')",
    ),
    (
        "an element of its own before it is not what a label is of",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "                || tag.contains('-')\n",
        "",
    ),
    (
        "a text before it is not what a label is of",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        '                || matches!(tag.as_str(), "meter" | "output" | "progress" | "slot")\n',
        "",
    ),
    (
        "a view in a group that may be off has all it offers",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "if held.views.iter().any(|v| v.around.shut) {",
        "if false && held.views.iter().any(|v| v.around.shut) {",
    ),
    (
        "one that may be there is chosen before it",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "before |= option.always;",
        "before = true;",
    ),
    (
        "one that is off is chosen first",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "|| !before && !off {",
        "|| !before {",
    ),
    (
        "one that may be off is chosen whatever is before it",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "|| !before && !off {",
        "|| !off {",
    ),
    (
        "one that is off says that it is chosen for nothing",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        'if says("selected").is_some() || !before',
        "if !before",
    ),
    (
        "a list of many rows shows one",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "size.is_some_and(|n| n.is_ok_and(|n| n < 2))",
        "size.is_none_or(|_| true)",
    ),
    (
        "a list whose rows are computed shows one",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "size.is_some_and(|n| n.is_ok_and(|n| n < 2))",
        "size.is_none_or(|n| n.is_ok_and(|n| n < 2))",
    ),
    (
        "a list of two rows shows one",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        "n.is_ok_and(|n| n < 2)",
        "n.is_ok_and(|n| n < 3)",
    ),
    (
        "a list that says no rows shows none",
        "a_choice_of_one_option_is_none",
        CONTROLS_RS,
        'attribute(attrs, "size") else {\n'
        "        return true;",
        'attribute(attrs, "size") else {\n'
        "        return false;",
    ),
    (
        "a list that names its form is in none",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CONTROLS_RS,
        'if tag == "form" || tag == "select" && attribute(attrs, "form").is_some())',
        'if tag == "form")',
    ),
    (
        "any list is in a form",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CONTROLS_RS,
        'tag == "select" && attribute(attrs, "form").is_some())',
        'tag == "select")',
    ),
    (
        "what a list suggests in a view is sent",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CHECK,
        "crate::controls::says_its_value(body, n) && !listed.contains(&n);",
        "crate::controls::says_its_value(body, n) && (true || !listed.contains(&n));",
    ),
    (
        "an option is sent whatever form it is in",
        "what_the_device_keeps_is_not_sent_by_way_of_another_view",
        CHECK,
        "|n| said(n) && sent.contains(&n)",
        "|n| said(n) && (true || sent.contains(&n))",
    ),
    (
        "no view has an option that is off",
        "a_choice_of_one_option_is_none",
        CHECK,
        "if crate::controls::may_stay(body, &held) {",
        "if false && crate::controls::may_stay(body, &held) {",
    ),
    (
        "every view has an option that is off",
        "a_choice_of_one_option_is_none",
        CHECK,
        "if crate::controls::may_stay(body, &held) {",
        "if true || crate::controls::may_stay(body, &held) {",
    ),
    (
        "a choice always changes",
        "a_choice_of_one_option_is_none",
        LABELS,
        "&& !self.always_changes(body, attrs, offers)",
        "&& false && !self.always_changes(body, attrs, offers)",
    ),
    (
        "a choice of one is of two",
        "a_choice_of_one_option_is_none",
        LABELS,
        "+ in_views.count() > 1",
        "+ in_views.count() > 0",
    ),
    (
        "a view that may be there offers one of two",
        "a_choice_of_one_option_is_none",
        LABELS,
        "            v.always && self.summaries.is_some_and(always)\n",
        "            self.summaries.is_some_and(always)\n",
    ),
    (
        "a list of many rows has one chosen",
        "a_choice_of_one_option_is_none",
        LABELS,
        "|| crate::controls::has_one_row(attrs)\n"
        "                && !crate",
        "|| !crate",
    ),
    (
        "an option that is off is no matter",
        "a_choice_of_one_option_is_none",
        LABELS,
        "                && !crate::controls::may_stay(body, offers)\n",
        "",
    ),
    (
        "another of its group that is always there tells",
        "a_form_in_a_stream_is_as_one_in_a_block",
        LABELS,
        "self.has_a_peer(body, n, group))",
        "false && self.has_a_peer(body, n, group))",
    ),
    (
        "a radio button that waits is a peer",
        "a_form_in_a_stream_is_as_one_in_a_block",
        LABELS,
        "others.iter().any(|o| o.is_subset(way))",
        "others.iter().any(|o| o.is_subset(way) || true)",
    ),
    (
        "a radio button is a peer of what waits as it does alone",
        "a_group_of_radio_buttons_is_of_one_form",
        LABELS,
        "others.iter().any(|o| o.is_subset(way))",
        "others.iter().any(|o| o == way)",
    ),
    (
        "one way to choose it is all",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "ways.iter().all(as_well)",
        "ways.iter().any(as_well)",
    ),
    (
        "a way that there may be is none",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "let ways = self.ways_to_use(body, n, false);",
        "let ways = self.ways_to_use(body, n, true);",
    ),
    (
        "any label is surely there",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "                if surely && !sure {\n",
        "                if false && surely && !sure {\n",
    ),
    (
        "a label that may be another's is surely of it",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "known && self.speaks(body, at)",
        "(known || true) && self.speaks(body, at)",
    ),
    (
        "a label with nothing in it is surely pressed",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "known && self.speaks(body, at)",
        "known && (true || self.speaks(body, at))",
    ),
    (
        "a label with something that may be there is pressed",
        "a_label_does_what_it_may",
        LABELS,
        "        seen.any(|c| c.always)\n"
        "    }",
        "        seen.any(|_| true)\n"
        "    }",
    ),
    (
        "a label elsewhere presses what is shut",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "needs.unwrap_or_else(|| is.labelled(surely))",
        "needs.unwrap_or_else(|| is.itself())",
    ),
    (
        "what a label needs is no matter",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "        needs.extend(label.pressed());\n",
        "        let _ = label;\n",
    ),
    (
        "a view's field in what is shut is filled in",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "            Kind::Limited | Kind::Filled if self.is_shown(|m| &m.hid) => Kind::Limited,\n",
        "",
    ),
    (
        "a view's field in a set that is off is asked for",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "if self.is_shown(|m| &m.hid) => Kind::Limited,",
        "if self.is_shown(|m| &m.shut) => Kind::Limited,",
    ),
    (
        "a choice of a form elsewhere has no answer",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "            Kind::Limited if recorded(Kind::Filled) => Kind::Filled,\n",
        "",
    ),
    (
        "a field of a form elsewhere can be reached",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "            Kind::Filled if recorded(Kind::Limited) => Kind::Limited,\n",
        "",
    ),
    (
        "what a field elsewhere is asked for is known before where it is",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "let kinds = kinds.into_iter().map(|k| match k {",
        "let kinds = kinds.into_iter().filter(|k| only.contains(k)).map(|k| match k {",
    ),
    (
        "a button beside it presses it while it is shut",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "used.iter().filter(|needs| apart(Some(needs))).count() > 0",
        "used.iter().filter(|needs| apart(Some(needs))).count() > 0 || true",
    ),
    (
        "one label that is always there says all",
        "a_label_presses_a_control_and_no_link",
        LABELS,
        "            if labels.iter().all(|label| !label.always) {\n"
        "                way.always",
        "            if true || labels.iter().all(|label| !label.always) {\n"
        "                way.always",
    ),
    (
        "a label that may be there says nothing",
        "a_label_changes_a_box_and_not_what_is_typed",
        LABELS,
        "            if labels.iter().all(|label| !label.always) {\n"
        "                way.always",
        "            if false && labels.iter().all(|label| !label.always) {\n"
        "                way.always",
    ),
    (
        "what a view holds has a label",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "called.filter(|way| way.called && apart(None))",
        "called.filter(|way| (way.called || true) && apart(None))",
    ),
    (
        "what a view holds has no label",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "called.filter(|way| way.called && apart(None))",
        "called.filter(|way| false && way.called && apart(None))",
    ),
    (
        "a label of what a view holds is always there",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "        ways.extend(called.map(|way| Way {\n"
        "            always: false,\n"
        "            ..way\n"
        "        }));",
        "        ways.extend(called);",
    ),
    (
        "a button in the form is never off",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "filter(|c| c.is == Kind::Submit && self.is_off(c.at))",
        "filter(|c| false && c.is == Kind::Submit && self.is_off(c.at))",
    ),
    (
        "a button in the form may always be off",
        "enter_in_a_colour_submits_nothing",
        LABELS,
        "filter(|c| c.is == Kind::Submit && self.is_off(c.at))",
        "filter(|c| c.is == Kind::Submit)",
    ),
    (
        "one outside that is always there tells",
        "a_label_presses_a_control_and_no_link",
        LABELS,
        "match always && (raised != Raised::BySubmitting || x.form) {",
        "match false && always && (raised != Raised::BySubmitting || x.form) {",
    ),
    (
        "which form is submitted is no matter from outside",
        "a_button_that_may_not_be_there_leaves_the_fields",
        LABELS,
        "match always && (raised != Raised::BySubmitting || x.form) {",
        "match always {",
    ),
    (
        "a label presses nothing that is shut",
        "a_label_presses_a_control_and_no_link",
        LABELS,
        "            Raised::ByPressing => &[Kind::Focus],\n"
        "            Raised::BySubmitting => &[Kind::Submit],\n"
        "            Raised::ByChanging",
        "            Raised::BySubmitting => &[Kind::Submit],\n"
        "            Raised::ByChanging",
    ),
    (
        "a label changes nothing that is shut",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "            Raised::ByChanging => &[Kind::Input, Kind::Choice],\n"
        "            // All",
        "            // All",
    ),
    (
        "a button outside submits every field as it can be",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen;",
        "let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen && false;",
    ),
    (
        "a button outside submits every field as it is",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen;",
        "let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen || true;",
    ),
    (
        "a form in what is not known has its fields",
        "what_a_browser_raises_tells",
        LABELS,
        "let as_it_is = x.odd || self.is_shown",
        "let as_it_is = self.is_shown",
    ),
    (
        "a view's form in what is not known has its fields",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen;",
        "let as_it_is = x.odd || unseen;",
    ),
    (
        "a field elsewhere is asked for as those here are",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "let mut others = outside(limits);",
        "let mut others = outside(&[Kind::Limited, Kind::Filled]);",
    ),
    (
        "what is in a view that is shut is open",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "if shown.is_empty() && !self.is_shown(|m| &m.shut) {",
        "if shown.is_empty() {",
    ),
    (
        "what is beside it in what is shut is outside",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "Some(needs) => shown.is_subset(needs),",
        "Some(_) => false,",
    ),
    (
        "what is outside sees all of it",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "Some(needs) => shown.is_subset(needs),",
        "Some(_) => true,",
    ),
    (
        "a view in what is hidden is seen from outside",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "None => shown.is_empty() && !self.is_shown(|m| &m.hid),",
        "None => shown.is_empty(),",
    ),
    (
        "what is hidden is seen from another body",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "None => shown.is_empty() && !self.is_shown(|m| &m.hid),",
        "None => !self.is_shown(|m| &m.hid),",
    ),
    (
        "a control that is always there is not looked for",
        "a_form_that_is_shown_by_a_signal_is_sent_as_it_is",
        LABELS,
        "let there = there && any && !apart && sure(kinds);",
        "let there = false && there && any && !apart && sure(kinds);",
    ),
    (
        "a form has no name of its own",
        "enter_presses_a_button_of_a_form_that_is_written_elsewhere",
        CONTROLS_RS,
        '        out.extend(attribute(attrs, "id").map(|a| Called::as_written(a, Name::Of)));\n',
        "",
    ),
    (
        "a button outside a form always tells",
        "a_button_beside_its_form_sends_that_wherever_it_is",
        LABELS,
        "if !there {\n"
        "                    let outside",
        "if true {\n"
        "                    let outside",
    ),
    (
        "a name that is computed is always this one's",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "                    a.is_some() && a == self.written(body, b)\n",
        "                    a.is_some() || b == b\n",
    ),
    (
        "a label of any may be of this one always",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "names.iter().any(|a| self.is_the_same(body, a, to))",
        "names.iter().any(|_| true)",
    ),
    (
        "a name that is computed tells nothing",
        "what_acts_on_a_control_tells_it",
        LABELS,
        "a.from.map(|e| (self.label(body, e), e, None));",
        "a.from.filter(|_| false).map(|e| (self.label(body, e), e, None));",
    ),
    (
        "a name that is computed tells nothing of another view",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        LABELS,
        "a.from.map(|e| (self.label(body, e), e, None)).into_iter();",
        "a.from.filter(|_| false).map(|e| (self.label(body, e), e, None)).into_iter();",
    ),
    (
        "a group of a name that is computed is one",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        "*at != n && self.is_the_same(body, to, group)",
        "*at != n && to.name == group.name",
    ),
    (
        "a radio button is one of a group in another form",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "if matches!(to.name, Name::Group(_)) && self.is_beside(n, *at) == Some(false) {",
        "if false && matches!(to.name, Name::Group(_)) && self.is_beside(n, *at) == Some(false) {",
    ),
    (
        "what is written the same is two names",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "                    a.is_some() && a == self.written(body, b)\n",
        "                    false && a == self.written(body, b)\n",
    ),
    (
        "what cannot be written is one name",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        "a.is_some() && a == self.written(body, b)",
        "a == self.written(body, b)",
    ),
    (
        "a name with a part that is computed is any",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        'Some(format!("{text:?}{parts:?}"))',
        "None",
    ),
    (
        "a name with a part that is computed is that part",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        'Some(format!("{text:?}{parts:?}"))',
        'Some(format!("{parts:?}"))',
    ),
    (
        "what is in what is shut is there without it",
        "what_is_shut_with_its_form_is_not_outside_it",
        CONTROLS_RS,
        "if own.odd.contains(&Need::Own(n)) {",
        "if false && own.odd.contains(&Need::Own(n)) {",
    ),
    (
        "a button that names its form may be off",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        CONTROLS_RS,
        '                                    || is_named(a, "form")\n',
        "",
    ),
    (
        "a label of a field changes it",
        "a_label_changes_a_box_and_not_what_is_typed",
        CONTROLS_RS,
        '"color" => Some(false),\n'
        "        _ => None,",
        '"color" => Some(false),\n'
        "        _ => Some(true),",
    ),
    (
        "a label of a colour changes nothing",
        "a_label_changes_a_box_and_not_what_is_typed",
        CONTROLS_RS,
        '"color" => Some(false),\n'
        "        _ => None,",
        "_ => None,",
    ),
    (
        "a label of a colour is sure to open it",
        "a_label_changes_a_box_and_not_what_is_typed",
        CONTROLS_RS,
        '"color" => Some(false),\n'
        "        _ => None,",
        '"color" => Some(true),\n'
        "        _ => None,",
    ),
    (
        "a label of a file changes nothing",
        "a_label_changes_a_box_and_not_what_is_typed",
        CONTROLS_RS,
        '"checkbox" | "radio" | "file" => Some(true),',
        '"checkbox" | "radio" => Some(true),',
    ),
    (
        "a label of a link presses it",
        "a_label_presses_a_control_and_no_link",
        CONTROLS_RS,
        'of if computed || !is_a_control(tag) || of == "hidden" => Some(false),',
        'of if computed || of == "hidden" => Some(false),',
    ),
    (
        "a label is sure to press what it may",
        "a_label_presses_a_control_and_no_link",
        LABELS,
        "way.always &= sure;",
        "way.always &= sure || true;",
    ),
    (
        "a label of what opens something is not asked of",
        "a_label_of_what_opens_something_opens_it",
        LABELS,
        "        let none = [\n",
        "        let none = [\n"
        "            Kind::Names,\n",
    ),
    (
        "Enter in a colour submits",
        "enter_in_a_colour_submits_nothing",
        CONTROLS_RS,
        'if type_of(attrs) != "color")',
        'if type_of(attrs) != "colour")',
    ),
    (
        "a form asks for what can only be read",
        "a_form_asks_nothing_of_what_can_only_be_read",
        CONTROLS_RS,
        '            && !(is_typed(tag, attrs) && has("readonly") && !computed("readonly"));\n',
        '            && !(false && is_typed(tag, attrs) && has("readonly") && !computed("readonly"));\n',
    ),
    (
        "a form asks for what may be read only",
        "a_form_asks_nothing_of_what_can_only_be_read",
        CONTROLS_RS,
        '"readonly" => is_typed(tag, attrs),',
        '"readonly" => false,',
    ),
    (
        "a box can only be read",
        "a_form_asks_nothing_of_what_can_only_be_read",
        CONTROLS_RS,
        'let picked = ["checkbox", "radio", "file", "color", "range"];',
        'let picked = ["radio", "file", "color", "range"];',
    ),
    (
        "what is checked is not told of what may be a box",
        "a_form_asks_nothing_of_what_can_only_be_read",
        CONTROLS_RS,
        "let radio = Kind::of(tag, attrs).contains(&Kind::Radio);\n",
        'let radio = type_of(attrs) == "radio";\n',
    ),
    (
        "a button outside stands for nothing",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "let named = named.filter(|(_, known)| *known).map(|(at, _)| at);",
        "let named = named.filter(|(_, known)| false && *known).map(|(at, _)| at);",
    ),
    (
        "a view is told of by who may label it",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "let views = |v: &&Here<DefId>| beyond(v.at) || called(v.is);",
        "let views = |v: &&Here<DefId>| beyond(v.at);",
    ),
    (
        "a view may be a legend",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "let heads = |def: &DefId| self.summaries.is_none_or(|s| s.markup.heads.contains(def));",
        "let heads = |def: &DefId| true || self.summaries.is_none_or(|s| s.markup.heads.contains(def));",
    ),
    (
        "a view is no legend",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "shown.len() == 0 || shown.any(heads)",
        "shown.len() == 0 || false && shown.any(heads)",
    ),
    (
        "a view of a view is no legend",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CHECK,
        "left.extend(by.filter(|def| out.heads.insert(**def)));",
        "left.extend(by.filter(|def| false && out.heads.insert(**def)));",
    ),
    (
        "Enter in a field outside presses nothing that is shut",
        "enter_in_a_colour_submits_nothing",
        LABELS,
        "Raised::BySubmitting => outside(&[Kind::Input]),\n"
        "            _ => Vec::new(),\n"
        "        };\n"
        "        entered",
        "Raised::BySubmitting => Vec::<Way>::new(),\n"
        "            _ => Vec::new(),\n"
        "        };\n"
        "        entered",
    ),
    (
        "the first legend may be off",
        "a_group_that_is_off_together_is_asked_for_nothing",
        CONTROLS_RS,
        "                        if !is_first {\n"
        "                            inner.odd",
        "                        if true || !is_first {\n"
        "                            inner.odd",
    ),
    (
        "a set that is off is off for every legend",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "                        inner.on = is.on.clone();\n"
        "                        if !is_first",
        "                        if !is_first",
    ),
    (
        "a label of what may be a box changes nothing",
        "a_label_changes_a_box_and_not_what_is_typed",
        CONTROLS_RS,
        'of if computed || !is_a_control(tag) || of == "hidden" => Some(false),',
        'of if !is_a_control(tag) || of == "hidden" => Some(false),',
    ),
    (
        "a control is always there whatever it says of itself",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "                            && uses(k)\n",
        "                            && (true || uses(k))\n",
    ),
    (
        "that a field is required of some is no matter",
        "what_a_form_asks_of_a_field_nobody_can_fill_in_tells",
        CONTROLS_RS,
        '"required" | "pattern" | "minlength" => &[Kind::Limited, Kind::Filled],',
        '"required" | "pattern" | "minlength" => &[Kind::Limited],',
    ),
    (
        "that some can only read a field is no matter to its form",
        "what_a_form_asks_of_a_field_nobody_can_fill_in_tells",
        CONTROLS_RS,
        '"readonly" | "multiple" => &[Kind::Input, Kind::Choice, Kind::Limited, Kind::Filled],',
        '"readonly" | "multiple" => &[Kind::Input, Kind::Choice, Kind::Limited],',
    ),
    (
        "a view whose change is stopped stands for another",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "                    Shown::View(is) => out.views.push(Here {\n"
        "                        at,\n"
        "                        is,\n"
        "                        always,\n"
        "                        able: !around.stops,",
        "                    Shown::View(is) => out.views.push(Here {\n"
        "                        at,\n"
        "                        is,\n"
        "                        always,\n"
        "                        able: true,",
    ),
    (
        "a page whose change is stopped stands for another",
        "a_layout_is_told_what_its_pages_show_in_it",
        CONTROLS_RS,
        "                    Shown::Page(is) => out.pages.push(Here {\n"
        "                        at,\n"
        "                        is,\n"
        "                        always,\n"
        "                        able: !around.stops,",
        "                    Shown::Page(is) => out.pages.push(Here {\n"
        "                        at,\n"
        "                        is,\n"
        "                        always,\n"
        "                        able: true,",
    ),
    (
        "what hears a change stops it",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "stops: around.stops || !own && attrs.iter().any(stops_a_change),",
        "stops: around.stops || attrs.iter().any(stops_a_change),",
    ),
    (
        "only what is right in it is stopped",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "stops: around.stops || !own && attrs.iter().any(stops_a_change),",
        "stops: !own && attrs.iter().any(stops_a_change),",
    ),
    (
        "what stops a key stops a change",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'matches!(event, "change" | "input") && modifiers.contains(&"stop")',
        'modifiers.contains(&"stop")',
    ),
    (
        "what handles a change on its way stops it",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'matches!(event, "change" | "input") && modifiers.contains(&"stop")',
        'matches!(event, "change" | "input")',
    ),
    (
        "one that waits itself stands for nothing",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'let said = ["hidden", "inert", "disabled", "checked"];',
        'let said = ["hidden", "inert", "checked"];',
    ),
    (
        "one that is hidden itself stands for nothing",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'let said = ["hidden", "inert", "disabled", "checked"];',
        'let said = ["inert", "disabled", "checked"];',
    ),
    (
        "one that is inert itself stands for nothing",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'let said = ["hidden", "inert", "disabled", "checked"];',
        'let said = ["hidden", "disabled", "checked"];',
    ),
    (
        "a radio button that is chosen for some stands for nothing",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        'let said = ["hidden", "inert", "disabled", "checked"];',
        'let said = ["hidden", "inert", "disabled"];',
    ),
    (
        "what may be another stands for one",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CONTROLS_RS,
        "    Kind::of(tag, attrs).contains(&k)\n"
        "        && k.sure(tag, attrs)\n"
        "        && (attrs.iter()).all(|a| {\n"
        "            said",
        "    Kind::of(tag, attrs).contains(&k)\n"
        "        && (attrs.iter()).all(|a| {\n"
        "            said",
    ),
    (
        "a block may be a legend",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CONTROLS_RS,
        "            let mut children = children.iter();\n"
        "            children.any(|c| may_be_first(body, *c, first, heads))",
        "            let _ = children;\n"
        "            true",
    ),
    (
        "a block is no legend",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "            let mut children = children.iter();\n"
        "            children.any(|c| may_be_first(body, *c, first, heads))",
        "            let _ = children;\n"
        "            false",
    ),
    (
        "a second legend is a first",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CONTROLS_RS,
        "let apart = !headed && may_be_first(body, c, first, heads);",
        "let apart = may_be_first(body, c, first, heads);",
    ),
    (
        "each legend is the first",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CONTROLS_RS,
        "let is_first = headed && !before;",
        "let is_first = headed;",
    ),
    (
        "the first of a set is its legend",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "let is_first = headed && !before;",
        "let is_first = !before;",
    ),
    (
        "a summary heads a set",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        '                        true => "legend",\n'
        '                        false => "summary",',
        '                        true if is_a(body, c, "legend") => "legend",\n'
        '                        _ => "summary",',
    ),
    (
        "a view of a summary heads nothing",
        "what_acts_on_a_control_tells_it",
        CONTROLS_RS,
        'let first = ["legend", "summary"].into_iter();',
        'let first = ["legend"].into_iter();',
    ),
    (
        "a view of a legend heads nothing",
        "what_can_be_used_whenever_another_can_tells_nothing",
        CONTROLS_RS,
        'let first = ["legend", "summary"].into_iter();',
        'let first = ["summary"].into_iter();',
    ),
    (
        "no view holds what is left on",
        "what_is_not_used_alike_stands_for_nothing",
        CHECK,
        "            if all.iter().any(|n| crate::controls::is_loose(body, *n)) {\n",
        "            if false && all.iter().any(|n| crate::controls::is_loose(body, *n)) {\n",
    ),
    (
        "a radio button may be of the group of another form",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        ".filter(move |at| self.is_beside(n, *at) == Some(true))",
        ".filter(move |at| self.is_beside(n, *at) != Some(false))",
    ),
    (
        "a radio button is of each group",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        "of.filter(move |(at, to)| *at != n && self.is_the_same(body, to, group));",
        "of.filter(move |(at, to)| *at != n && matches!(to.name, Name::Group(_)) | self.is_the_same(body, to, group));",
    ),
    (
        "a radio button is another of its group",
        "a_form_in_a_stream_is_as_one_in_a_block",
        LABELS,
        "of.filter(move |(at, to)| *at != n && self.is_the_same(body, to, group));",
        "of.filter(move |(_, to)| self.is_the_same(body, to, group));",
    ),
    (
        "a way that there may be is one that there is",
        "a_radio_button_is_chosen_by_its_label",
        LABELS,
        "covers(&ways, &self.ways_to_use(body, at, true))",
        "covers(&ways, &self.ways_to_use(body, at, false))",
    ),
    (
        "a handler is not told what decided its event",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "out.extend(of(kinds, &beyond).into_iter().flat_map(|w| w.decided));",
        "let _ = of(kinds, &beyond);",
    ),
    (
        "a box is asked for while it is off",
        "a_group_is_asked_for_one_only_of_a_radio_button_that_is_off",
        LABELS,
        "Node::Element { attrs, .. } if crate::controls::is_a_radio(body, n) => {",
        "Node::Element { attrs, .. } => {",
    ),
    (
        "nothing stands for another",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "if compared && sure(kinds) {",
        "if false && compared && sure(kinds) {",
    ),
    (
        "what may raise it stands for another",
        "what_a_browser_raises_tells",
        LABELS,
        "if compared && sure(kinds) {",
        "if compared {",
    ),
    (
        "what may stand for nothing stands for another",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "here.filter(|c| c.able && kinds.contains(&c.is) && has_a_peer(c.at));",
        "here.filter(|c| kinds.contains(&c.is) && has_a_peer(c.at));",
    ),
    (
        "a radio button that is alone stands for another",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        LABELS,
        "here.filter(|c| c.able && kinds.contains(&c.is) && has_a_peer(c.at));",
        "here.filter(|c| c.able && kinds.contains(&c.is) && (true || has_a_peer(c.at)));",
    ),
    (
        "no radio button stands for another",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "            !crate::controls::is_a_radio(body, n)\n"
        "                || group.is_some_and(|group| self.has_a_peer(body, n, &group))",
        "            group.is_none() && !crate::controls::is_a_radio(body, n)",
    ),
    (
        "a view that is stopped stands for another",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "views.filter(|v| v.able && holds(v.is)).map(|v| v.at);",
        "views.filter(|v| holds(v.is)).map(|v| v.at);",
    ),
    (
        "a view stands for nothing",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "views.filter(|v| v.able && holds(v.is)).map(|v| v.at);",
        "views.filter(|v| false && v.able && holds(v.is)).map(|v| v.at);",
    ),
    (
        "a view that may hold one stands for another",
        "what_a_browser_raises_tells",
        LABELS,
        "views.filter(|v| v.able && holds(v.is)).map(|v| v.at);",
        "views.filter(|v| v.able && (true || holds(v.is))).map(|v| v.at);",
    ),
    (
        "one outside that may be of another form stands for one",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "named.filter(|(_, known)| *known).map(|(at, _)| at);",
        "named.map(|(at, _)| at);",
    ),
    (
        "a text that can be edited waits as a control does",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "if !surely && crate::controls::is_loose(body, n) {",
        "if false && !surely && crate::controls::is_loose(body, n) {",
    ),
    (
        "a set that waits around a view is no matter to a text",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "return match self.is_shown(|m| &m.apart) {\n"
        "                true => Rc::default(),",
        "return match self.is_shown(|m| &m.apart) {\n"
        "                true => Rc::new(vec![is.pressed()]),",
    ),
    (
        "a text that can be edited is never stood for",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "false => Rc::new(vec![is.pressed()]),",
        "false => Rc::default(),",
    ),
    (
        "a label of what it does not change stands for another",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "let label = crate::controls::by_a_label(body, n, changes);\n"
        "        match",
        "let label = crate::controls::by_a_label(body, n, false && changes);\n"
        "        match",
    ),
    (
        "a label changes no box",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "match label.filter(|_| shown.is_empty()) {",
        "match label.filter(|_| false && shown.is_empty()) {",
    ),
    (
        "a label that may change it stands for another",
        "a_label_does_what_it_may",
        LABELS,
        "Some(sure) if sure || !surely => self.ways_to_use(body, n, surely),",
        "Some(_) => self.ways_to_use(body, n, surely),",
    ),
    (
        "what a label may change is used in no other way",
        "a_label_does_what_it_may",
        LABELS,
        "Some(sure) if sure || !surely => self.ways_to_use(body, n, surely),",
        "Some(true) => self.ways_to_use(body, n, surely),",
    ),
    (
        "what is before a control in a label is no matter",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "if around {\n",
        "if false && around {\n",
    ),
    (
        "a view of a text is before a control in a label",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "its_own.filter(move |_| is).chain(used)",
        "its_own.filter(move |_| is || true).chain(used)",
    ),
    (
        "what a view has before a control in a label is no matter",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "its_own.filter(move |_| is).chain(used)",
        "{ let _ = used; its_own.filter(move |_| is) }",
    ),
    (
        "where a control in a label is, is no matter to one after it",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "its_own.filter(move |_| is).chain(used)",
        "{ let _ = (its_own, is); used }",
    ),
    (
        "a button that is first tells nothing where it cannot be used",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "let beyond = |n: NodeId| entered || left(n);",
        "let beyond = |n: NodeId| left(n);",
    ),
    (
        "a button stands for Enter in any field outside",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "|| named(&[Kind::Input]).iter().any(|w| is_left(w, &left)));",
        "|| false && named(&[Kind::Input]).iter().any(|w| is_left(w, &left)));",
    ),
    (
        "one outside tells though another stands for it",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "let outside = outside.into_iter().filter(|w| is_left(w, &beyond));",
        "let outside = outside.into_iter().filter(|w| true || is_left(w, &beyond));",
    ),
    (
        "a label uses only what nothing may keep from it",
        "what_is_outside_a_shut_form_acts_on_it",
        CONTROLS_RS,
        "let odd = surely.then_some(&self.odd);",
        "let odd = Some(&self.odd);",
    ),
    (
        "a label uses whatever may keep it from use",
        "a_radio_button_is_chosen_by_its_label",
        CONTROLS_RS,
        "let odd = surely.then_some(&self.odd);",
        "let odd = Some(&self.odd).filter(|_| false && surely);",
    ),
    (
        "a field that must be filled in may not be changed",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        '"required" | "pattern" | "minlength" => &[Kind::Limited, Kind::Filled],',
        '"required" | "pattern" | "minlength" => &[Kind::Input, Kind::Limited, Kind::Filled],',
    ),
    (
        "the label of one tells what another is called",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        ".filter(|a| crate::controls::meets(&a.name, &to.name));",
        ".filter(|_| true);",
    ),
    (
        "what is in no element is as any other",
        "what_a_browser_raises_tells",
        LABELS,
        "!ways.is_empty() && ways.iter().all(one)",
        "ways.iter().all(one)",
    ),
    (
        "what is used in one way is used in each",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "!ways.is_empty() && ways.iter().all(one)",
        "!ways.is_empty() && ways.iter().any(one)",
    ),
    (
        "what needs nothing stands for nothing",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "self.always || firm.any(|firm| firm.is_subset(way))",
        "firm.any(|firm| firm.is_subset(way))",
    ),
    (
        "what needs one thing of another stands for it",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "self.always || firm.any(|firm| firm.is_subset(way))",
        "self.always || firm.next().is_some()",
    ),
    (
        "each that raises it tells, whichever stands for it",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "if !firm.covers(&self.raises(body, raised, n, false)) {",
        "if true {",
    ),
    (
        "what needs more is asked of first",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "ways.iter().map(BTreeSet::len).min()",
        "std::cmp::Reverse(ways.iter().map(BTreeSet::len).min())",
    ),
    (
        "none is told that stands for itself",
        "a_form_asks_nothing_of_a_field_that_is_disabled",
        LABELS,
        "firm.at.contains(&n) || !firm.covers(",
        "!firm.covers(",
    ),
    (
        "a form around a view has no fields for it",
        "what_acts_on_a_control_tells_it",
        LABELS,
        "                Name::Form(_) => views()\n"
        "                    .map(|(_, def)| (Name::Form(def), Vec::new()))\n"
        "                    .collect(),\n",
        "                Name::Form(_) => Vec::new(),\n",
    ),
    (
        "how many a select shows decides nothing",
        "a_list_of_two_that_anyone_has_changes",
        CONTROLS_RS,
        '"size" => &[Kind::Choice, Kind::Limited, Kind::Filled],',
        '"size" => &[],',
    ),
    (
        "how many a select shows is no matter to its form",
        "a_list_of_two_that_anyone_has_changes",
        CONTROLS_RS,
        '"size" => &[Kind::Choice, Kind::Limited, Kind::Filled],',
        '"size" => &[Kind::Choice],',
    ),
    (
        "a choice of two changes only from another",
        "a_choice_of_one_option_is_none",
        LABELS,
        "        self.offers_two(offers)\n"
        "            || crate",
        "        crate",
    ),
    (
        "one that a view offers is none",
        "a_choice_of_one_option_is_none",
        LABELS,
        "options.count() + in_views.count() > 1",
        "options.count() + in_views.count() * 0 > 1",
    ),
    (
        "one that may be there is one of two",
        "a_choice_of_one_option_is_none",
        LABELS,
        "options.filter(|c| c.is == Kind::Option && c.always);",
        "options.filter(|c| c.is == Kind::Option);",
    ),
    (
        "a label beside what it is of presses it while it is shut",
        "a_name_that_is_computed_is_what_it_is_written_as",
        LABELS,
        "                let is = apart(self.labelled(c.at, &label, false).as_ref());\n"
        "                by_key(label, is)\n",
        "                let is = apart(self.labelled(c.at, &label, false).as_ref());\n"
        "                by_key(label, is || true)\n",
    ),
    (
        "a key of a label uses nothing that is shut",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "                by_key(label, is)\n",
        "                is.then_some(label)\n",
    ),
    (
        "a key of a button beside a form uses nothing that is shut",
        "a_key_in_a_button_presses_it",
        LABELS,
        "                    by_key(way, is)\n",
        "                    is.then_some(way)\n",
    ),
    (
        "what a key sends is sent as it is seen",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "            unseen.set(unseen.get() || is && (!shown.is_empty() || self.is_shown(|m| &m.hid)));\n",
        "",
    ),
    (
        "what is seen and has a key is sent as it is",
        "a_key_in_a_view_works_where_that_is_hidden",
        LABELS,
        "unseen.get() || is && (!shown.is_empty() || self.is_shown(|m| &m.hid))",
        "unseen.get() || is",
    ),
    (
        "a group asks for one though another can be chosen",
        "a_group_asks_for_a_radio_button_though_that_is_off",
        LABELS,
        "if others.is_empty() || others.iter().filter_map(known).any(|(at, _)| chosen(at)) {",
        "if others.is_empty() {",
    ),
    (
        "another that may be shut can be chosen",
        "a_group_asks_for_a_radio_button_though_that_is_off",
        LABELS,
        "here.is_some_and(|here| ways.iter().any(|way| way.is_subset(here)))",
        "here.is_some_and(|_| !ways.is_empty())",
    ),
    (
        "another that may be another group's can be chosen",
        "what_may_be_chosen_is_of_its_group",
        LABELS,
        "let known = |way: &Way| way.at.filter(|(_, known)| *known);",
        "let known = |way: &Way| way.at;",
    ),
    (
        "what may be off alone is off with another",
        "what_may_be_chosen_is_of_its_group",
        CONTROLS_RS,
        "other.on.is_subset(&self.on)",
        "!other.on.is_disjoint(&self.on)",
    ),
    (
        "what is pressed is stood for",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "matches!(raised, Raised::ByChanging | Raised::BySubmitting)",
        "true",
    ),
    (
        "what a control in a label says is no matter to one after it",
        "a_label_does_what_it_may",
        LABELS,
        "let its_own = its_own.chain(uses.into_iter().flatten());",
        "let its_own = its_own.chain(uses.into_iter().flatten().take(0));",
    ),
    (
        "what a view in a label is given is what it says of itself",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "let uses = is_written.then(||",
        "let uses = (is_written || true).then(||",
    ),
    (
        "a view tells nobody of the key it uses",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "out.called |= has_a_key || labels.iter()",
        "out.called |= labels.iter()",
    ),
    (
        "a key uses nothing that is shut",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "            if is_keyed(c.at) {\n",
        "            if false && is_keyed(c.at) {\n",
    ),
    (
        "an option with a key is as any other",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "        out.called |= has_a_key && control.is == Kind::Option;\n",
        "        let _ = has_a_key && control.is == Kind::Option;\n",
    ),
    (
        "the key of an option is not its select's",
        "a_key_works_on_what_is_hidden",
        LABELS,
        '            out.called |= tag == "select" && options.iter().any(|option| option.called);\n',
        "",
    ),
    (
        "what may be off alone in what may be a legend is off with another",
        "a_group_that_is_off_together_is_asked_for_nothing",
        CONTROLS_RS,
        "other.on.is_subset(&self.on) && other.odd.is_subset(&self.odd)",
        "other.on.is_subset(&self.on)",
    ),
    (
        "Enter is always pressed in a field",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "(!of(&[Kind::Input], &left).is_empty()\n",
        "(true || !of(&[Kind::Input], &left).is_empty()\n",
    ),
    (
        "what is in another body sees none of it",
        "what_another_view_does_to_one_that_is_shut",
        LABELS,
        "None => shown.is_empty() && !self.is_shown(|m| &m.hid),",
        "None => false,",
    ),
    (
        "what is in another body sees all of it",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "None => shown.is_empty() && !self.is_shown(|m| &m.hid),",
        "None => true,",
    ),
    (
        "a button stands for Enter in any field",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        LABELS,
        "(!of(&[Kind::Input], &left).is_empty()\n",
        "(false && !of(&[Kind::Input], &left).is_empty()\n",
    ),
    (
        "what else some may choose is told of two that anyone can",
        "a_list_of_two_that_anyone_has_changes",
        LABELS,
        "                !out.called && self.offered.get(&n).is_some_and(|all| self.offers_two(all));",
        "                false && !out.called && self.offered.get(&n).is_some_and(|all| self.offers_two(all));",
    ),
    (
        "what a key chooses in what waits is no matter",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "                !out.called && self.offered.get(&n).is_some_and(|all| self.offers_two(all));",
        "                self.offered.get(&n).is_some_and(|all| self.offers_two(all));",
    ),
    (
        "a button outside the form is never off",
        "enter_in_a_field_outside_a_form_that_nobody_sees",
        LABELS,
        "off.extend(outside(submits).into_iter().filter(|way| !way.always));",
        "off.extend(outside(submits).into_iter().filter(|way| false && !way.always));",
    ),
    (
        "one whose change is stopped stands for another",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "let able = may && !around.stops && is_able(tag, attrs, k);",
        "let able = may && is_able(tag, attrs, k);",
    ),
    (
        "one that is always there is all that stands for another",
        "a_button_that_can_be_pressed_whenever_a_field_can_be_used",
        CONTROLS_RS,
        "let able = may && !around.stops && is_able(tag, attrs, k);",
        "let able = always && !around.stops;",
    ),
    (
        "a menu of one stands for another",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "let able = may && !around.stops && is_able(tag, attrs, k);",
        "let able = !around.stops && is_able(tag, attrs, k);",
    ),
    (
        "a button of another form stands for this one's",
        "a_handler_is_told_what_decided_that_its_event_could_be_raised",
        CONTROLS_RS,
        "said.iter().any(|name| is_named(a, name)) || leaves_on(tag, attrs, k, a, false)",
        'said.iter().any(|name| is_named(a, name)) || leaves_on(tag, attrs, k, a, false) || is_named(a, "form")',
    ),
    (
        "a group that is off together is asked for one",
        "a_group_that_is_off_together_is_asked_for_nothing",
        LABELS,
        "others.retain(|way| way.at.is_none_or(|(at, _)| !off(at)));",
        "let _ = &off;",
    ),
    (
        "a text that can be edited waits with a control beside it",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "    Kind::of(tag, attrs).contains(&Kind::Choice) && !is_a_control(tag)\n",
        "    Kind::of(tag, attrs).contains(&Kind::Choice) && !is_a_control(tag) && tag.is_empty()\n",
    ),
    (
        "each control is left on in a set that waits",
        "what_is_not_used_alike_stands_for_nothing",
        CONTROLS_RS,
        "    Kind::of(tag, attrs).contains(&Kind::Choice) && !is_a_control(tag)\n",
        "    Kind::of(tag, attrs).contains(&Kind::Choice)\n",
    ),
    (
        "in what is not known, one stands for another",
        "what_can_be_used_whenever_another_can_tells_nothing",
        LABELS,
        "            && !self.is_shown(|m| &m.odd);\n",
        "            && { true };\n",
    ),
    (
        "a view's field nobody can reach is filled in",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "if *kind == Kind::Limited && shown.around.hid {",
        "if false && *kind == Kind::Limited && shown.around.hid {",
    ),
    (
        "a view's field is filled in by nobody",
        "a_field_that_nobody_can_reach_tells_what_it_holds",
        LABELS,
        "if *kind == Kind::Limited && shown.around.hid {",
        "if *kind == Kind::Limited {",
    ),
    (
        "what a view has filled in is asked for nothing where that is hidden",
        "what_a_view_hides_in_another_is_asked_for",
        LABELS,
        "for limit in [Kind::Limited, Kind::Filled] {\n"
        "                        let handed",
        "for limit in [Kind::Limited] {\n"
        "                        let handed",
    ),
    (
        "what a view has that cannot be filled in is asked for nothing where that is hidden",
        "what_a_view_hides_in_another_is_asked_for",
        LABELS,
        "for limit in [Kind::Limited, Kind::Filled] {\n"
        "                        let handed",
        "for limit in [Kind::Filled] {\n"
        "                        let handed",
    ),
    (
        "who is shown a view whose field is hidden is not told",
        "what_a_view_hides_in_another_is_asked_for",
        LABELS,
        "decided: here.chain([told]).collect(),",
        "decided: here.take(0).chain([told]).collect(),",
    ),
    (
        "Enter outside presses a button that is off",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "always |= there && off.is_empty() && entered",
        "always |= there && entered",
    ),
    (
        "Enter outside presses a button that may be there",
        "enter_in_a_field_outside_a_form_that_nobody_sees",
        LABELS,
        "always |= there && off.is_empty() && entered",
        "always |= off.is_empty() && entered",
    ),
    (
        "what turns a button off that Enter presses is not told",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "            buttons.extend(off);\n",
        "            let _ = off;\n",
    ),
    (
        "a view's button in the form is never off",
        "enter_in_a_field_outside_a_form_that_nobody_sees",
        LABELS,
        "views: views.filter(|v| off(v.is)).copied().collect(),",
        "views: views.filter(|v| false && off(v.is)).copied().collect(),",
    ),
    (
        "a view's button in the form may always be off",
        "enter_presses_a_button_that_a_view_has",
        LABELS,
        "views: views.filter(|v| off(v.is)).copied().collect(),",
        "views: views.filter(|v| true || off(v.is)).copied().collect(),",
    ),
    (
        "a view with a button that is off has none that is",
        "enter_presses_a_button_that_a_view_has",
        CHECK,
        "                out.off.insert(def);\n",
        "                let _ = def;\n",
    ),
    (
        "no view shows one that holds what is left on",
        "what_is_not_used_alike_stands_for_nothing",
        CHECK,
        "for held in [&mut out.loose, &mut out.off] {",
        "for held in [&mut out.off] {",
    ),
    (
        "no view shows one with a button that is off",
        "enter_presses_a_button_that_a_view_has",
        CHECK,
        "for held in [&mut out.loose, &mut out.off] {",
        "for held in [&mut out.loose] {",
    ),
    (
        "a group asks for one that is on as for one that is off",
        "a_group_is_asked_for_one_only_of_a_radio_button_that_is_off",
        LABELS,
        "group_at(body, c.at).filter(|_| may_be)",
        "group_at(body, c.at).filter(|_| may_be || true)",
    ),
    (
        "a view hands on nothing of a radio button that is off",
        "a_radio_button_that_is_off_is_asked_of_wherever_its_group_is",
        LABELS,
        "ways.extend(self.asked_while_off(body, &self.all, here, body.root));",
        "let _: Option<&BTreeSet<Need>> = here;",
    ),
    (
        "a radio button of a view can never be chosen",
        "a_radio_button_that_is_off_is_asked_of_wherever_its_group_is",
        LABELS,
        "let here = Some(&BTreeSet::new());",
        "let here = None;",
    ),
    (
        "a view with a text that can be edited waits with a control",
        "what_is_not_used_alike_stands_for_nothing",
        LABELS,
        "if !surely && views.any(loose) {",
        "if false && !surely && views.any(loose) {",
    ),
    (
        "a group asks nothing of a radio button that is off",
        "a_group_asks_for_a_radio_button_though_that_is_off",
        LABELS,
        "fields.extend(self.asked_while_off(body, &x.held, here.as_ref(), handler));",
        "let _ = &here;",
    ),
    (
        "one of a group in what is not known has the others",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "        if self.is_shown(|m| &m.odd) || hid && labels().iter().any(|way| way.at.is_none()) {",
        "        if hid && labels().iter().any(|way| way.at.is_none()) {",
    ),
    (
        "one of a group that a label elsewhere is of has the others",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "        if self.is_shown(|m| &m.odd) || hid && labels().iter().any(|way| way.at.is_none()) {",
        "        if self.is_shown(|m| &m.odd) {",
    ),
    (
        "a label elsewhere leaves one of a group alone where all are seen",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "        if self.is_shown(|m| &m.odd) || hid && labels().iter().any(|way| way.at.is_none()) {",
        "        if self.is_shown(|m| &m.odd) || labels().iter().any(|way| way.at.is_none()) {",
    ),
    (
        "any group in a view that is hidden is of one",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "labels().iter().any(|way| way.at.is_none())",
        "(true || labels().iter().any(|way| way.at.is_none()))",
    ),
    (
        "one of a group in a legend has the others",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "self.is_shown(|m| &m.shut) && heads(at) != heads(n)",
        "false && heads(at) != heads(n)",
    ),
    (
        "one of a group in a legend is alone where nothing is off",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        LABELS,
        "self.is_shown(|m| &m.shut) && heads(at) != heads(n)",
        "heads(at) != heads(n)",
    ),
    (
        "a label around a view is of nothing in it",
        "what_acts_on_a_control_tells_it",
        LABELS,
        "Name::Label(None) => vec![Name::Label(Some(own))],",
        "Name::Label(None) => Vec::new(),",
    ),
    (
        "a label around a view is of that, whatever is before it",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "                        (Name::Label(def), before)\n",
        "                        (Name::Label(def), before.into_iter().take(0).collect())\n",
    ),
    (
        "a view that is off with its radio button is on",
        "a_radio_button_that_is_off_is_asked_of_wherever_its_group_is",
        LABELS,
        "let may_be = self.is_off(c.at) || self.is_shown(|m| &m.shut);",
        "let may_be = self.is_off(c.at);",
    ),
    (
        "another of a group that waits in the same set is on",
        "a_radio_button_that_is_off_is_asked_of_wherever_its_group_is",
        LABELS,
        "            others.retain(|way| !way.by.is_some_and(waits));\n",
        "            let _ = (waits, |way: &Way| way.by);\n",
    ),
    (
        "no other of a group is on while a view waits",
        "a_radio_button_that_is_off_is_asked_of_wherever_its_group_is",
        LABELS,
        "            others.retain(|way| !way.by.is_some_and(waits));\n",
        "            let _ = waits;\n"
        "            others.retain(|way| !way.by.is_some());\n",
    ),
    (
        "a label is of what the view shows alone",
        "a_label_does_what_it_may",
        LABELS,
        "let around = called(&summaries.named, &Name::Label(Some(own)));",
        "let around = called(&summaries.named, &Name::Label(None));",
    ),
    (
        "a label around a view is of what one there shows, whatever is before that",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "for told in before.iter().map(|part| self.part(body, name, part)) {\n"
        "                            handed.decided",
        "for told in before.iter().take(0).map(|part| self.part(body, name, part)) {\n"
        "                            handed.decided",
    ),
    (
        "a label around a view is of what it holds, whatever is before that",
        "a_label_around_a_view_is_of_what_is_before_it",
        LABELS,
        "Name::Label(None) => self.before(body, None, n, by),",
        "Name::Label(None) => self.before(body, None, n, by).into_iter().take(0).collect(),",
    ),
    (
        "a legend of a set of its own is of the one around it",
        "one_of_a_group_that_a_view_leaves_alone_on_is_alone",
        CONTROLS_RS,
        "let mut all = all.filter(|at| !own.contains(at));",
        "let mut all = all.filter(|at| true || !own.contains(at));",
    ),
    (
        "a form around a view is around what is one view deep",
        "enter_presses_a_button_that_a_view_has",
        LABELS,
        "let inside = markup.inside.get(&own)",
        "let inside = markup.shown_in.get(&own)",
    ),
    (
        "what a select offers is pressed too",
        "what_a_reader_may_be_given_to_use_is_read_as_it_is",
        CONTROLS_RS,
        "offered: offered || list,",
        "offered,",
    ),
    (
        "a view holds no summary",
        "what_acts_on_a_control_tells_it",
        LABELS,
        "if let Some(handed) = of.and_then(|of| of.get(&Kind::Focus)) {",
        "if let Some(handed) = of.and_then(|of| of.get(&Kind::Heads)) {",
    ),
    (
        "a view holds no legend",
        "a_legend_that_a_view_may_have_decides_which_is_the_first",
        LABELS,
        "let kinds = [Kind::Focus, Kind::Heads].into_iter();",
        "let kinds = [Kind::Focus].into_iter();",
    ),
    (
        "a view's text in a button is what is around it",
        "what_is_around_a_view_is_what_is_pressed",
        CONTROLS_RS,
        "            Kind::Text => !self.acts,\n",
        "",
    ),
    (
        "a view's text in a link of a view is what is around that",
        "what_a_view_always_shows_is_there_only_where_it_can_be_used",
        CHECK,
        "there.filter(|(_, around)| around.leaves(kind))",
        "there.filter(|(_, around)| kind == Kind::Text || around.leaves(kind))",
    ),
    (
        "a view's button in a list of a view is there to press",
        "what_a_view_always_shows_is_there_only_where_it_can_be_used",
        CHECK,
        "there.filter(|(_, around)| around.leaves(kind))",
        "there.filter(|(_, around)| kind != Kind::Text || around.leaves(kind))",
    ),
    (
        "a view's option in a group is not there to choose",
        "what_a_view_always_shows_is_there_only_where_it_can_be_used",
        CONTROLS_RS,
        "let offered = kind == Kind::Option || !self.offers;",
        "let offered = !self.offers;",
    ),
    (
        "a group of options holds what can be pressed",
        "what_a_view_always_shows_is_there_only_where_it_can_be_used",
        CONTROLS_RS,
        '"select" | "datalist" | "optgroup"',
        '"select" | "datalist"',
    ),
    (
        "a set of a view's own is headed for what is around it",
        "what_is_beside_a_legend_waits_on_none",
        CONTROLS_RS,
        "if k == Kind::Heads && around.parted\n",
        "if k == Kind::Heads && around.parted && tag.is_empty()\n",
    ),
    (
        "a set in a view is headed for what is around that",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "if *kind == Kind::Heads && shown.around.parted\n",
        "if *kind == Kind::Heads && shown.around.parted && false\n",
    ),
    (
        "a label elsewhere is not of what a view holds",
        "what_is_outside_a_shut_form_acts_on_it",
        LABELS,
        "way.at.is_none_or(|(at, _)| self.has_a_key(body, at))",
        "way.at.is_some_and(|(at, _)| self.has_a_key(body, at))",
    ),
    (
        "a label with a key presses nothing of a view that is shut",
        "a_key_works_on_what_is_hidden",
        LABELS,
        "way.at.is_none_or(|(at, _)| self.has_a_key(body, at))",
        "way.at.is_none()",
    ),
    (
        "a view's button in a list is there to press",
        "what_a_view_always_shows_is_there_only_where_it_can_be_used",
        CONTROLS_RS,
        "let offered = kind == Kind::Option || !self.offers;",
        "let offered = kind != Kind::Heads || !self.offers;",
    ),
    # What the last look found.
    (
        "that a label is there is no news to what it is of",
        "a_label_is_heard_by_what_it_is_of_whichever_is_read_first",
        CHECK,
        "held.entry(kind).or_default().join(&handed) | first {\n"
        "                (grew, again)",
        "held.entry(kind).or_default().join(&handed) | (first && false) {\n"
        "                (grew, again)",
    ),
    (
        "what a view is in is in no set",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        CHECK,
        "out.places.entry(view.is).or_default().insert((def, of));",
        "out.places.entry(view.is).or_default().insert((def, { let _ = of; Vec::new() }));",
    ),
    (
        "a legend is no place of its own",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        CONTROLS_RS,
        "let heads = is_a(body, n, \"legend\") || is_a(body, n, \"summary\");",
        "let heads = false;",
    ),
    (
        "what shuts a view is only a legend",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        CONTROLS_RS,
        "        if heads || may_shut(body, n) {",
        "        if heads {",
    ),
    (
        "two views that wait are in one set",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        LABELS,
        "own.is_some_and(|(s, own)| s.markup.are_shut_together(own, &parts, def));",
        "own.is_some_and(|(s, own)| { s.markup.are_shut_together(own, &parts, def); true });",
    ),
    (
        "no two views are in one set",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        LABELS,
        "own.is_some_and(|(s, own)| s.markup.are_shut_together(own, &parts, def));",
        "own.is_some_and(|(s, own)| { s.markup.are_shut_together(own, &parts, def); false });",
    ),
    (
        "a page that has one of two is asked of the other",
        "what_shuts_a_radio_button_is_asked_of_each_page_that_has_both",
        LABELS,
        "a.all(|(page, at)| b.get(page).is_none_or(|b| b == at))",
        "a.all(|(page, at)| b.get(page).is_some_and(|b| b == at))",
    ),
    (
        "one page that has both in one place is enough",
        "what_shuts_a_radio_button_is_asked_of_each_page_that_has_both",
        LABELS,
        "a.all(|(page, at)| b.get(page).is_none_or(|b| b == at))",
        "a.any(|(page, at)| b.get(page).is_none_or(|b| b == at))",
    ),
    (
        "a view shown in two places is in the one that is read first",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        LABELS,
        "Some(was) if was != at => return None,",
        "Some(was) if was != at => continue,",
    ),
    (
        "one shown in a page and in the layout around it is in the last",
        "a_radio_button_in_a_page_and_in_its_layout_is_in_two_places",
        LABELS,
        "if was.is_some_and(|was| was != at) {",
        "if was.is_some_and(|was| was != at) && false {",
    ),
    (
        "a view in a view is in no set around that",
        "a_radio_button_waits_with_another_only_where_one_thing_shuts_both",
        LABELS,
        "shut.iter().copied().chain(more).collect()",
        "{ let _ = &shut; more.collect() }",
    ),
    (
        "a label is in itself",
        "a_label_that_a_view_is_does_what_it_is_of",
        CONTROLS_RS,
        "        Held::asked(body, &[n], shows, None, false, Some(n))",
        "        Held::asked(body, &[n], shows, None, false, None)",
    ),
    (
        "a view that is a label is what is asked of",
        "a_label_that_a_view_is_does_what_it_is_of",
        CONTROLS_RS,
        "let itself = label == Some(at);",
        "let itself = label == Some(at) || tag == \"label\" && roots.contains(&at);",
    ),
    (
        "a button that holds a view is one",
        "a_button_that_holds_a_view_is_one_all_the_same",
        LABELS,
        "let is_written = self.shows_at(body, at).is_empty();",
        "let is_written = held.views.is_empty();",
    ),
    (
        "a radio button has no label",
        "the_others_of_a_group_are_chosen_by_their_labels",
        LABELS,
        "        let none = [\n",
        "        let none = [\n"
        "            Kind::Radio,\n",
    ),
    (
        "Enter always presses the button of a view",
        "enter_presses_a_button_that_nobody_sees_beside_one_that_waits",
        LABELS,
        "let kinds = kinds.iter().filter(|k| **k != Kind::Default);",
        "let kinds = kinds.iter().filter(|_| true);",
    ),
    (
        "a key in a button is not its own",
        "a_key_in_a_button_presses_it",
        LABELS,
        "            || (self.within(body, n, &[Kind::Key], body.root).iter()).any(|ways| !ways.is_empty())\n",
        "            || (self.within(body, n, &[Kind::Key], body.root).iter()).any(|ways| ways.len() > 9)\n",
    ),
    (
        "a key in a button is told wherever that is",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        if (self.placed",
        "        let hides = |_: &Placed| true;\n"
        "        if (self.placed",
    ),
    (
        "a key in a button that is hidden here is not told",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        if (self.placed",
        "        let hides = |_: &Placed| false;\n"
        "        if (self.placed",
    ),
    (
        "a key in a button of a view that is hidden is not told",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        if (self.placed.get(&n).is_some_and(hides) || self.is_shown(|m| &m.hid))\n"
        "            && !crate::controls::always_has_a_key(body, n)\n",
        "        if self.placed.get(&n).is_some_and(hides)\n"
        "            && !crate::controls::always_has_a_key(body, n)\n",
    ),
    (
        "a key of its own is not enough",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        if (self.placed.get(&n).is_some_and(hides) || self.is_shown(|m| &m.hid))\n"
        "            && !crate::controls::always_has_a_key(body, n)\n",
        "        if (self.placed.get(&n).is_some_and(hides) || self.is_shown(|m| &m.hid))\n",
    ),
    (
        "one key for all is not enough",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        pages.retain(|ways| !ways.iter().any(|way| way.always));\n",
        "        pages.retain(|ways| !ways.is_empty());\n",
    ),
    (
        "what decides that a key is there is not told",
        "a_key_in_a_button_presses_it",
        LABELS,
        "        ways.flat_map(|way| way.decided).collect()\n"
        "    }\n",
        "        drop(ways);\n"
        "        Vec::new()\n"
        "    }\n",
    ),
    (
        "a key in it presses no button that is shut",
        "a_key_in_a_button_presses_it",
        LABELS,
        "let is_keyed = |at: NodeId| keyed(self.has_a_key(body, at));",
        "let is_keyed = |at: NodeId| keyed(crate::controls::has_a_key(body, at));",
    ),
    (
        "a key in a label is not its own",
        "a_key_in_a_button_presses_it",
        LABELS,
        "let keyed = |way: &Way| way.at.is_none_or(|(at, _)| self.has_a_key(body, at));",
        "let keyed = |way: &Way| way.at.is_none_or(|(at, _)| crate::controls::has_a_key(body, at));",
    ),
    (
        "a key in a button of a view presses none that is shut",
        "a_key_in_a_button_presses_it",
        LABELS,
        "let has_a_key = self.has_a_key(body, n);",
        "let has_a_key = crate::controls::has_a_key(body, n);",
    ),
    (
        "all in a set waits on which legend is the first",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "if !crate::controls::may_be_first(body, n, \"legend\", &heads) {",
        "if false && !crate::controls::may_be_first(body, n, \"legend\", &heads) {",
    ),
    (
        "which legend is the first tells nothing",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "            out = self.shut_by(body, &out, &self.label(body, e), e);",
        "            let _ = (e, &mut out);",
    ),
    (
        "a view with a legend is asked which it has twice",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "kinds.filter(|kind| *kind == Kind::Focus || v != n)",
        "kinds.filter(|_| v == n || v != n)",
    ),
    (
        "that what is in a legend can be used is not told",
        "a_legend_in_a_view_is_left_on",
        LABELS,
        "let kinds = [Kind::Focus, Kind::Heads].into_iter();",
        "let kinds = [Kind::Heads].into_iter();",
    ),
    (
        "a view in no set waits on which legend is the first",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "Expr::Template { roots, .. } if self.is_shown(|m| &m.apart) => {",
        "Expr::Template { roots, .. } if self.is_shown(|m| &m.apart) || true => {",
    ),
    (
        "a legend of a view is always the first",
        "what_is_beside_a_legend_waits_on_none",
        LABELS,
        "Expr::Template { roots, .. } if self.is_shown(|m| &m.apart) => {",
        "Expr::Template { roots, .. } if self.is_shown(|m| &m.apart) && false => {",
    ),
    (
        "a set that is on waits on which legend is the first",
        "what_is_beside_a_legend_waits_on_none",
        CONTROLS_RS,
        "if tag == \"fieldset\" && attribute(attrs, \"disabled\").is_some())\n"
        "}",
        "if tag == \"fieldset\" || attribute(attrs, \"disabled\").is_some())\n"
        "}",
    ),
    (
        "what a key presses is always pressed by it",
        "a_key_in_a_button_presses_it",
        LABELS,
        "            way.at.filter(|(at, _)| is_keyed(*at))?;\n"
        "            Some(Way {\n"
        "                always: false,\n",
        "            way.at.filter(|(at, _)| is_keyed(*at))?;\n"
        "            Some(Way {\n"
        "                always: way.always,\n",
    ),
    # What random pages found once they had those shapes.
    (
        "a button that is off here is pressed by no key",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let off = self.is_off(x.at) || self.is_shown(|m| &m.shut);\n",
        "let off = self.is_shown(|m| &m.shut);\n",
    ),
    (
        "a button in a view that is shut is pressed by no key",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "let off = self.is_off(x.at) || self.is_shown(|m| &m.shut);\n",
        "let off = self.is_off(x.at);\n",
    ),
    (
        "a key presses a button that is on too",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let off = self.is_off(x.at) || self.is_shown(|m| &m.shut);\n",
        "let off = true;\n",
    ),
    (
        "a key presses what nothing disables",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "if off && crate::controls::is_a(body, x.at, \"button\") {",
        "if off {",
    ),
    (
        "one that is off and required is filled in",
        "a_radio_button_that_is_off_answers_for_its_group",
        LABELS,
        "                is: Kind::Limited,\n"
        "                ..*c\n",
        "                ..*c\n",
    ),
    (
        "a details always shows a summary",
        "what_nobody_sees_of_a_details_is_nothing_to_press",
        CONTROLS_RS,
        '(tag != "details" || has_a_summary(body, children, false))',
        '(tag != "details" || true)',
    ),
    (
        "a details that is open shows a summary",
        "what_nobody_sees_of_a_details_is_nothing_to_press",
        CONTROLS_RS,
        '(tag != "details" || has_a_summary(body, children, false))',
        '(tag != "details" || opens(body, attrs, children) || attribute(attrs, "open").is_some())',
    ),
    (
        "a radio button is in nothing of its view",
        "radio_buttons_are_shut_together_wherever_each_is_written",
        CHECK,
        ".map(|n| parts.get(n).cloned().unwrap_or_default());\n"
        "            out.radios",
        ".map(|_| Vec::new());\n"
        "            let _ = &parts;\n"
        "            out.radios",
    ),
    (
        "a key in a link of a view presses what is around that",
        "a_key_in_a_view_presses_what_is_around_it",
        CONTROLS_RS,
        "            Kind::Key => !self.keeps,\n",
        "",
    ),
    (
        "a key on a link presses what is around that",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        "k == Kind::Key && (keeps_a_key(tag, attrs) || !around.lets_out(k))",
        "k == Kind::Key && !around.lets_out(k)",
    ),
    (
        "what a key of a label presses is what is around that",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n',
        '                tag == "a" || HOLDS.contains(&tag) && (tag == "label" || !is_interactive(tag, attrs))\n',
    ),
    (
        "a space is a key",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        "key.next().is_some_and(|c| !c.is_whitespace()) && key.next().is_none()",
        "key.next().is_some() && key.next().is_none()",
    ),
    (
        "a word is a key",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        "key.next().is_some_and(|c| !c.is_whitespace()) && key.next().is_none()",
        "key.next().is_some_and(|c| !c.is_whitespace())",
    ),
    (
        "a key that is always heard is there for some",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '"accesskey" => !matches!(k, Kind::Key | Kind::AnyKey) || is_a_key(a),',
        '"accesskey" => k != Kind::AnyKey && (k != Kind::Key || is_a_key(a)),',
    ),
    (
        "a key that is always there is there for some",
        "a_key_in_a_button_presses_it",
        CONTROLS_RS,
        '"accesskey" => !matches!(k, Kind::Key | Kind::AnyKey) || is_a_key(a),',
        '"accesskey" => k != Kind::Key && (k != Kind::AnyKey || is_a_key(a)),',
    ),
    (
        "whatever a key says, it is one",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '"accesskey" => !matches!(k, Kind::Key | Kind::AnyKey) || is_a_key(a),',
        '"accesskey" => { let _ = is_a_key(a); true }',
    ),
    (
        "a view that is told of a key has one",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        'if has("accesskey") && !is_a_view(tag) {',
        'if has("accesskey") {',
    ),
    (
        "a view in a link has a key of what is around that",
        "a_key_in_a_view_presses_what_is_around_it",
        LABELS,
        "|| *kind == Kind::Key && !shown.around.lets_out(*kind)\n",
        "|| false\n",
    ),
    (
        "a page in a button has no key",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "        let pages = pages(&held).into_iter();\n"
        "        let ways = pages.map(|page| self.ways(body, &held, page, kinds, by));\n",
        "        let ways = std::iter::once(self.ways(body, &held, None, kinds, by));\n",
    ),
    (
        "a key on what is in a button presses that too",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        ".extend(self.pressed_within(body, n, &[Kind::Key], by));",
        ".extend(self.pressed_within(body, n, &[Kind::AnyKey], by));",
    ),
    (
        "a key in what is pressed here is told wherever that is",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides)\n"
        "            || self.is_shown(|m| &m.hid)\n"
        "            || off &&",
        "        let hides = |_: &Placed| true;\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides)\n"
        "            || self.is_shown(|m| &m.hid)\n"
        "            || off &&",
    ),
    (
        "a key in what is hidden here is not heard",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides)\n"
        "            || self.is_shown(|m| &m.hid)\n"
        "            || off &&",
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides) && false\n"
        "            || self.is_shown(|m| &m.hid)\n"
        "            || off &&",
    ),
    (
        "a key in what a view hides is not heard",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides)\n"
        "            || self.is_shown(|m| &m.hid)\n"
        "            || off &&",
        "        let hides = |is: &Placed| !is.shown().is_empty();\n"
        "        let off = self.is_off(n) || self.is_shown(|m| &m.shut);\n"
        "        self.placed.get(&n).is_some_and(hides)\n"
        "            || off &&",
    ),
    (
        "what is pressed by its own key waits on another",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "                    && !self.is_pressed_by_a_key(body, x.at)\n",
        "",
    ),
    (
        "what is around a link does not hear its key",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "out.extend(self.pressed_within(body, x.at, &[Kind::AnyKey], h.at));",
        "out.extend(self.pressed_within(body, x.at, &[Kind::Key], h.at));",
    ),
    (
        "no link in a button that is off is pressed",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let ways = keys.into_iter().chain(focus).filter(|_| !enough);",
        "let _ = &focus;\n"
        "                        let ways = keys.into_iter().filter(|_| !enough);",
    ),
    (
        "no key in a button that is off presses it",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let ways = keys.into_iter().chain(focus).filter(|_| !enough);",
        "let ways = focus.into_iter().filter(|_| !enough);",
    ),
    (
        "no key opens a drawer",
        "a_key_opens_a_details_by_a_summary_that_nobody_sees",
        LABELS,
        "false => self.pressed_within(body, c, &[Kind::Key], body.root),",
        "false => self.pressed_within(body, c, &[], body.root),",
    ),
    (
        "a key in a drawer opens it",
        "a_key_opens_a_details_by_a_summary_that_nobody_sees",
        LABELS,
        "for c in crate::controls::summaries_in(body, children) {",
        "for &c in children {",
    ),
    (
        "what is around a radio button here is no matter",
        "radio_buttons_are_shut_together_wherever_each_is_written",
        LABELS,
        '            parts.extend(crate::controls::says(body, c.at, "disabled").then_some(c.at));\n',
        "            parts.clear();\n",
    ),
    (
        "a radio button that is off itself is off with its set",
        "radio_buttons_are_shut_together_wherever_each_is_written",
        LABELS,
        '            parts.extend(crate::controls::says(body, c.at, "disabled").then_some(c.at));\n',
        "",
    ),
    (
        "one radio button of a view stands for all",
        "radio_buttons_are_shut_together_wherever_each_is_written",
        LABELS,
        "self.radios.get(&b).into_iter().flatten().all(|parts| {",
        "self.radios.get(&b).into_iter().flatten().any(|parts| {",
    ),
    (
        "a summary that keeps its press is one to press",
        "what_nobody_sees_of_a_details_is_nothing_to_press",
        CONTROLS_RS,
        '(tag != "details" || has_a_summary(body, children, false))',
        '(tag != "details" || has_a_summary(body, children, true))',
    ),
    (
        "a summary that keeps its press opens nothing",
        "what_nobody_sees_of_a_details_is_nothing_to_press",
        CONTROLS_RS,
        "        || has_a_summary(body, children, true)\n",
        "        || has_a_summary(body, children, false)\n",
    ),
    (
        "one page's key for all is every page's",
        "a_layout_is_told_what_its_pages_show_in_it",
        LABELS,
        "        pages.retain(|ways| !ways.iter().any(|way| way.always));\n",
        "        if pages.iter().flatten().any(|way| way.always) {\n"
        "            pages.clear();\n"
        "        }\n",
    ),
    (
        "a key in any part to press presses only that",
        "a_key_in_a_view_presses_what_is_around_it",
        CONTROLS_RS,
        "            Kind::Key => !self.keeps,\n",
        "            Kind::Key => !self.acts,\n",
    ),
    (
        "a key on a control presses what is around that",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '    is_a_control(tag) || tag == "a" && attribute(attrs, "href").is_some()\n',
        '    tag == "a" && attribute(attrs, "href").is_some()\n',
    ),
    (
        "a key on what is no link presses only that",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '    is_a_control(tag) || tag == "a" && attribute(attrs, "href").is_some()\n',
        '    is_a_control(tag) || tag == "a" && { let _ = attrs; true }\n',
    ),
    (
        "a key on a field is heard around it",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n',
        '                tag != "label"\n',
    ),
    (
        "a key on a hidden input is one",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n',
        '                tag == "a" || (tag == "input" || HOLDS.contains(&tag)) && !is_interactive(tag, attrs)\n',
    ),
    (
        "a key on a link may be heard by nothing",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n',
        "                HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n",
    ),
    (
        "what has a key may not be there to use",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '"accesskey" => !matches!(k, Kind::Key | Kind::AnyKey) || is_a_key(a),',
        '"accesskey" => matches!(k, Kind::Key | Kind::AnyKey) && is_a_key(a),',
    ),
    (
        "what a key is decides nothing",
        "a_key_in_a_button_presses_it",
        CONTROLS_RS,
        '        "accesskey" => &Kind::ALL,\n',
        '        "accesskey" => &[],\n',
    ),
    (
        "a summary in a block opens nothing",
        "a_key_opens_a_details_by_a_summary_that_nobody_sees",
        CONTROLS_RS,
        "            Node::Block { children, .. } => out.extend(summaries_in(body, children)),\n",
        "",
    ),
    (
        "a key on what is not seen presses nothing around it",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "true => self.keys_apart(body, x, page, handler),",
        "true => Vec::<Way>::new(),",
    ),
    (
        "a key works only on what is seen",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "            out.extend(self.ways_by_a_key(body, n, surely));\n",
        "",
    ),
    (
        "a key for all makes no one stand for another",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "        let own = self.always_has_a_key(body, n).then(|| is.by_a_key());\n",
        "        let own = (false && self.always_has_a_key(body, n)).then(|| is.by_a_key());\n",
    ),
    (
        "a key for some is one for all",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "        let own = self.always_has_a_key(body, n).then(|| is.by_a_key());\n",
        "        let own = self.has_a_key(body, n).then(|| is.by_a_key());\n",
    ),
    (
        "a key of a label works only where that is seen",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "|| labels.into_iter().any(|(at, _)| self.has_a_key(body, at));",
        "|| labels.into_iter().any(|(at, _)| self.has_a_key(body, at) && false);",
    ),
    (
        "a key on an option works only where its list is seen",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "                Rc::new(vec![is.itself(), is.there()])\n",
        "                Rc::new(vec![is.itself()])\n",
    ),
    (
        "a key leaves the others of a group there",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "            true => self.ways_by_a_key(body, n, false),\n",
        "            true => Vec::new(),\n",
    ),
    (
        "another with a key is no other",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "                && covers(&keyed, &self.ways_by_a_key(body, at, true))\n",
        "                && keyed.is_empty()\n",
    ),
    (
        "a key in a label is nothing to press there",
        "a_key_is_what_a_browser_takes_for_one",
        LABELS,
        "        let presses = [Kind::Text, Kind::Key];\n",
        "        let presses = [Kind::Text, Kind::Text];\n",
    ),
    (
        "a key on a part decides that all in it is used",
        "a_key_is_what_a_browser_takes_for_one",
        CONTROLS_RS,
        '        "accesskey" => &Kind::ALL,\n',
        "",
    ),
    (
        "a key on an option works only where its list is on",
        "nothing_stands_for_another_where_there_is_a_key",
        LABELS,
        "                Rc::new(vec![is.itself(), is.there()])\n",
        "                Rc::new(vec![is.itself(), is.labelled(false)])\n",
    ),
    (
        "a link for all in a button that is off is not enough",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let enough = link || keys.iter().any(|way| way.always);",
        "let _ = link;\n"
        "                        let enough = keys.iter().any(|way| way.always);",
    ),
    (
        "a key for all in a button that is off is not enough",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        "let enough = link || keys.iter().any(|way| way.always);",
        "let enough = link;",
    ),
    (
        "a field in a button that is off is a link in it",
        "a_key_in_a_button_that_is_off_presses_it",
        LABELS,
        'c.is == Kind::Focus && c.always && crate::controls::is_a(body, c.at, "a")',
        "c.is == Kind::Focus && c.always",
    ),
    (
        "a key on what is no element of HTML presses that",
        "a_key_in_what_is_pressed_itself_is_not_enough_around_it",
        CONTROLS_RS,
        '                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)\n',
        '                tag == "a" || tag != "input" && !is_interactive(tag, attrs)\n',
    ),
    (
        "another without a key is another",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "                && covers(&keyed, &self.ways_by_a_key(body, at, true))\n",
        "",
    ),
    (
        "a view's key in a details presses what is around that",
        "a_key_in_what_is_pressed_itself_is_not_enough_around_it",
        CONTROLS_RS,
        "offered && self.lets_out(kind) && !(kind == Kind::Key && self.acts)",
        "offered && self.lets_out(kind)",
    ),
    (
        "a key in a label presses what is around that",
        "a_key_in_what_is_pressed_itself_is_not_enough_around_it",
        CONTROLS_RS,
        "                            && !(k == Kind::Key && around.acts);\n",
        "                            && !(k == Kind::Key && around.acts && false);\n",
    ),
    (
        "a key presses twice",
        "no_key_presses_twice",
        CONTROLS_RS,
        '"dblclick" => Raised::ByPressingTwice,',
        '"dblclick" => Raised::ByPressing,',
    ),
    (
        "a popover that is shut keeps a key from what is in it",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        CONTROLS_RS,
        "odd.map(|need| Need::ByAKey(Box::new(need)));",
        "odd.map(|need| Some(need).unwrap());",
    ),
    (
        "a key works in a set that is off",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        CONTROLS_RS,
        "        let all = [&self.there, &self.on].into_iter().flatten().cloned();\n"
        "        all.chain(odd).collect()",
        "        let all = [&self.there].into_iter().flatten().cloned();\n"
        "        all.chain(odd).collect()",
    ),
    (
        "a label with a key is there whatever shows it",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "Some(is.by_a_key().into_iter().chain(label).collect())",
        "Some(is.by_a_key().into_iter().chain(label.into_iter().take(0)).collect())",
    ),
    (
        "a radio button is there wherever its label with a key is",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "Some(is.by_a_key().into_iter().chain(label).collect())",
        "Some(label)",
    ),
    (
        "a key of a label is for none",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "        own.into_iter().chain(by_a_label).collect()",
        "        own.into_iter().chain(by_a_label.take(0)).collect()",
    ),
    (
        "a label may have a key where it always has one",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "*known && self.always_has_a_key(body, *at)",
        "*known && self.has_a_key(body, *at)",
    ),
    (
        "a key there at times is one for all",
        "a_key_chooses_a_radio_button_that_nobody_sees",
        LABELS,
        "                .all(|ways| ways.iter().any(|way| way.always))\n",
        "                .all(|ways| !ways.is_empty())\n",
    ),
    (
        "a key in a button that nobody sees is told twice",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "        if self.may_be_pressed_unseen(body, x.at) {\n"
        "            return Vec::new();\n",
        "        if false && self.may_be_pressed_unseen(body, x.at) {\n"
        "            return Vec::new();\n",
    ),
    (
        "a key in a button that is off says nothing",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "pressed.partition(|n| self.may_be_pressed_unseen(body, *n));",
        "pressed.partition(|_| false);",
    ),
    (
        "a key in what is no button says nothing",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "        let pressed = pressed.filter(|n| crate::controls::is_there_to_press(body, *n));\n",
        "",
    ),
    (
        "a key in a button says more than that",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "        held.controls.retain(|c| !within.contains(&c.at));\n",
        "",
    ),
    (
        "a key of a view in a button says more than that",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "        held.views.retain(|v| !within.contains(&v.at));\n",
        "",
    ),
    (
        "a summary has no key of its own",
        "a_key_opens_a_details_by_a_summary_that_nobody_sees",
        LABELS,
        "true => self.uses_of(body, c, &[Kind::Key]),",
        "true => Vec::new(),",
    ),
    (
        "a summary with a key for all waits on another",
        "a_key_opens_a_details_by_a_summary_that_nobody_sees",
        LABELS,
        "match crate::controls::always_has_a_key(body, c) {",
        "match false && crate::controls::always_has_a_key(body, c) {",
    ),
    (
        "a key on a label presses that",
        "a_key_in_what_is_pressed_itself_is_not_enough_around_it",
        LABELS,
        ' && !crate::controls::is_a(body, n, "label")\n',
        "\n",
    ),
    (
        "a key for all is not enough beside a text",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "let there = there || keys.iter().any(|w| w.always);",
        "let there = there || keys.len() > 99;",
    ),
    (
        "a key beside a button says nothing",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "                out.extend(keys.into_iter().flat_map(|w| w.decided));\n",
        "",
    ),
    (
        "a key says nothing where one is always there",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "match raised == Raised::ByPressing && !seen {",
        "match raised == Raised::ByPressing && !seen && !any {",
    ),
    (
        "a key is told beside what nothing can disable",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "match raised == Raised::ByPressing && !seen {",
        "match raised == Raised::ByPressing {",
    ),
    (
        "a button that may be off is always there to press",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "c.is == Kind::Seen && c.always && !crate::controls::may_be_off(body, c.at)",
        "c.is == Kind::Seen && c.always",
    ),
    (
        "what is there at times is always there to press",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "c.is == Kind::Seen && c.always && !crate::controls::may_be_off(body, c.at)",
        "c.is == Kind::Seen && !crate::controls::may_be_off(body, c.at)",
    ),
    (
        "a link in a button that is off presses what is around that",
        "a_key_says_no_more_than_the_button_it_is_in",
        LABELS,
        "within.filter(|n| !unseen.contains(n)).collect();",
        "within.collect();",
    ),
]

# A verify's length is its slowest recipe's. `just e14-labels-across-views`
# runs the tests and part 1, and `-2` after its name part 2, each after a baseline
# of its own; `evidence_counts.py` holds the two to every mutant once.
PARTS = mutation_parts.even(len(MUTANTS), 2)

SUITES = ("labels_across_views", "views_compose")


def tests(suite, name=None):
    """What runs the tests of `suite`, or the one of that name alone."""
    cmd = ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", suite]
    return cmd if name is None else [*cmd, "--", "--exact", name]


def run(cmd):
    """(built, passed, failed) over one test command."""
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    m = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", r.stdout + r.stderr)
    return (False, 0, 0) if m is None else (True, int(m.group(1)), int(m.group(2)))


def held_by(test):
    """What runs the test that a mutant names. All of them take a minute, and one
    a few seconds."""
    suite, _, name = test.rpartition("::")
    return tests(suite or SUITES[0], name)


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    chosen, which = mutation_parts.chosen(
        sys.argv[1:], MUTANTS, PARTS, "labels_across_views_mutations.py"
    )
    if which:
        print(which, flush=True)
    baseline = [run(tests(suite)) for suite in SUITES]
    passed, failed = sum(p for _, p, _ in baseline), sum(f for *_, f in baseline)
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
    if failed or not all(built and passed for built, passed, _ in baseline):
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, test, path, anchor, replacement in chosen:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}", flush=True)
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = run(held_by(test))
        finally:
            path.write_text(original)
        # A mutant that does not build shows nothing about the tests, and a name
        # that no test has runs none.
        if not built:
            verdict = "INVALID (does not build)"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what} [{test}]: {verdict}", flush=True)

    print(f"{len(chosen) - survivors} of {len(chosen)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
