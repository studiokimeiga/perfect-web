//! **A label is followed from one view or handler to another** (the ADR titled
//! "What a page passes, shows or keeps in a signal carries its label").
//!
//! At `7b6f9c17` each of these checked clean, built, and wrote a reader's own
//! value, or what it decided, to a public log:
//! - a view that logs what a page passed it;
//! - a handler that logs a module's signal another handler had set;
//! - a handler inside `{#if me == "x"}`, pressed only where that held, or on a
//!   button `disabled` where it did not;
//! - a handler that logs `e.value` of an `<input>` shown a reader's own, written
//!   `on:blur={e => save(e)}` or `on:blur={save}`.
//!
//! And what the device keeps was sent to the server the same three ways.
//!
//! Each case is a program of its own. Every `«` marks where one diagnostic
//! must point, and there must be no other.

use pw_core::check::check_sources;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw"),
    ));
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

/// `Me` is the reader's own, `Team` their organization's; `Menu` is everyone's. `ship` writes to a public
/// log, and `keep` to a private one.
const HEAD: &str = "module t

import log
import context
import domain
import events.{ BlurEvent, ChangeEvent, CloseEvent, InputEvent, KeyEvent, PressEvent }
import capability.{ Organization, OrganizationId, Private, Public, User, UserId }

signal shared: String

signal other: String

user query Me(reader: User<UserId>) -> String !{}
    cache private
    key reader
{
    \"me\"
}

user query Late(reader: User<UserId>) -> Result<String, String> !{}
    cache private
    key reader
    delivery streamed
    timeout 3.seconds
{
    Ok(\"me\")
}

query Team(org: Organization<OrganizationId>) -> String !{}
    cache private
    key org
{
    \"team\"
}

query Menu(store: String) -> String !{}
    cache shared
    key store
{
    \"menu\"
}

fn ship(x: String) -> () !{ log<Public> } {
    log.public(x)
}

fn keep(x: String) -> () !{ log<Private> } {
    log.private(x)
}

";

/// A page that reads both, provides both signals and shows `markup`.
fn page(name: &str, markup: &str) -> String {
    page_giving(name, "\"a\"", markup)
}

/// The same, with `shared` first given `value`.
fn page_giving(name: &str, value: &str, markup: &str) -> String {
    format!(
        "user page {name}() !{{ log<Public>, log<Private>, session.read }} {{\n    \
         route \"/{name}\"\n    cache private\n    \
         let me = query Me(context.current_user())\n    let menu = query Menu(\"a\")\n    \
         let team = query Team(context.current_organization())\n    \
         provide shared = {value}\n    provide other = \"b\"\n    view {{\n        \
         <title>\"{name}\"</title>\n        <main>\n            <h1>\"{name}\"</h1>\n            \
         {markup}\n        </main>\n    }}\n}}\n\n"
    )
}

/// A view that holds `markup`.
fn view(sig: &str, markup: &str) -> String {
    format!("user view {sig} !{{ log<Public>, log<Private> }} {{\n    {markup}\n}}\n\n")
}

/// A button that does `what`.
fn press(what: &str) -> String {
    format!("<button type=\"button\" on:press={{() => {{ {what} }}}}>\"go\"</button>")
}

/// The diagnostics of `t.pw`.
fn told(src: &str) -> Vec<pw_core::diagnostics::Diagnostic> {
    check_sources(&sources(&format!("{HEAD}{src}")))
        .into_iter()
        .filter(|(file, _)| file == "t.pw")
        .flat_map(|(_, ds)| ds)
        .collect()
}

fn judge(cases: &[(&str, String)]) {
    judged(cases, "PW5006", "User<UserId>");
}

/// Each case is told `code` at each mark, saying `words`, and nothing else.
fn judged(cases: &[(&str, String)], code: &str, words: &str) {
    let code = format!("t.pw: {code}");
    let mut wrong = Vec::new();
    for (name, marked) in cases {
        let marked = format!("{HEAD}{marked}");
        let mut expected = Vec::new();
        let mut src = String::new();
        for (i, part) in marked.split('«').enumerate() {
            if i > 0 {
                expected.push(src.len());
            }
            src += part;
        }
        let mut found: Vec<(usize, String)> = check_sources(&sources(&src))
            .into_iter()
            .flat_map(|(file, ds)| ds.into_iter().map(move |d| (file.clone(), d)))
            .map(|(file, d)| {
                (
                    d.primary_span.start,
                    format!("{file}: {} {}", d.code, d.message),
                )
            })
            .collect();
        found.sort();
        let at: Vec<usize> = found.iter().map(|(at, _)| *at).collect();
        let right = found
            .iter()
            .all(|(_, d)| d.starts_with(&code) && d.contains(words));
        if at != expected || !right {
            let lines: Vec<String> = found
                .iter()
                .map(|(at, d)| {
                    let line = src.get(..*at).map_or(0, |s| s.matches('\n').count() + 1);
                    format!("  line {line} {d}")
                })
                .collect();
            wrong.push(format!(
                "{name}: expected {} told, got {}\n{}",
                expected.len(),
                found.len(),
                lines.join("\n")
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_view_that_logs_what_it_is_passed_is_told_whose_it_is() {
    let logs = |at: &str| view("Row(x: String)", &press(&format!("ship({at}x)")));
    judge(&[
        ("a prop", logs("«") + &page("P", "<Row x={me} />")),
        (
            "through a view between",
            logs("«")
                + &view("Between(y: String)", "<Row x={y} />")
                + &page("P", "<Between y={me} />"),
        ),
        (
            "passed by one page of two",
            logs("«") + &page("P", "<Row x={menu} />") + &page("Q", "<Row x={me} />"),
        ),
        (
            "what it decides in the view",
            view("Row(x: String)", &press("if x == \"a\" { «ship(\"yes\") }"))
                + &page("P", "<Row x={me} />"),
        ),
        (
            "beside another prop",
            view(
                "Row(y: String, x: String)",
                &format!("<p>{{y}}</p>{}", press("ship(«x)")),
            ) + &page("P", "<Row x={me} y={menu} />"),
        ),
        ("a public prop", logs("") + &page("P", "<Row x={menu} />")),
        (
            "kept to a private log",
            view("Row(x: String)", &press("keep(x)")) + &page("P", "<Row x={me} />"),
        ),
        (
            "the other prop is logged",
            view(
                "Row(x: String, y: String)",
                &format!("<p>{{x}}</p>{}", press("ship(y)")),
            ) + &page("P", "<Row x={me} y={menu} />"),
        ),
        (
            "a constant is logged",
            view(
                "Row(x: String)",
                &format!("<p>{{x}}</p>{}", press("ship(\"pressed\")")),
            ) + &page("P", "<Row x={me} />"),
        ),
    ]);
}

#[test]
fn a_modules_signal_carries_what_any_body_beside_it_put_there() {
    let set = |v: &str| press(&format!("shared = {v}"));
    let logs = press("ship(«shared)");
    let quiet = press("ship(shared)");
    let holds = |sig: &str, markup: &str| view(sig, markup);
    judge(&[
        (
            "set by a view that holds no control",
            view(
                "Sets(x: String)",
                "<details open on:press={() => { shared = x }}><p>\"b\"</p></details>",
            ) + &page(
                "P",
                &("<Sets x={me} />".to_string() + &press("ship(«shared)")),
            ),
        ),
        ("in one body", page("P", &(set("me") + &logs))),
        ("provided", page_giving("P", "me", &logs)),
        (
            "logged by a view",
            holds("Bar()", &logs) + &page("P", &(set("me") + "<Bar />")),
        ),
        (
            "set by a view it was passed to",
            holds("Pick(x: String)", &set("x")) + &page("P", &(format!("<Pick x={{me}} />{logs}"))),
        ),
        (
            "from one view to another",
            holds("Pick(x: String)", &set("x"))
                + &holds("Bar()", &logs)
                + &page("P", "<Pick x={me} /><Bar />"),
        ),
        (
            "through another signal",
            page(
                "P",
                &(set("me") + &press("other = shared") + &press("ship(«other)")),
            ),
        ),
        (
            "set where it decides",
            page("P", &(press("if me == \"x\" { shared = \"y\" }") + &logs)),
        ),
        (
            "what it decides",
            page(
                "P",
                &(set("me") + &press("if shared == \"x\" { «ship(\"yes\") }")),
            ),
        ),
        (
            "set to a public value too",
            page("P", &(set("me") + &set("menu") + &logs)),
        ),
        (
            "through a view that shows a view",
            holds("Bar()", &logs)
                + &holds("Between()", "<Bar />")
                + &page("P", &(set("me") + "<Between />")),
        ),
        (
            "in a field of it",
            "type Pair = Pair { name: String, note: String }\n\nsignal form: Pair\n\n".to_string()
                + &page("P", &(press("form.name = me") + &press("ship(«form.name)"))).replace(
                    "    provide other",
                    "    provide form = Pair { name: \"a\", note: \"b\" }\n    provide other",
                ),
        ),
        (
            "by its module's name",
            page("P", &(press("t.shared = me") + &press("ship(«t.shared)"))),
        ),
        (
            "a view's own binding of its name",
            holds(
                "Pick(x: String)",
                &format!(
                    "signal shared: String = \"a\"\n    <p>{{shared}}</p>{}",
                    press("shared = x")
                ),
            ) + &page("P", &(quiet.clone() + "<Pick x={me} />")),
        ),
        ("a public value", page("P", &(set("menu") + &quiet))),
        (
            "the other signal",
            page("P", &(set("me") + &press("ship(other)"))),
        ),
        (
            "another page's",
            holds(
                "Bar()",
                &format!("<p>{{shared}}</p>{}", press("keep(shared)")),
            ) + &page("P", &(set("me") + "<Bar />"))
                + &page("Q", &(set("menu") + "<Bar />" + &quiet)),
        ),
        (
            "a page's own binding of its name",
            "user page P() !{ log<Public>, session.read } {\n    route \"/P\"\n    \
             cache private\n    let me = query Me(context.current_user())\n    \
             signal shared: String = \"a\"\n    view {\n        <title>\"P\"</title>\n        \
             <main>\n            <h1>\"P\"</h1>\n            <p>{me}{shared}</p>\n            \
             <button type=\"button\" on:press={() => { ship(shared) }}>\"go\"</button>\n        \
             </main>\n    }\n}\n\n"
                .to_string()
                + &page("Q", &set("me")),
        ),
    ]);
}

#[test]
fn a_handler_is_told_what_decided_that_it_is_shown() {
    let logs = press("«ship(\"pressed\")");
    let quiet = press("ship(\"pressed\")");
    let bar = |markup: &str| view("Bar()", markup);
    judge(&[
        (
            "beside a value in a block",
            page("P", &format!("{{#if menu == \"x\"}}{{me}}{quiet}{{/if}}")),
        ),
        (
            "on a dialog opened after its handler",
            page(
                "P",
                "<dialog aria-label=\"n\" on:keydown={() => { «ship(\"k\") }} \
                 open={me == \"x\"}><p>\"b\"</p></dialog>",
            ),
        ),
        (
            "in an if",
            page("P", &format!("{{#if me == \"x\"}}{logs}{{/if}}")),
        ),
        (
            "in its else",
            page(
                "P",
                &format!("{{#if me == \"x\"}}<p>\"a\"</p>{{:else}}{logs}{{/if}}"),
            ),
        ),
        (
            "after an else if",
            page(
                "P",
                &format!(
                    "{{#if menu == \"x\"}}{quiet}{{:else if me == \"x\"}}{logs}{{:else}}{logs}{{/if}}"
                ),
            ),
        ),
        (
            "deeper",
            page(
                "P",
                &format!("{{#if me == \"x\"}}<div>{{#if menu == \"x\"}}{logs}{{/if}}</div>{{/if}}"),
            ),
        ),
        (
            "where a query failed",
            page(
                "P",
                &format!(
                    "<stream query={{Late(context.current_user())}}><placeholder><p>\"a\"</p>\
                     </placeholder><ready as={{m}}><p>{{m}}</p></ready><failed as={{_e}}>{logs}\
                     </failed></stream>"
                ),
            ),
        ),
        (
            "before it answered",
            page(
                "P",
                &format!(
                    "<stream query={{Late(context.current_user())}}><placeholder>{quiet}\
                     </placeholder><ready as={{m}}><p>{{m}}</p></ready><failed as={{_e}}>\
                     <p>\"b\"</p></failed></stream>"
                ),
            ),
        ),
        (
            "on a button disabled by it",
            page(
                "P",
                &logs.replace("<button", "<button disabled={me == \"x\"}"),
            ),
        ),
        (
            "disabled after the handler",
            page(
                "P",
                &logs.replace(">\"go\"", " disabled={me == \"x\"}>\"go\""),
            ),
        ),
        (
            "in what is hidden by it",
            page(
                "P",
                &format!("<div hidden={{me == \"x\"}}><p>{logs}</p></div>"),
            ),
        ),
        (
            "in what is inert by it",
            page(
                "P",
                &format!("<div inert={{me == \"x\"}}><p>{logs}</p></div>"),
            ),
        ),
        (
            "in details it opens",
            page(
                "P",
                &format!("<details open={{me == \"x\"}}><summary>\"a\"</summary>{logs}</details>"),
            ),
        ),
        (
            "a view in what is hidden by it",
            bar(&logs) + &page("P", "<div hidden={me == \"x\"}><Bar /></div>"),
        ),
        (
            "on a button disabled by another",
            page(
                "P",
                &format!(
                    "<button type=\"button\" disabled={{me == \"x\"}}>\"a\"</button>{}",
                    quiet.replace("<button", "<button disabled={menu == \"x\"}")
                ),
            ),
        ),
        (
            "a view whose prop is called that",
            view("Bar(open: String)", &format!("<p>{{open}}</p>{quiet}"))
                + &page("P", "<Bar open={me} />"),
        ),
        (
            "a view shown there",
            bar(&logs) + &page("P", "{#if me == \"x\"}<Bar />{/if}"),
        ),
        (
            "a view in a view shown there",
            bar(&logs)
                + &view("Between()", "<Bar />")
                + &page("P", "{#if me == \"x\"}<Between />{/if}"),
        ),
        (
            "shown by a prop",
            bar(&logs)
                + &view("Between(y: String)", "{#if y == \"x\"}<Bar />{/if}")
                + &page("P", "<Between y={me} />"),
        ),
        (
            "what it sets there",
            page(
                "P",
                &format!(
                    "{{#if me == \"x\"}}{}{{/if}}{}",
                    press("shared = \"y\""),
                    press("ship(«shared)")
                ),
            ),
        ),
        (
            "a public condition",
            page(
                "P",
                &format!("{{#if menu == \"x\"}}{quiet}{{/if}}<p>{{me}}</p>"),
            ),
        ),
        (
            "in an element that has it",
            page("P", &format!("<div title={{me}}>{{me}}{quiet}</div>")),
        ),
        (
            "beside one",
            page(
                "P",
                &format!("{{#if me == \"x\"}}<p>\"a\"</p>{{/if}}{quiet}"),
            ),
        ),
        (
            "a view shown beside one",
            bar(&quiet) + &page("P", "{#if me == \"x\"}<p>\"a\"</p>{/if}<Bar />"),
        ),
    ]);
}

#[test]
fn a_function_in_a_view_reads_what_its_uses_give_it() {
    let tells = |prop: &str| {
        view(
            "Row(x: String)",
            &format!("fn tell() -> String {{ x }}\n    {}", press(prop)),
        )
    };
    judge(&[
        (
            "a private prop",
            tells("ship(«tell())") + &page("P", "<Row x={me} />"),
        ),
        (
            "and puts elsewhere",
            tells("other = tell()")
                + &page(
                    "P",
                    &("<Row x={me} />".to_string() + &press("ship(«other)")),
                ),
        ),
        (
            "a public one",
            tells("ship(tell())") + &page("P", "<Row x={menu} />"),
        ),
    ]);
}

#[test]
fn an_event_hands_back_what_its_element_was_shown() {
    let on = |event: &str, of: &str, what: &str| {
        format!("on:{event}={{(e: {of}) => {{ {what}; other = \"c\" }}}}")
    };
    let logs = |event: &str, of: &str| on(event, of, "ship(«e.value)");
    let quiet = |event: &str, of: &str| on(event, of, "ship(e.value)");
    let input =
        |value: &str, on: &str| format!("<input aria-label=\"n\" value={{{value}}} {on} />");
    let chosen = |held: &str, on: &str| format!("<select aria-label=\"n\" {on}>{held}</select>");
    judge(&[
        (
            "an input",
            page("P", &input("me", &logs("blur", "BlurEvent"))),
        ),
        (
            "an option",
            page(
                "P",
                &format!(
                    "<select aria-label=\"n\" {}><option value={{menu}}>\"a\"</option>\
                     <option value={{me}}>\"b\"</option></select>",
                    logs("change", "ChangeEvent")
                ),
            ),
        ),
        (
            "an option's text",
            page(
                "P",
                &format!(
                    "<select aria-label=\"n\" {}><option>{{me}}</option></select>",
                    logs("change", "ChangeEvent")
                ),
            ),
        ),
        (
            "which option was chosen",
            page(
                "P",
                &chosen(
                    "<option value=\"a\" selected={me == \"x\"}>\"a\"</option>\
                     <option value=\"b\">\"b\"</option>",
                    &logs("change", "ChangeEvent"),
                ),
            ),
        ),
        (
            "an input shown a prop",
            view("Edit(x: String)", &input("x", &logs("blur", "BlurEvent")))
                + &page("P", "<Edit x={me} />"),
        ),
        (
            "an option of a view's",
            view("Opts(x: String)", "<option value={x}>\"a\"</option>")
                + &page(
                    "P",
                    &chosen("<Opts x={me} />", &logs("change", "ChangeEvent")),
                ),
        ),
        (
            "an option a view shows of a signal",
            view("Opts()", "<option value={shared}>\"a\"</option>")
                + &view("Between()", "<Opts />")
                + &view(
                    "Pick(on: String)",
                    &chosen("<Between />", &logs("change", "ChangeEvent")),
                )
                + &page("P", &(press("shared = me") + "<Pick on={menu} />")),
        ),
        (
            "and put in another signal",
            view("Opts()", "<option value={shared}>\"a\"</option>")
                + &view(
                    "Pick()",
                    &chosen(
                        "<Opts />",
                        "on:change={(e: ChangeEvent) => { other = e.value }}",
                    ),
                )
                + &page(
                    "P",
                    &(press("shared = me") + "<Pick />" + &press("ship(«other)")),
                ),
        ),
        (
            "one a view shows of its own signal",
            view("Opts()", "<option value={shared}>\"a\"</option>")
                + &view(
                    "Pick()",
                    &format!(
                        "provide shared = \"a\"\n    <div>{}</div>",
                        chosen("<Opts />", &quiet("change", "ChangeEvent"))
                    ),
                )
                + &page("P", &(press("shared = me") + "<Pick />")),
        ),
        (
            "a view beside it",
            view("Tells()", "<p>{shared}</p>")
                + &page(
                    "P",
                    &(press("shared = me")
                        + "<Tells />"
                        + &input("menu", &quiet("blur", "BlurEvent"))),
                ),
        ),
        (
            "kept in a signal",
            page(
                "P",
                &(input("me", &on("input", "InputEvent", "shared = e.value"))
                    + &press("ship(«shared)")),
            ),
        ),
        (
            "shown everyone's",
            page("P", &input("menu", &quiet("blur", "BlurEvent"))),
        ),
        (
            "beside one shown a reader's",
            page(
                "P",
                &(input("me", "") + &input("menu", &quiet("blur", "BlurEvent"))),
            ),
        ),
        (
            "a key",
            page("P", &input("me", &on("keydown", "KeyEvent", "ship(e.key)"))),
        ),
        (
            "a box, whose value is not that it is checked",
            page(
                "P",
                &format!(
                    "<input type=\"checkbox\" aria-label=\"n\" checked={{me == \"x\"}} {} />",
                    quiet("change", "ChangeEvent")
                ),
            ),
        ),
        (
            "a press around it",
            page(
                "P",
                &format!(
                    "<button type=\"button\" {}>\"go\"</button>{}",
                    on("press", "PressEvent", "ship(\"{e.x}\")"),
                    input("me", "")
                ),
            ),
        ),
    ]);
}

/// `on:blur={save}` is `on:blur={e => save(e)}` (ADR-0199).
#[test]
fn a_function_named_as_a_handler_is_the_call_it_stands_for() {
    let save = "fn save(e: BlurEvent) -> () !{ log<Public> } {\n    ship(e.value)\n}\n\n";
    let left = "fn left(e: BlurEvent) -> () !{ log<Public> } {\n    ship(\"left\")\n}\n\n";
    // No row: what its body lets reach the log.
    let bare = "fn bare(e: BlurEvent) {\n    ship(\"left\")\n}\n\n";
    let bare_saves = "fn bare(e: BlurEvent) {\n    ship(e.value)\n}\n\n";
    let input =
        |value: &str, on: &str| format!("<input aria-label=\"n\" {value} on:blur={{{on}}} />");
    let of = |f: &str, markup: &str| f.to_string() + &page("P", markup);
    judge(&[
        (
            "given what it shows",
            of(save, &input("value={«me}", "save")),
        ),
        (
            "by a function with no row",
            of(bare_saves, &input("value={«me}", "bare")),
        ),
        (
            "in a block",
            of(
                left,
                &format!(
                    "{{#if me == \"x\"}}{}{{/if}}",
                    input("value={menu}", "«left")
                ),
            ),
        ),
        (
            "where it is not disabled",
            of(left, &input("value={menu} disabled={me == \"x\"}", "«left")),
        ),
        (
            "given what a view in it shows",
            view("Opts()", "<option value={shared}>\"a\"</option>")
                + "fn save(e: ChangeEvent) -> () !{ log<Public> } {\n    ship(e.value)\n}\n\n"
                + &page(
                    "P",
                    &(press("shared = me")
                        + "<select aria-label=\"n\" on:change={«save}><Opts /></select>"),
                ),
        ),
        ("given everyone's", of(save, &input("value={menu}", "save"))),
        (
            "that logs none of it",
            of(bare, &input("value={me}", "bare")),
        ),
        (
            "beside a block",
            of(
                left,
                &format!(
                    "{{#if me == \"x\"}}<p>\"a\"</p>{{/if}}{}",
                    input("value={menu}", "left")
                ),
            ),
        ),
    ]);
}

/// The module's signal a view provides is its own (ADR-0144).
#[test]
fn a_signal_a_view_provides_is_its_own() {
    let own = |sig: &str, markup: &str| {
        view(
            sig,
            &format!("provide shared = \"a\"\n    <div>{markup}</div>"),
        )
    };
    let logs = press("ship(«shared)");
    let quiet = press("ship(shared)");
    let takes = press("shared = me");
    let alone = |own: &str, markup: &str| {
        let held = format!(
            "let me = query Me(context.current_user())\n    {own}<div>{}{markup}</div>",
            press("shared = me")
        );
        view("Alone()", &held).replace("log<Private> }", "log<Private>, session.read }")
    };
    judge(&[
        (
            "a page puts its own in the page's",
            own("Panel()", &quiet) + &page("P", &format!("{takes}<Panel />")),
        ),
        (
            "and what the panel shows reads the panel's",
            view("Bar()", &quiet)
                + &own("Panel()", "<Bar />")
                + &page("P", &format!("{takes}<Panel />")),
        ),
        (
            "unless the page shows it too",
            view("Bar()", &logs)
                + &own("Panel()", "<Bar />")
                + &page("P", &format!("{takes}<Panel /><Bar />")),
        ),
        (
            "a panel puts a prop in its own",
            own("Panel(x: String)", &(press("shared = x") + &logs))
                + &page("P", "<Panel x={me} />"),
        ),
        (
            "for a view in it",
            view("Bar()", &logs)
                + &own("Panel(x: String)", &(press("shared = x") + "<Bar />"))
                + &page("P", "<Panel x={me} />"),
        ),
        (
            "and the page's is not that",
            own("Panel(x: String)", &press("shared = x"))
                + &page("P", &format!("<Panel x={{me}} />{quiet}")),
        ),
        (
            "nor another panel's",
            own("Panel(x: String)", &press("shared = x"))
                + &own("Second()", &quiet)
                + &page("P", "<Panel x={me} /><Second />"),
        ),
        (
            "a view no page shows",
            view("Pick(x: String)", &press("shared = x"))
                + &view("Unused(y: String)", &format!("<Pick x={{y}} />{quiet}"))
                + &page("P", "<Pick x={me} />"),
        ),
        (
            "what one does, with its own",
            alone("provide shared = \"a\"\n    ", "<Bar />")
                + &view("Bar()", &quiet)
                + &page("P", "<Bar />"),
        ),
        (
            "and what it reads of it",
            alone("", &logs) + &page("P", &quiet),
        ),
    ]);
}

/// A signal the device keeps, a command, and a page that shows `markup`.
fn device(markup: &str) -> String {
    "signal kept: Bool = false\n    storage  device \"t-kept\"\n    privacy  Device\n    \
     conflict last_write_wins\n\n\
     signal word: String = \"a\"\n    storage  device \"t-word\"\n    privacy  Device\n    \
     conflict last_write_wins\n\n\
     signal copied: Bool\n\n\
     command place(x: Bool) -> Result<Int, String> !{}\n    requires Anyone\n    \
     idempotent_by domain.InteractionId\n{\n    Ok(1)\n}\n\n"
        .to_string()
        + &page("P", markup).replace(
            "    provide other",
            "    provide copied = false\n    provide other",
        )
}

#[test]
fn what_the_device_keeps_is_not_sent_by_way_of_another_view() {
    let send = |x: &str| {
        press(&format!(
            "match {x} {{ Ok(_) => {{ other = \"c\" }}, Err(_) => {{ other = \"d\" }} }}"
        ))
    };
    // Its own signal, so that none of the page's brings the device's in.
    let sends = view(
        "Send()",
        &format!(
            "signal mine: String = \"a\"\n    <p>{{mine}}</p>{}",
            send("«place(true)").replace("other", "mine")
        ),
    );
    let quiet = view("Send()", &send("place(true)"));
    let sends_copied = view("Send()", &send("place(«copied)"));
    let copies = press("copied = kept");
    let pick = |sent: &str| {
        format!(
            "<select aria-label=\"n\" on:change={{(e: ChangeEvent) => {{ match place({sent}) {{ \
             Ok(_) => {{ other = \"c\" }}, Err(_) => {{ other = \"d\" }} }} }}}}><Opts /></select>"
        )
    };
    let sends_chosen = |shown: &str| {
        "command chose(e: ChangeEvent) -> () !{ log<Private> }\n    requires Anyone\n    \
         idempotent_by domain.InteractionId\n{\n    keep(\"a\")\n}\n\n"
            .to_string()
            + &view(
                "Opts()",
                &format!("<option value={{{shown}}}>\"a\"</option>"),
            )
            + &view(
                "Pick()",
                "<select aria-label=\"n\" on:change={«chose}><Opts /></select>",
            )
    };
    let named = |handler: &str, shown: &str| {
        "command put(e: BlurEvent) -> () !{ log<Private> }\n    requires Anyone\n    \
         idempotent_by domain.InteractionId\n{\n    keep(\"a\")\n}\n\n\
         fn local(e: BlurEvent) -> () !{} {\n    ()\n}\n\n"
            .to_string()
            + &device(&format!(
                "<input aria-label=\"n\" {shown} on:blur={{{handler}}} />"
            ))
    };
    judged(
        &[
            (
                "sent where a block asks",
                device(&format!("{{#if kept}}{}{{/if}}", send("«place(true)"))),
            ),
            (
                "by a view shown there",
                sends + &device("{#if kept}<Send />{/if}"),
            ),
            (
                "through a signal",
                device(&(copies.clone() + &send("place(«copied)"))),
            ),
            (
                "through a signal, by a view",
                sends_copied.clone() + &device(&(copies.clone() + "<Send />")),
            ),
            (
                "an option a view shows of one",
                view("Opts()", "<option value={word}>\"a\"</option>")
                    + &device(&pick("«e.value == \"x\"")),
            ),
            (
                "an option a view shows of a signal",
                view("Opts()", "<option value={shared}>\"a\"</option>")
                    + &view("Pick()", &pick("«e.value == \"x\""))
                    + &device(&(press("shared = word") + "<Pick />")),
            ),
            // Nothing else brings the device's into `Pick`: not a signal that
            // the command's answer decides.
            (
                "what an option is called by a view",
                sends_chosen("menu").replace(
                    "<option value={menu}>\"a\"</option>",
                    "<option><Said /></option>",
                ) + &view("Said()", "<b>{word}</b>")
                    + &device("<Pick />"),
            ),
            (
                "an option a view shows of one, to a command named",
                sends_chosen("word") + &device("<Pick />"),
            ),
            (
                "an option a view shows of a signal, to a command named",
                sends_chosen("shared") + &device(&(press("shared = word") + "<Pick />")),
            ),
            ("a command named, given one", named("«put", "value={word}")),
            (
                "a command named where one asks",
                named("«put", "value={menu} disabled={kept}"),
            ),
            (
                "a command named, given another",
                named("put", "value={menu}"),
            ),
            (
                "a function named, given one",
                named("local", "value={word}"),
            ),
            (
                "a signal nothing copied into",
                view("Send()", &send("place(copied)")) + &device("<Send />"),
            ),
            (
                "a block of another signal",
                quiet
                    + &device("{#if copied}<Send />{/if}<p>{if kept { \"a\" } else { \"b\" }}</p>"),
            ),
        ],
        "PW6801",
        "this device",
    );
    // A form sends its controls' values, whoever wrote the form.
    let named = |value: &str| format!("<input name=\"z\" aria-label=\"n\" {value} />");
    let form = |held: &str| format!("<form id=\"f\" method=\"get\" action=\"/P\">{held}</form>");
    judged(
        &[
            (
                "a view in a form",
                view("Field()", &named("«value={word}")) + &device(&form("<Field />")),
            ),
            (
                "a view in a view in a form",
                view("Field()", &named("«value={word}"))
                    + &view("Between()", "<Field />")
                    + &device(&form("<Between />")),
            ),
            (
                "a control that names the form",
                device(&(form("") + &named("form=\"f\" «value={word}"))),
            ),
            (
                "a view beside a form",
                view("Field()", &named("value={word}")) + &device(&(form("") + "<Field />")),
            ),
        ],
        "PW6803",
        "this device",
    );
    // What is a reader's own is not kept past their session.
    judged(
        &[
            (
                "a prop",
                view("Keep(x: String)", &press("word = «x")) + &device("<Keep x={me} />"),
            ),
            (
                "a public prop",
                view("Keep(x: String)", &press("word = x")) + &device("<Keep x={menu} />"),
            ),
            (
                "a signal",
                device(&(press("shared = me") + &press("word = «shared"))),
            ),
        ],
        "PW6804",
        "User<UserId>",
    );
}

#[test]
fn a_view_is_told_every_use_of_it_and_who_uses_it() {
    let related = |src: String| -> Vec<(String, Vec<String>)> {
        told(&src)
            .into_iter()
            .filter(|d| d.code == "PW5006")
            .map(|d| (d.message, d.related.into_iter().map(|r| r.label).collect()))
            .collect()
    };
    let row = view("Row(x: String)", &press("ship(x)"));
    let said = related(row + &page("P", "<Row x={me} />") + &page("Q", "<Row x={team} />"));
    assert_eq!(said.len(), 1, "{said:#?}");
    let (message, why) = &said[0];
    for whose in ["User<UserId>", "Organization<OrganizationId>"] {
        assert!(message.contains(whose), "{said:#?}");
    }
    assert_eq!(why[0], "`P` gives `x` a User<UserId> value");

    let bar = view("Bar()", &press("ship(\"pressed\")"));
    let shown = |by: &str| format!("{{#if {by} == \"x\"}}<Bar />{{/if}}");
    let said = related(bar + &page("P", &shown("me")) + &page("Q", &shown("team")));
    assert_eq!(said.len(), 1, "{said:#?}");
    let (message, why) = &said[0];
    for whose in ["User<UserId>", "Organization<OrganizationId>"] {
        assert!(message.contains(whose), "{said:#?}");
    }
    assert_eq!(
        why[0],
        "`P` shows this only where a User<UserId> value says so"
    );

    // Whoever gave it first, not the view that passed it on.
    let passes = view("Between(y: String)", "<Row x={y} />");
    let row = view("Row(x: String)", &press("ship(x)"));
    let said = related(row + &passes + &page("P", "<Between y={me} />"));
    assert_eq!(
        said[0].1[0],
        "`P`, by way of `Between`, gives `x` a User<UserId> value"
    );
    let bar = view("Bar()", &press("ship(\"pressed\")"));
    let said = related(
        bar + &view("Between()", "<Bar />") + &page("P", &shown("me").replace("Bar", "Between")),
    );
    assert_eq!(
        said[0].1[0],
        "`P`, by way of `Between`, shows this only where a User<UserId> value says so"
    );
    let said = related(page("P", &(press("shared = me") + &press("ship(shared)"))));
    assert_eq!(said[0].1[0], "`P` gives `shared` a User<UserId> value");

    // What raises the event is in a view, which the page gives what decides it.
    let button = "{#if x == \"x\"}<button type=\"submit\">\"go\"</button>{/if}";
    let said = related(
        view("Go(x: String)", button)
            + &page(
                "P",
                "<form on:submit|prevent={() => { ship(\"k\") }}><Go x={me} /></form>",
            ),
    );
    assert_eq!(
        said[0].1[0],
        "`P`, by way of `Go`, shows what raises this event only where a User<UserId> value says so"
    );

    // Shown by both, by each for its own reason: the device's is the page's.
    let sends =
        press("match place(true) { Ok(_) => { other = \"c\" }, Err(_) => { other = \"d\" } }");
    let found = told(
        &(view("Send()", &sends)
            + &view("Second()", "{#if other == \"x\"}<Send />{/if}")
            + &device("{#if me == \"x\"}<Second />{/if}{#if kept}<Send />{/if}")),
    );
    let refused: Vec<_> = found.iter().filter(|d| d.code == "PW6801").collect();
    assert_eq!(refused.len(), 1, "{found:#?}");
    assert!(
        refused[0].related[0]
            .label
            .starts_with("`P` shows this only"),
        "{found:#?}"
    );

    // A page's own value is its own to say.
    let said = related(page("P", &press("ship(me)")));
    assert_eq!(said[0].1[0], "`me` becomes User<UserId> here");
}

/// An event reaches a form from a control in it, so that it did says that one
/// was there and could be used.
#[test]
fn a_handler_is_told_what_decided_that_its_event_could_be_raised() {
    let own = |shown: &str| format!("{{#if me == \"x\"}}{shown}{{/if}}");
    let on = |event: &str, log: &str, held: &str| {
        format!("<form on:{event}={{() => {{ {log}; other = \"c\" }}}}>{held}</form>")
    };
    let button = "<button type=\"submit\">\"go\"</button>";
    let input = "<input aria-label=\"n\" />";
    let (told, quiet) = ("«ship(\"k\")", "ship(\"k\")");
    let sent = |log: &str, held: &str| on("submit|prevent", log, held);
    let changed = |log: &str, held: &str| on("change", log, held);
    let keyed = |log: &str, held: &str| on("keydown", log, held);
    let box_ = |attrs: &str| format!("<input aria-label=\"n\" {attrs} />");
    let two = "<option value=\"a\">\"a\"</option><option value=\"b\">\"b\"</option>";
    let select = |held: &str| format!("<select aria-label=\"n\">{held}</select>");
    let of = |markup: String| page("P", &markup);
    judge(&[
        (
            "an input, and a button that is disabled by it",
            of(sent(
                told,
                &(input.to_string() + &button.replace("<button", "<button disabled={me == \"x\"}")),
            )),
        ),
        (
            "a button in what everyone's may hide",
            of(sent(
                told,
                &format!(
                    "{}<div hidden={{menu == \"x\"}}>{button}</div>",
                    own(button)
                ),
            )),
        ),
        (
            "an input that must be filled in",
            of(changed(quiet, &(own(input) + &box_("required")))),
        ),
        (
            "a view of a view that is declared last",
            view("Around(y: String)", "{#if y == \"x\"}<Go />{/if}")
                + &of(sent(told, "<Around y={me} />"))
                + &view("Go()", button),
        ),
        (
            "a view shown by it, whose button always is",
            view("Go(x: String)", &button.replace("\"go\"", "{x}"))
                + &of(sent(told, &own("<Go x={menu} />"))),
        ),
        (
            "a dialog's form, and a button in none",
            of(format!(
                "<dialog aria-label=\"n\" open on:close={{() => {{ {told} }}}}>{button}\
                 <form method=\"dialog\">{}</form></dialog>",
                own(button)
            )),
        ),
        // What submits a form is its button, or Enter in an input of one that
        // has none.
        ("a form whose button is", of(sent(told, &own(button)))),
        ("and has another", of(sent(quiet, &(own(button) + button)))),
        (
            "one that is disabled by it",
            of(sent(
                told,
                &button.replace("<button", "<button disabled={me == \"x\"}"),
            )),
        ),
        (
            "one that is disabled by everyone's",
            of(sent(
                quiet,
                &button.replace("<button", "<button disabled={menu == \"x\"}"),
            )),
        ),
        (
            "one that is disabled by everyone's, beside its own",
            of(sent(
                told,
                &(button.replace("<button", "<button disabled={menu == \"x\"}") + &own(button)),
            )),
        ),
        ("no button, and an input", of(sent(told, &own(input)))),
        (
            "an input, and a button",
            of(sent(quiet, &(own(input) + button))),
        ),
        (
            "a button that sends nothing",
            of(sent(
                quiet,
                &(own("<button type=\"button\">\"go\"</button>")
                    + &button.replace("<button", "<button disabled={menu == \"x\"}")),
            )),
        ),
        (
            "a button of another form",
            of(sent(
                told,
                &(own(button) + &button.replace("<button", "<button form=\"g\"")),
            ) + "<form id=\"g\"><p>\"g\"</p></form>"),
        ),
        (
            "a button outside that names it",
            of(
                sent(told, "<p>\"a\"</p>").replace("<form", "<form id=\"f\"")
                    + &button.replace("<button", "<button form=\"f\" disabled={me == \"x\"}"),
            ),
        ),
        (
            "a button outside that names another",
            of(sent(quiet, button).replace("<form", "<form id=\"f\"")
                + "<form id=\"g\"><p>\"g\"</p></form>"
                + &button.replace("<button", "<button form=\"g\" disabled={me == \"x\"}")),
        ),
        // What changes in one is a control that can be.
        ("an input that changes", of(changed(told, &own(input)))),
        ("and another", of(changed(quiet, &(own(input) + input)))),
        (
            "and one that cannot be",
            of(changed(told, &(own(input) + &box_("readonly")))),
        ),
        (
            "and a box that is set already",
            of(changed(
                told,
                &(own(input) + &box_("type=\"radio\" value=\"v\" checked")),
            )),
        ),
        (
            "and a select of one",
            of(changed(
                told,
                &(own(input) + &select("<option value=\"a\">\"a\"</option>")),
            )),
        ),
        (
            "and a select of two",
            of(changed(quiet, &(own(input) + &select(two)))),
        ),
        (
            "a select of its own",
            of(changed(
                told,
                &select(&own("<option value=\"a\">\"a\"</option>")),
            )),
        ),
        (
            "read only by it",
            of(changed(told, &box_("readonly={me == \"x\"}"))),
        ),
        ("of a type it says", of(changed(told, &box_("type={me}")))),
        (
            "as long as it says",
            of(changed(told, &box_("maxlength={me}"))),
        ),
        (
            "a text it shows",
            of(changed(quiet, &(own("<p>\"a\"</p>") + input))),
        ),
        // A key is pressed where the focus is.
        (
            "a link that has the focus",
            of(keyed(told, &own("<a href=\"/P\">\"a\"</a>"))),
        ),
        (
            "and an input that may",
            of(keyed(
                quiet,
                &(own(input) + &box_("readonly={me == \"x\"}")),
            )),
        ),
        (
            "and a select whatever it offers",
            of(keyed(
                quiet,
                &format!(
                    "{{#if menu == \"x\"}}{}{{/if}}",
                    select(&own("<option value=\"a\">\"a\"</option>"))
                ),
            )),
        ),
        // Views and layouts show their own.
        (
            "a view's button",
            view(
                "Go(x: String)",
                &format!("{{#if x == \"x\"}}{button}{{/if}}"),
            ) + &of(sent(told, "<Go x={me} />")),
        ),
        (
            "a view's view's",
            view(
                "Go(x: String)",
                &format!("{{#if x == \"x\"}}{button}{{/if}}"),
            ) + &view("Around(y: String)", "<div><Go x={y} /></div>")
                + &of(sent(told, "<Around y={me} />")),
        ),
        (
            "a view that always has one",
            view("Go(x: String)", &button.replace("\"go\"", "{x}"))
                + &view("Around(y: String)", "<div><Go x={y} /></div>")
                + &of(sent(quiet, &(own(button) + "<Around y={me} />"))),
        ),
        (
            "a view with none",
            view("Say(x: String)", "<p>{x}</p>")
                + &of(sent(quiet, &(own("<Say x={me} />") + button))),
        ),
    ]);
}

/// A layout's form holds what each of its pages shows, and one at a time.
#[test]
fn a_layout_is_told_what_its_pages_show_in_it() {
    let laid = |attrs: &str, pages: &[&str]| {
        let mut out = format!(
            "user layout Shell !{{ log<Public>, session.read }} {{\n    \
             signal mine: String = \"a\"\n    let me = query Me(context.current_user())\n    \
             view {{ <main><p>{{mine}}</p>{attrs}</main> }}\n}}\n\n"
        );
        for (i, markup) in pages.iter().enumerate() {
            let page = page(&format!("P{i}"), markup);
            let route = format!("    route \"/P{i}\"\n");
            out += &page
                .replace(&route, &format!("{route}    layout Shell\n"))
                .replace("<main>", "<div>")
                .replace("</main>", "</div>");
        }
        out
    };
    let form = |on: &str| format!("<form {on}><slot /></form>");
    let sent = |log: &str| {
        form(&format!(
            "on:submit|prevent={{() => {{ {log}; mine = \"c\" }}}}"
        ))
    };
    let kept = |log: &str| {
        form(&format!(
            "on:change={{(e: ChangeEvent) => {{ {log}; mine = \"c\" }}}}"
        ))
    };
    let button = "<button type=\"submit\">\"go\"</button>";
    let own = &format!("{{#if me == \"x\"}}{button}{{/if}}");
    let (told, quiet) = ("«ship(\"k\")", "ship(\"k\")");
    let (its, any) = (press("«ship(\"k\")"), press("ship(\"k\")"));
    let shows = |value: &str| format!("<input aria-label=\"n\" value={{{value}}} />");
    judge(&[
        ("a page's button", laid(&sent(told), &[own])),
        ("one of two pages'", laid(&sent(told), &[button, own])),
        (
            "each page's own",
            laid(&sent(quiet), &[button, &(own.clone() + button)]),
        ),
        (
            "a value one page shows",
            laid(&kept("ship(«e.value)"), &[&shows("menu"), &shows("me")]),
        ),
        (
            "a value none shows",
            laid(&kept("ship(e.value)"), &[&shows("menu")]) + &page("Q", &shows("me")),
        ),
        (
            "a page in what a layout hides",
            laid("<div hidden={me == \"x\"}><slot /></div>", &[&its]),
        ),
        (
            "a page in what a layout opens",
            laid(
                "<details open={me == \"x\"}><summary>\"s\"</summary><slot /></details>",
                &[&its],
            ),
        ),
        (
            "a page beside it",
            laid(
                "<p hidden={me == \"x\"}>\"a\"</p><div><slot /></div>",
                &[&any],
            ),
        ),
        (
            "a page of no such layout",
            laid(
                "<div hidden={me == \"x\"}><slot /></div>",
                &["<p>\"a\"</p>"],
            ) + &page("Q", &any),
        ),
    ]);
}

/// What an event hands back is one of the values its control was shown, and
/// which of them it may be is told too.
#[test]
fn a_value_handed_back_tells_which_values_there_were() {
    let own = |shown: &str| format!("{{#if me == \"x\"}}{shown}{{/if}}");
    let on = |event: &str, of: &str, log: &str| {
        format!("on:{event}={{(e: {of}) => {{ {log}; other = \"c\" }}}}")
    };
    let (told, quiet) = ("ship(«e.value)", "ship(e.value)");
    let chosen = |log: &str, held: &str| {
        let on = on("change", "ChangeEvent", log);
        page(
            "P",
            &format!("<select aria-label=\"n\" {on}>{held}</select>"),
        )
    };
    let a = "<option value=\"a\">\"a\"</option>";
    let b = "<option value=\"b\">\"b\"</option>";
    let closed = |log: &str, attrs: &str, held: &str| {
        let on = on("close", "CloseEvent", log);
        page(
            "P",
            &format!(
                "<dialog aria-label=\"n\" open {on}><form method=\"dialog\">{held}</form></dialog>\
                 {attrs}"
            ),
        )
    };
    let save = "<button value=\"save\">\"save\"</button>";
    let (opt, dis) = ("<option", "<option disabled={me == \"x\"}");
    judge(&[
        (
            "an option called by a view, by one in it",
            view("Inner()", "<b>{shared}</b>")
                + &view("Outer()", "<i><Inner /></i>")
                + &chosen(told, "<option><Outer /></option>")
                    .replace("provide shared = \"a\"", "provide shared = me"),
        ),
        (
            "where a press on it was",
            page(
                "P",
                &format!(
                    "<button type=\"button\" value={{me}} {}>\"go\"</button>",
                    on("press", "PressEvent", "ship(\"{e.x}\")")
                ),
            ),
        ),
        (
            "an option of its own",
            chosen(told, &(a.to_string() + b + &own(b))),
        ),
        (
            "each of a list",
            chosen(
                told,
                &(a.to_string() + "{#each [me] as m (m)}<option value=\"c\">{m}</option>{/each}"),
            ),
        ),
        (
            "one it disables",
            chosen(told, &(a.to_string() + &b.replace(opt, dis))),
        ),
        (
            "a group it disables",
            chosen(
                told,
                &format!("{a}<optgroup label=\"g\" disabled={{me == \"x\"}}>{b}</optgroup>"),
            ),
        ),
        (
            "a view's option",
            view("Opt(x: String)", "<option value={x}>\"c\"</option>")
                + &chosen(told, &(a.to_string() + "<Opt x={me} />")),
        ),
        (
            "what an option that states one is called",
            chosen(quiet, &format!("{a}<option value=\"b\">{{me}}</option>")),
        ),
        (
            "one it suggests",
            page(
                "P",
                &format!(
                    "<input aria-label=\"n\" list=\"l\" {} /><datalist id=\"l\">\
                     <option value={{me}}>\"a\"</option></datalist>",
                    on("change", "ChangeEvent", told)
                ),
            ),
        ),
        (
            "one another list suggests",
            page(
                "P",
                &format!(
                    "<input aria-label=\"n\" list=\"l\" {} /><datalist id=\"l\">{a}</datalist>\
                     <datalist id=\"m\"><option value={{me}}>\"a\"</option></datalist>",
                    on("change", "ChangeEvent", quiet)
                ),
            ),
        ),
        (
            "a button it leaves",
            page(
                "P",
                &format!(
                    "<button type=\"button\" value={{me}} {}>\"go\"</button>",
                    on("blur", "BlurEvent", told)
                ),
            ),
        ),
        (
            "what closed a dialog",
            closed(told, "", &(save.to_string() + &own(save))),
        ),
        (
            "a dialog's text",
            closed(quiet, "", &format!("<p>{{me}}</p>{save}")),
        ),
        (
            "an input in one",
            closed(
                quiet,
                "",
                &format!("<input aria-label=\"n\" value={{me}} />{save}"),
            ),
        ),
        ("a button of no dialog", closed(quiet, &own(save), save)),
    ]);
    // Escape closes a modal dialog whatever it shows (ADR-0141). `shared` is
    // the reader's own, and a browser may ask it.
    let dialog = |log: &str, attr: &str, block: &str| {
        let on = format!("on:close={{() => {{ {log}; open = false }}}}");
        let markup = format!(
            "{}{block}<dialog aria-label=\"n\" {attr} {on}><form method=\"dialog\">\
             <button value=\"save\" disabled={{shared == \"x\"}}>\"save\"</button></form>\
             </dialog>{{/if}}",
            press("open = true")
        );
        page_giving("P", "me", &markup).replace(
            "    provide shared",
            "    signal open: Bool = false\n    provide shared",
        )
    };
    judge(&[
        ("a modal dialog", dialog("ship(\"k\")", "", "{#if open}")),
        (
            "one that is none",
            dialog("«ship(\"k\")", "open", "{#if menu == \"x\"}"),
        ),
    ]);
}

/// The one child that a switch around it leaves on.
#[test]
fn a_legend_and_a_summary_are_not_switched_off() {
    let (its, any) = (press("«ship(\"k\")"), press("ship(\"k\")"));
    let fieldset = |held: &str| {
        page(
            "P",
            &format!("<fieldset disabled={{me == \"x\"}}>{held}</fieldset>"),
        )
    };
    let details = |on: &str, held: &str| {
        page(
            "P",
            &format!("<details open={{me == \"x\"}} {on}>{held}</details>"),
        )
    };
    judge(&[
        (
            "a fieldset's legend",
            fieldset(&format!("<legend>\"l\"{any}</legend>{its}")),
        ),
        (
            "its second",
            fieldset(&format!("<legend>\"l\"</legend><legend>{its}</legend>")),
        ),
        (
            "one it may not be the first",
            fieldset(&format!(
                "{{#if menu == \"x\"}}<legend>\"l\"</legend>{{/if}}<legend>{its}</legend>"
            )),
        ),
        (
            "a details' summary",
            details(
                "",
                &format!("<summary on:press={{() => {{ ship(\"k\") }}}}>\"s\"</summary>{its}"),
            ),
        ),
        (
            "the details itself",
            details(
                "on:press={() => { ship(\"k\") }}",
                "<summary>\"s\"</summary><p>\"b\"</p>",
            ),
        ),
    ]);
}
