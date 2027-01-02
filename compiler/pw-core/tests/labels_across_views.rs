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

/// A layout that holds `attrs`, and a page in it for each of `pages`.
fn laid(attrs: &str, pages: &[&str]) -> String {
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
                "<form on:press={() => { shared = x }}><p>\"b\"</p></form>",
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
            "where one failed, whatever it says",
            page(
                "P",
                &format!(
                    "<stream query={{Late(context.current_user())}}><placeholder><p>\"a\"</p>\
                     </placeholder><ready as={{m}}><p>{{m}}</p></ready><failed>{logs}\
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
            "in details it lets nobody open",
            page(
                "P",
                &format!("<details><summary inert={{me == \"x\"}}>\"a\"</summary>{logs}</details>"),
            ),
        ),
        (
            "in details that anyone opens",
            page(
                "P",
                &format!("<details open={{me == \"x\"}}><summary>\"a\"</summary>{quiet}</details>"),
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
    let shut = "command say(x: String) -> Result<Int, String> !{}\n    requires Anyone\n    \
         idempotent_by domain.InteractionId\n{\n    Ok(1)\n}\n\n"
        .to_string()
        + &view(
            "Shut()",
            "signal mine: String = \"a\"\n    <p>{mine}</p>\
             <dialog id=\"d\" aria-label=\"n\" open on:close={(e: CloseEvent) => { \
             match say(«e.value) { Ok(_) => { mine = \"c\" }, Err(_) => { mine = \"d\" } } }}>\
             <p>\"a\"</p></dialog>",
        );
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
                "by a button that closes a view's dialog",
                shut + &device(
                    "<Shut /><button type=\"button\" commandfor={menu} command=\"close\" \
                     value={word}>\"c\"</button>",
                ),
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
    let select = |held: &str| format!("<select name=\"z\" aria-label=\"n\">{held}</select>");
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
            (
                "what an option says",
                view("Pick()", &select("<option>{«word}</option>")) + &device(&form("<Pick />")),
            ),
            (
                "what part of an option says",
                view("Pick()", &select("<option>{#if kept}{«word}{/if}</option>"))
                    + &device(&form("<Pick />")),
            ),
            (
                "what an option of another value says",
                view("Pick()", &select("<option value=\"a\">{word}</option>"))
                    + &device(&form("<Pick />")),
            ),
            (
                "what a view in an option says",
                view("Said()", "<b>{«word}</b>")
                    + &view("Pick()", &select("<option><Said /></option>"))
                    + &device(&form("<Pick />")),
            ),
            (
                "what a view in a view in an option says",
                view("Said()", "<b>{«word}</b>")
                    + &view("Between()", "<Said />")
                    + &view("Pick()", &select("<option><Between /></option>"))
                    + &device(&form("<Pick />")),
            ),
            (
                "what a view in an option of another value says",
                view("Said()", "<b>{word}</b>")
                    + &view("Pick()", &select("<option value=\"a\"><Said /></option>"))
                    + &device(&form("<Pick />")),
            ),
            (
                "what a list suggests",
                device(&form(
                    "<input aria-label=\"n\" list=\"l\" /><datalist id=\"l\"><option>{word}</option></datalist>",
                )),
            ),
            (
                "what a view in what a list suggests says",
                view("Said()", "<b>{word}</b>")
                    + &device(&form(
                        "<input aria-label=\"n\" list=\"l\" /><datalist id=\"l\"><option><Said /></option></datalist>",
                    )),
            ),
            (
                "what a view in an option of a choice that names the form says",
                view("Said()", "<b>{«word}</b>")
                    + &device(
                        &(form("")
                            + &select("<option><Said /></option>")
                                .replace("<select ", "<select form=\"f\" ")),
                    ),
            ),
            (
                "what a view in a form says, and in an option in none",
                view("Said()", "<b>{word}</b>")
                    + &device(&(form("<Said />") + &select("<option><Said /></option>"))),
            ),
            (
                "what an option in no form says",
                view("Pick()", &select("<option>{word}</option>")) + &device("<Pick />"),
            ),
            (
                "what a list in a form says",
                device(&form("<ul><li>{word}</li></ul>")),
            ),
        ],
        "PW6803",
        "this device",
    );
    // What is a reader's own is not kept past their session.
    judged(
        &[
            (
                "a prop, told where the page gives it",
                view("Keep(x: String)", &press("word = x")) + &device("<Keep x={«me} />"),
            ),
            (
                "a public prop",
                view("Keep(x: String)", &press("word = x")) + &device("<Keep x={menu} />"),
            ),
            (
                "a prop, of two uses",
                view("Keep(x: String)", &press("word = x"))
                    + &device("<Keep x={menu} /><Keep x={«me} />"),
            ),
            (
                "a prop that a view passes on",
                view("Keep(x: String)", &press("word = x"))
                    + &view("Pass(x: String)", "<Keep x={x} />")
                    + &device("<Pass x={«me} />"),
            ),
            (
                "a prop that a view passes to itself",
                view(
                    "Keep(x: String)",
                    &format!(
                        "{{#if x == \"y\"}}<Keep x={{x}} />{{/if}}{}",
                        press("word = x")
                    ),
                ) + &device("<Keep x={«me} />"),
            ),
            (
                "a signal that another view put its prop in",
                view("Put(x: String)", &press("shared = x"))
                    + &view("Keep()", &press("word = «shared"))
                    + &device("<Put x={me} /><Keep />"),
            ),
            (
                "a prop and a signal at once",
                view(
                    "Keep(x: String)",
                    &(press("shared = x") + &press("word = «shared") + &press("word = x")),
                ) + &device("<Keep x={«me} />"),
            ),
            (
                "what is chosen where the page shows the view",
                view(
                    "Keep()",
                    &press("let mut a = \"a\"\n        a = \"b\"\n        word = «a"),
                ) + &device("{#if me == \"x\"}<Keep />{/if}"),
            ),
            (
                "the same, beside a prop",
                view(
                    "Keep(x: String)",
                    &(press("let mut a = \"a\"\n        a = \"b\"\n        word = «a")
                        + &press("word = x")),
                ) + &device("{#if me == \"x\"}<Keep x={«me} />{/if}"),
            ),
            (
                "what a view was shown, by its event",
                view(
                    "Keep(x: String)",
                    "<input aria-label=\"n\" value={x} on:blur={e => { word = e.value }} />",
                ) + &device("<Keep x={«me} />"),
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
    let tick = "<input type=\"checkbox\" aria-label=\"n\" />";
    // Beside what the layout has for some.
    let tab = |log: &str, slot: &str| {
        format!(
            "<form on:change={{() => {{ {log}; mine = \"c\" }}}}><section hidden={{mine == \"c\"}}>\
             {slot}{{#if me == \"x\"}}{tick}{{/if}}</section></form>"
        )
    };
    judge(&[
        ("a page's button", laid(&sent(told), &[own])),
        ("one of two pages'", laid(&sent(told), &[button, own])),
        (
            "each page's own",
            laid(&sent(quiet), &[button, &(own.clone() + button)]),
        ),
        (
            "a page's key, in a button that is not seen",
            laid(
                &sent(told).replace("<slot />", "<button hidden><slot /></button>"),
                &["<b>\"s\"</b>{#if me == \"x\"}<u accesskey=\"s\">\"s\"</u>{/if}"],
            ),
        ),
        (
            "a page's key for all, there",
            laid(
                &sent(quiet).replace("<slot />", "<button hidden><slot /></button>"),
                &["<b>{me}</b><u accesskey=\"s\">\"s\"</u>"],
            ),
        ),
        (
            "a page's key for all, and another's for some",
            laid(
                &sent(told).replace("<slot />", "<button hidden><slot /></button>"),
                &[
                    "<u accesskey=\"s\">\"s\"</u>",
                    "<b>\"s\"</b>{#if me == \"x\"}<u accesskey=\"s\">\"s\"</u>{/if}",
                ],
            ),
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
                "<details><summary hidden={me == \"x\"}>\"s\"</summary><slot /></details>",
                &[&its],
            ),
        ),
        (
            "a page in what anyone opens",
            laid(
                "<details open={me == \"x\"}><summary>\"s\"</summary><slot /></details>",
                &[&any],
            ),
        ),
        (
            "a page whose popover it opens",
            laid(
                "{#if me == \"x\"}<button type=\"button\" popovertarget={mine}>\"o\"</button>{/if}<slot />",
                &[&format!("<div id=\"m\" popover>{its}</div>")],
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
            "a page's box, in a tab of the layout's form",
            laid(&tab("ship(\"k\")", "<div><slot /></div>"), &[tick]),
        ),
        (
            "one in what stops its change there",
            laid(
                &tab(
                    "«ship(\"k\")",
                    "<label on:change|stop={() => { mine = \"b\" }}>\"a\"<slot /></label>",
                ),
                &[tick],
            ),
        ),
        (
            "one of only one page",
            laid(
                &tab("«ship(\"k\")", "<div><slot /></div>"),
                &[tick, "<p>\"a\"</p>"],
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
    let details = |on: &str, held: &str| page("P", &format!("<details {on}>{held}</details>"));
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
                "open={me == \"x\"}",
                &format!("<summary on:press={{() => {{ ship(\"k\") }}}}>\"s\"</summary>{any}"),
            ),
        ),
        (
            "one that opens nothing",
            details(
                "open={me == \"x\"}",
                &format!(
                    "<summary on:press={{() => {{ ship(\"k\") }}}} hidden>\"s\"</summary>{its}"
                ),
            ),
        ),
        (
            "the details itself",
            details(
                "open={me == \"x\"} on:press={() => { ship(\"k\") }}",
                "<summary>\"s\"</summary><p>\"b\"</p>",
            ),
        ),
    ]);
}

/// What HTML makes of a page is not what each attribute spells: a control is
/// taken to be there only where nothing says otherwise, and what is not known
/// tells. At `f2981e04a` each of these that is told was accepted (the review of
/// 2026-12-30).
#[test]
fn what_is_not_known_to_leave_a_control_as_it_was_tells() {
    let own = |shown: &str| format!("{{#if me == \"x\"}}{shown}{{/if}}");
    let on = |event: &str, attrs: &str, log: &str, held: &str| {
        format!("<form {attrs} on:{event}={{() => {{ {log}; other = \"c\" }}}}>{held}</form>")
    };
    let button = "<button type=\"submit\">\"go\"</button>";
    let input = "<input aria-label=\"n\" />";
    let field = |attrs: &str| format!("<input aria-label=\"n\" {attrs} />");
    let with = |attrs: &str| button.replace("<button", &format!("<button {attrs}"));
    let (told, quiet) = ("«ship(\"k\")", "ship(\"k\")");
    let sent = |log: &str, held: &str| on("submit|prevent", "id=\"f\"", log, held);
    let changed = |log: &str, held: &str| on("change", "", log, held);
    let keyed = |log: &str, held: &str| on("keydown", "", log, held);
    let pressed = |log: &str, held: &str| on("press", "", log, held);
    let gives = |event: &str, of: &str, log: &str| {
        format!("on:{event}={{(e: {of}) => {{ {log}; other = \"c\" }}}}")
    };
    let blurs = |log: &str| gives("blur", "BlurEvent", log);
    let press = |log: &str, attrs: &str| {
        format!(
            "<button type=\"button\" {attrs} on:press={{() => {{ {log}; other = \"c\" }}}}>\"p\"\
             </button>"
        )
    };
    let (value, plain) = ("ship(«e.value)", "ship(e.value)");
    let of = |markup: String| page("P", &markup);
    let mut cases: Vec<(&str, String)> = vec![
        // A name in either case is the same attribute.
        (
            "a value spelled Value",
            of(format!(
                "<input aria-label=\"n\" Value={{me}} {} />",
                blurs(value)
            )),
        ),
        (
            "everyone's, spelled so",
            of(format!(
                "<input aria-label=\"n\" Value={{menu}} {} />",
                blurs(plain)
            )),
        ),
        (
            "a button that is DISABLED",
            of(press(told, "DISABLED={me == \"x\"}")),
        ),
        (
            "a form in what is Hidden",
            of(format!(
                "<div Hidden={{me == \"x\"}}>{}</div>",
                press(told, "")
            )),
        ),
        (
            "a button of type Button",
            of(sent(
                told,
                &(with("").replace("submit", "Button") + &own(button)),
            )),
        ),
        (
            "and one of type Submit",
            of(sent(
                quiet,
                &(with("").replace("submit", "Submit") + &own(button)),
            )),
        ),
        (
            "one whose type is none, so that it submits",
            of(sent(told, &own(&with("").replace("submit", " button")))),
        ),
        // What an element's value is.
        (
            "an output's text",
            of(format!(
                "<output tabindex=\"0\" role=\"button\" {}>{{me}}</output>",
                blurs(value)
            )),
        ),
        (
            "everyone's output",
            of(format!(
                "<output tabindex=\"0\" role=\"button\" {}>{{menu}}</output>",
                blurs(plain)
            )),
        ),
        // Enter submits a form of one input, and not of two.
        (
            "an input, and another of its own",
            of(sent(told, &(input.to_string() + &own(input)))),
        ),
        (
            "a button that may be off, and an input of its own",
            of(sent(
                quiet,
                &(own(input) + &with("disabled={menu == \"x\"}")),
            )),
        ),
        // A form is submitted with each of its fields, or not at all.
        (
            "a field that it refuses",
            of(sent(
                told,
                &(field("required pattern={me} value=\"zz\"") + button),
            )),
        ),
        (
            "a field that may be left empty",
            of(sent(quiet, &(field("pattern={me} value=\"zz\"") + button))),
        ),
        (
            "a form that says whether it refuses one",
            of(on(
                "submit|prevent",
                "novalidate={me == \"x\"}",
                told,
                &(field("pattern=\"q\" value=\"zz\"") + button),
            )),
        ),
        (
            "one that refuses none",
            of(on(
                "submit|prevent",
                "novalidate",
                quiet,
                &(field("pattern={me}") + button),
            )),
        ),
        (
            "a choice that has no answer",
            of(sent(
                told,
                &(own(
                    "<select aria-label=\"n\" required><option value=\"\">\"a\"</option></select>",
                ) + button),
            )),
        ),
        (
            "a field to fill in",
            of(sent(
                quiet,
                &(own(&field("required maxlength=\"80\"")) + button),
            )),
        ),
        (
            "a number in a range",
            of(sent(
                quiet,
                &(own(&field("type=\"number\" min=\"1\" max=\"9\"")) + button),
            )),
        ),
        (
            "a number in none",
            of(sent(
                told,
                &(own(&field("type=\"number\" min=\"9\" max=\"1\"")) + button),
            )),
        ),
        (
            "a field to fill in that cannot be",
            of(sent(
                told,
                &format!("<div hidden>{}</div>{button}", own(&field("required"))),
            )),
        ),
        (
            "a view's, where it cannot be",
            view("Ask()", &field("required"))
                + &of(sent(
                    told,
                    &format!("<div hidden>{}</div>{button}", own("<Ask />")),
                )),
        ),
        (
            "a view's, where it can",
            view("Ask()", &field("required")) + &of(sent(quiet, &(own("<Ask />") + button))),
        ),
        // A form's button may be anywhere in the page.
        (
            "a view's button that names it",
            view(
                "Send(to: String)",
                "<button type=\"submit\" form={to}>\"go\"</button>",
            ) + &of(sent(told, "<p>\"a\"</p>") + &own("<Send to={menu} />")),
        ),
        (
            "a view's button that names another",
            view(
                "Send()",
                &(with("form=\"g\"") + "<form id=\"g\"><p>\"g\"</p></form>"),
            ) + &of(sent(quiet, "<p>\"a\"</p>") + &own("<Send />")),
        ),
        (
            "a page's button for a view's form",
            view("Ask()", &sent(told, "<p>\"a\"</p>"))
                + &of("<Ask />".to_string() + &own(&with("form={menu}"))),
        ),
        (
            "a page's button for another",
            view("Ask()", &sent(quiet, "<p>\"a\"</p>"))
                + &of("<Ask /><form id=\"g\"><p>\"g\"</p></form>".to_string()
                    + &own(&with("form=\"g\""))),
        ),
        // What is done to an event on its way.
        (
            "a change that goes no further",
            of(changed(
                told,
                &(field("on:change|stop={() => { other = \"d\" }}") + &own(input)),
            )),
        ),
        (
            "a change that does",
            of(changed(
                quiet,
                &(field("on:change={() => { other = \"d\" }}") + &own(input)),
            )),
        ),
        (
            "a press that submits nothing",
            of(sent(
                told,
                &(with("on:press|prevent={() => { other = \"d\" }}") + &own(button)),
            )),
        ),
        // What a press lands on.
        (
            "a form with nothing else in it",
            of(pressed(told, &own("<p>\"a\"</p>"))),
        ),
        (
            "a form with text in it",
            of(pressed(
                quiet,
                &format!("<p>\"b\"</p>{}", own("<p>\"a\"</p>")),
            )),
        ),
        (
            "a view with nothing else in it",
            view("Say(x: String)", "{#if x == \"x\"}<p>\"a\"</p>{/if}")
                + &of(pressed(told, "<Say x={me} />")),
        ),
        (
            "a view with text in it",
            view(
                "Say(x: String)",
                "<p>\"b\"</p>{#if x == \"x\"}<p>\"a\"</p>{/if}",
            ) + &of(pressed(quiet, "<Say x={me} />")),
        ),
    ];
    // A button in what does not show it, or that submits nothing, is not one
    // that is always there.
    let shut: Vec<(&str, String)> = vec![
        ("a noscript", format!("<noscript>{button}</noscript>")),
        ("a template", format!("<template>{button}</template>")),
        ("a canvas", format!("<canvas>{button}</canvas>")),
        ("a video", format!("<video src=\"/a.mp4\">{button}</video>")),
        ("a popover", format!("<div id=\"m\" popover>{button}</div>")),
        (
            "a button that commands another element",
            "<button commandfor=\"m\" command=\"show-popover\">\"a\"</button>\
             <div id=\"m\" popover>\"b\"</div>"
                .to_string(),
        ),
    ];
    cases.extend(
        shut.into_iter()
            .map(|(name, held)| (name, of(sent(told, &(held + &own(button)))))),
    );
    // What cannot have the focus, or may not.
    for (name, log, held) in [
        ("a summary of nothing", told, "<summary>\"a\"</summary>"),
        ("a frame", told, "<iframe src=\"/a\" title=\"t\"></iframe>"),
        (
            "what is not edited",
            told,
            "<p contenteditable=\"false\">\"a\"</p>",
        ),
        ("no tabindex", told, "<p tabindex=\"no\">\"a\"</p>"),
        (
            "a tabindex",
            quiet,
            "<p tabindex=\"0\" role=\"button\">\"a\"</p>",
        ),
    ] {
        cases.push((name, of(keyed(log, &(held.to_string() + &own(input))))));
    }
    judge(&cases);
}

/// **What a browser was found to do, of pages that no one had thought of.** Each
/// was accepted until Chromium was asked what a reader could raise in it.
#[test]
fn what_a_browser_raises_tells() {
    let own = |shown: &str| format!("{{#if me == \"x\"}}{shown}{{/if}}");
    let (told, quiet) = ("«ship(\"k\")", "ship(\"k\")");
    let on = |tag: &str, attrs: &str, event: &str, log: &str, held: &str| {
        format!("<{tag} {attrs} on:{event}={{() => {{ {log}; other = \"c\" }}}}>{held}</{tag}>")
    };
    let sent = |log: &str, held: &str| on("form", "id=\"f\"", "submit|prevent", log, held);
    let group = |tab: &str, event: &str, log: &str, held: &str| {
        let attrs = format!("role=\"group\" tabindex=\"{tab}\"");
        on("div", &attrs, event, log, held)
    };
    let button = |attrs: &str| format!("<button type=\"submit\" {attrs}>\"go\"</button>");
    let field = |attrs: &str| format!("<input aria-label=\"n\" {attrs} />");
    let (go, input, text) = (&button(""), &field(""), "<p>\"a\"</p>");
    let off = &button("disabled={other == \"x\"}");
    let hidden = &button("hidden");
    let of = |markup: String| page("P", &markup);
    let mut cases: Vec<(&str, String)> = vec![
        // Tab passes it by, and what is empty is not pressed.
        (
            "a key where nothing is",
            of(group("-1", "keydown", told, &own(text))),
        ),
        (
            "a key where something is",
            of(group(
                "-1",
                "keydown",
                quiet,
                &(text.to_string() + &own(text)),
            )),
        ),
        (
            "a key where Tab goes",
            of(group("0", "keydown", quiet, &own(text))),
        ),
        (
            "a focus lost where nothing is",
            of(group("-1", "blur", told, &own(text))),
        ),
        (
            "a focus lost where Tab goes",
            of(group("0", "blur", quiet, &own(text))),
        ),
        (
            "a link that Tab passes by",
            of(on(
                "a",
                "href=\"/P\" tabindex=\"-1\"",
                "keydown",
                told,
                &own("\"a\""),
            )),
        ),
        (
            "a select that Tab passes by",
            of(on(
                "select",
                "aria-label=\"n\" tabindex=\"-1\"",
                "blur",
                quiet,
                &(own("<option value=\"a\">\"a\"</option>") + "<option value=\"b\">\"b\"</option>"),
            )),
        ),
        (
            "a button that Tab passes by",
            of(on(
                "button",
                "type=\"button\" tabindex=\"-1\"",
                "blur",
                quiet,
                &own("\"a\""),
            )),
        ),
        (
            "a dialog whose button takes the focus",
            of(on(
                "dialog",
                "aria-label=\"n\" open",
                "blur",
                told,
                &own(go),
            )),
        ),
        // Enter presses a button that is hidden, where there is an input.
        (
            "a hidden button, and an input that may be off",
            of(sent(
                told,
                &(hidden.clone() + &field("disabled={me == \"x\"}")),
            )),
        ),
        (
            "a hidden button, and one that is off",
            of(sent(told, &(hidden.clone() + off + &own(input)))),
        ),
        (
            "a button that may be off",
            of(sent(quiet, &(off.clone() + &own(input)))),
        ),
        (
            "a view's that may be off",
            view("Go()", off) + &of(sent(quiet, &("<Go />".to_string() + &own(input)))),
        ),
        (
            "a view's that is hidden, and one that may be off",
            view("Go()", &(hidden.clone() + off))
                + &of(sent(told, &("<Go />".to_string() + &own(input)))),
        ),
        (
            "one hidden in a view of a view",
            view("Hid()", hidden)
                + &view("Go()", &("<Hid />".to_string() + off))
                + &of(sent(told, &("<Go />".to_string() + &own(input)))),
        ),
        (
            "one that may be off in a view of a view, beside a hidden one",
            view("Off()", off)
                + &view("Go()", &(hidden.clone() + "<Off />"))
                + &of(sent(told, &("<Go />".to_string() + &own(input)))),
        ),
        (
            "a hidden button outside, and one that may be off",
            of(sent(told, &(off.clone() + &own(input))) + &button("hidden form=\"f\"")),
        ),
        (
            "a button that is in no form",
            of(on(
                "section",
                "role=\"group\" tabindex=\"0\"",
                "submit",
                told,
                &(go.clone() + &own(&format!("<form>{go}</form>"))),
            )),
        ),
        // What is around it leaves some of it to be used.
        (
            "a form that is off, and a button outside",
            of(own(&button("form=\"f\""))
                + &format!("<fieldset disabled>{}</fieldset>", sent(told, go))),
        ),
        (
            "a dialog that may be shut, and a button outside",
            of(own(&button("form=\"f\""))
                + &format!("<dialog aria-label=\"n\" open>{}</dialog>", sent(told, go))),
        ),
        (
            "a dialog that may be shut",
            of(format!(
                "<dialog aria-label=\"n\" open>{}</dialog>",
                sent(quiet, &(own(go) + go))
            )),
        ),
        (
            "a box to check where no key types",
            of(format!(
                "<section tabindex=\"0\" role=\"group\" on:keydown|prevent={{() => {{ other = \"d\" }}}}>{}</section>",
                on(
                    "form",
                    "",
                    "change",
                    told,
                    &(field("") + &own(&field("type=\"checkbox\"")))
                )
            )),
        ),
        (
            "a field to fill in where no key types",
            of(format!(
                "<section tabindex=\"0\" role=\"group\" on:keydown|prevent={{() => {{ other = \"d\" }}}}>{}</section>",
                sent(
                    told,
                    &(own("<textarea aria-label=\"n\" required></textarea>") + go)
                )
            )),
        ),
        (
            "a box to check where keys are only heard",
            of(format!(
                "<section tabindex=\"0\" role=\"group\" on:keydown|stop={{() => {{ other = \"d\" }}}}>{}</section>",
                on(
                    "form",
                    "",
                    "change",
                    quiet,
                    &(field("") + &own(&field("type=\"checkbox\"")))
                )
            )),
        ),
        // What a handler does says nothing of what is inside its element.
        (
            "a button in a form that is given a reader's own",
            of(format!(
                "<form on:change={{() => {{ shared = me }}}}>{}{input}</form>",
                on("button", "type=\"button\"", "press", quiet, "\"a\"")
            )),
        ),
        // A length is asked for by no more than a field's own events.
        (
            "a key in a field of some length",
            of(on("form", "", "keydown", quiet, &field("maxlength={me}"))),
        ),
    ];
    let keyed = |log: &str| {
        let focus = own("<p tabindex=\"0\" role=\"button\">\"a\"</p>");
        on("form", "", "keydown", log, &(go.clone() + &focus))
    };
    for (log, set) in [(told, "<fieldset disabled>"), (quiet, "<fieldset>")] {
        let around = |held: &str| format!("{set}{held}</fieldset>");
        let shown = view("Ask(me: String)", &keyed(log));
        let within = view("In(me: String)", "<Ask me={me} />");
        cases.extend([
            ("a fieldset around it", of(around(&keyed(log)))),
            (
                "around its view",
                shown.clone() + &of(around("<Ask me={me} />")),
            ),
            (
                "around a view of it",
                shown + &within + &of(around("<In me={me} />")),
            ),
        ]);
        let layout = format!(
            "layout Shell {{\n    view {{ <main>{}</main> }}\n}}\n\n",
            around("<slot />")
        );
        let page = of(keyed(log))
            .replace("    route \"/P\"\n", "    route \"/P\"\n    layout Shell\n")
            .replace("<main>", "<div>")
            .replace("</main>", "</div>");
        cases.push(("around a layout's page", layout + &page));
    }
    // A form of another method closes no dialog.
    for (name, form, press) in [
        ("a form's method", "method={me}", ""),
        ("a button's", "", "formmethod={me}"),
    ] {
        let held = format!("<form {form}><button type=\"submit\" {press}>\"go\"</button></form>");
        let dialog = |log: &str| {
            format!(
                "<dialog aria-label=\"n\" open on:close={{(e: CloseEvent) => {{ {log}; \
                 other = \"c\" }}}}>{held}</dialog>"
            )
        };
        cases.push((name, of(dialog("ship(«e.value)"))));
        cases.push((name, of(dialog(told))));
    }
    judge(&cases);
}

/// A popover is opened, a dialog closed and a control pressed by what names it,
/// wherever that is.
#[test]
fn what_names_an_element_tells_it_what_decided_that_it_could() {
    let own = |shown: &str| format!("{{#if me == \"x\"}}{shown}{{/if}}");
    let (told, quiet) = ("«ship(\"k\")", "ship(\"k\")");
    let press = |log: &str| {
        format!(
            "<button type=\"button\" on:press={{() => {{ {log}; other = \"c\" }}}}>\"p\"</button>"
        )
    };
    let menu = |held: &str| format!("<div id=\"m\" popover>{held}</div>");
    let opens = "<button type=\"button\" popovertarget=\"m\">\"o\"</button>";
    let closes = "<button type=\"button\" popovertarget=\"m\" popovertargetaction=\"hide\">\"x\"\
                  </button>";
    let of = |markup: String| page("P", &markup);
    let closed = |attrs: &str, log: &str, held: &str| {
        format!(
            "<dialog id=\"d\" aria-label=\"n\" {attrs} on:close={{(e: CloseEvent) => {{ {log}; \
             other = \"c\" }}}}>{held}</dialog>"
        )
    };
    let commands = |value: &str| {
        format!(
            "<button type=\"button\" commandfor=\"d\" command=\"close\" value={value}>\"c\"</button>"
        )
    };
    let changes = |log: &str, held: &str| {
        format!("<form on:change={{() => {{ {log}; other = \"c\" }}}}>{held}</form>")
    };
    let modal = |dialog: &str| {
        let dialog = dialog.replace("other = \"c\"", "open = false");
        let open = "<button type=\"button\" on:press={() => { open = true }}>\"o\"</button>";
        of(format!("{open}{{#if open}}{dialog}{{/if}}"))
            .replace("    view {", "    signal open: Bool = false\n    view {")
    };
    let hidden = "<input type=\"checkbox\" id=\"c\" aria-label=\"n\" hidden />";
    judge(&[
        (
            "what is opened only there",
            of(own(opens) + &menu(&press(told))),
        ),
        (
            "what everyone may open",
            of(opens.to_string() + &menu(&press(quiet))),
        ),
        (
            "one that names another",
            of(own(&opens.replace("\"m\"", "\"n\""))
                + "<div id=\"n\" popover>\"n\"</div>"
                + opens
                + &menu(&press(quiet))),
        ),
        (
            "one that is shut from inside it",
            of(opens.to_string() + &menu(&(press(quiet) + &own(closes)))),
        ),
        (
            "one that a command opens",
            of(own(
                "<button type=\"button\" commandfor=\"m\" command=\"show-popover\">\"o\"</button>",
            ) + &menu(&press(told))),
        ),
        (
            "one that a view opens",
            view(
                "Open(x: String, to: String)",
                &format!(
                    "{{#if x == \"x\"}}{}{{/if}}",
                    opens.replace("\"m\"", "{to}")
                ),
            ) + &of("<Open x={me} to={menu} />".to_string() + &menu(&press(told))),
        ),
        (
            "a view in one",
            view("Go()", &press(told)) + &of(own(opens) + &menu("<Go />")),
        ),
        (
            "what a view opened only there puts in a signal",
            view(
                "Put()",
                &menu("<button type=\"button\" on:press={() => { shared = \"k\" }}>\"p\"</button>"),
            ) + &of("<Put />".to_string()
                + &own(&opens.replace("\"m\"", "{menu}"))
                + &press("ship(«shared)")),
        ),
        // A view places nothing that is written in its use.
        (
            "what is written in a view",
            view("Say(x: String)", "<p>{x}</p>")
                + &of(format!("<Say x={{me}}>{}</Say>", press(quiet))),
        ),
        (
            "a dialog closed with a value",
            of(closed("open", "ship(«e.value)", &commands("{me}"))),
        ),
        (
            "and with everyone's",
            of(closed("open", "ship(e.value)", &commands("{menu}"))),
        ),
        (
            "a dialog closed from outside it",
            of(closed("open", "ship(«e.value)", "<p>\"a\"</p>") + &commands("{me}")),
        ),
        (
            "a dialog that Escape does not close",
            modal(&closed("closedby=\"none\"", told, &own(&commands("\"a\"")))),
        ),
        (
            "and one that it does",
            modal(&closed("closedby=\"any\"", quiet, &own(&commands("\"a\"")))),
        ),
        (
            "a box that only its label checks",
            of(changes(told, hidden) + &own("<label for=\"c\">\"l\"</label>")),
        ),
        (
            "and that everyone's does",
            of(changes(quiet, hidden) + "<label for=\"c\">\"l\"</label>"),
        ),
        (
            "what another view's list suggests",
            view(
                "Known(x: String)",
                "<datalist id=\"l\"><option value={x}>\"a\"</option></datalist>",
            ) + &of("<Known x={me} /><input aria-label=\"n\" list={menu} \
                     on:change={(e: ChangeEvent) => { ship(«e.value); other = \"c\" }} />"
                .to_string()),
        ),
    ]);
}

/// **What acts on a control from outside it tells it too**: what it is called,
/// the others of its group, what opens it, a `<label>` of it; and a control is
/// there only where it can be used. Each that is told was accepted until the
/// review of 2026-12-30, and each that is not is beside one.
#[test]
fn what_acts_on_a_control_tells_it() {
    judge(&[
        // What an element is called may be a reader's own.
        ("a popover called by it", page("P", r#"<div id={me} popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div><button type="button" popovertarget="m">"o"</button>"#)),
        ("a popover nothing opens", page("P", r#"<div id={me}><button type="button" on:press={() => { ship("k") }}>"go"</button></div><button type="button" popovertarget="m">"o"</button><div id="m" popover></div>"#)),
        ("a form called by it", page("P", r#"<form id={me} on:submit|prevent={() => { «ship("k") }}><p>"a"</p></form><button type="submit" form="f">"go"</button>"#)),
        ("a dialog called by it", page("P", r#"<dialog id={me} aria-label="n" open on:close={() => { «ship("k") }}><p>"a"</p></dialog><button type="button" commandfor="d" command="close">"c"</button>"#)),
        ("a label of what is called by it", page("P", r#"<input type="checkbox" id={me} aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for="c">"l"</label>"#)),
        ("a label that names it", page("P", r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for={me}>"l"</label>"#)),
        ("a label that names what is there", page("P", r#"<input type="checkbox" id="c" aria-label="n" on:change={() => { ship("k"); other = "c" }} /><label for={me}>"l"</label>"#)),
        // The radio button that is checked changes once another is.
        ("a radio button's only other", page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { «ship("k"); other = "c" }} />{#if me == "x"}<input type="radio" name="plan" value="staff" aria-label="b" />{/if}"#)),
        ("one of its others", page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { ship("k"); other = "c" }} /><input type="radio" name="plan" value="staff" aria-label="b" />{#if me == "x"}<input type="radio" name="plan" value="staff" aria-label="b" />{/if}"#)),
        ("another group's", page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { ship("k"); other = "c" }} />{#if me == "x"}<input type="radio" name="size" value="staff" aria-label="b" />{/if}"#)),
        ("a group called by it", page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { «ship("k"); other = "c" }} /><input type="radio" name={me} value="b" aria-label="b" />"#)),
        ("one that is not checked", page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" on:change={() => { ship("k"); other = "c" }} />{#if me == "x"}<input type="radio" name="plan" value="staff" aria-label="b" />{/if}"#)),
        ("one in a view", view("Plan()", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { «ship("k"); other = "c" }} />"#) + &page("P", r#"<Plan />{#if me == "x"}<input type="radio" name="plan" value="staff" aria-label="b" />{/if}"#)),
        ("its other in a view", view("Staff(at: String)", r#"{#if at == "x"}<input type="radio" name="plan" value="staff" aria-label="b" />{/if}"#) + &page("P", r#"<input type="radio" name="plan" value="free" aria-label="a" checked on:change={() => { «ship("k"); other = "c" }} /><Staff at={me} />"#)),
        // A `<details>` is opened by its first `<summary>`.
        ("a summary it hides", page("P", r#"<details><summary inert={me == "x"}>"s"</summary><button type="button" on:press={() => { «ship("k") }}>"go"</button></details>"#)),
        ("the summary of a view", view("Go()", r#"<button type="button" on:press={() => { «ship("k") }}>"go"</button>"#) + &page("P", r#"<details><summary hidden={me == "x"}>"s"</summary><Go /></details>"#)),
        ("a summary it is not in", page("P", r#"<details><summary title={me}>"s"</summary><button type="button" on:press={() => { ship("k") }}>"go"</button></details>"#)),
        ("a button nobody can open", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><details><summary hidden>"s"</summary><button type="submit">"go"</button></details>{#if me == "x"}<button type="submit">"go"</button>{/if}</form>"#)),
        ("one behind a summary that is prevented", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><details><summary on:press|prevent={() => { other = "d" }}>"s"</summary><button type="submit">"go"</button></details>{#if me == "x"}<button type="submit">"go"</button>{/if}</form>"#)),
        ("a button that anyone can open", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}><details><summary >"s"</summary><button type="submit">"go"</button></details>{#if me == "x"}<button type="submit">"go"</button>{/if}</form>"#)),
        ("a summary that is the first for some", page("P", r#"<details>{#if me == "x"}<summary hidden>"a"</summary>{/if}<summary>"b"</summary><button type="button" on:press={() => { «ship("k") }}>"go"</button></details>"#)),
        ("a summary from a view", view("Top(at: String)", r#"<summary hidden={at == "x"}>"a"</summary>"#) + &page("P", r#"<details><Top at={me} /><button type="button" on:press={() => { «ship("k") }}>"go"</button></details>"#)),
        ("a legend that is the first for some", page("P", r#"<fieldset disabled>{#if me == "x"}<legend>"a"</legend>{/if}<legend><button type="button" on:press={() => { «ship("k") }}>"go"</button></legend></fieldset>"#)),
        // A `<label>` is another way to what it is around.
        ("a label around what is hidden", page("P", r#"<label>{#if me == "x"}"text"{/if}<input type="checkbox" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /></label>"#)),
        ("one with a text of its own", page("P", r#"<label>"text"{#if me == "x"}"more"{/if}<input type="checkbox" aria-label="n" hidden on:change={() => { ship("k"); other = "c" }} /></label>"#)),
        ("one around a view", view("Box()", r#"<input type="checkbox" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} />"#) + &page("P", r#"<label>{#if me == "x"}"text"{/if}<Box /></label>"#)),
        ("a label for what is shut away", page("P", r#"<div hidden><input type="checkbox" id="c" aria-label="n" on:change={() => { «ship("k"); other = "c" }} /></div>{#if me == "x"}<label for="c">"l"</label>{/if}"#)),
        ("one of two labels", page("P", r#"<div hidden><input type="checkbox" id="c" aria-label="n" on:change={() => { ship("k"); other = "c" }} /></div><label for="c">"l"</label>{#if me == "x"}<label for="c">"l"</label>{/if}"#)),
        ("one of two that is shut too", page("P", r#"<div hidden><input type="checkbox" id="c" aria-label="n" on:change={() => { «ship("k"); other = "c" }} /><label for="c">"l"</label></div>{#if me == "x"}<label for="c">"l"</label>{/if}"#)),
        ("a label with nothing in it for some", page("P", r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for="c">{#if me == "x"}"l"{/if}</label>"#)),
        // A form refuses what is no address, and what nobody can answer.
        ("an address that nobody can change", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<div hidden><input type="url" aria-label="n" value="zz" /></div>{/if}<button type="submit">"go"</button></form>"#)),
        ("no address", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<div hidden><input type="text" aria-label="n" value="zz" /></div>{/if}<button type="submit">"go"</button></form>"#)),
        ("an address that anyone can change", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="email" aria-label="n" value="zz" />{/if}<button type="submit">"go"</button></form>"#)),
        ("an address that is too long to type", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="email" aria-label="n" required maxlength="2" />{/if}<button type="submit">"go"</button></form>"#)),
        ("an address that is a reader's", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><input type="email" aria-label="n" value={me} hidden /><button type="submit">"go"</button></form>"#)),
        ("one that a reader may change", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}><input type="email" aria-label="n" value={me} /><button type="submit">"go"</button></form>"#)),
        ("an answer that is a reader's", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><select required aria-label="n"><option value={me}>"a"</option></select><button type="submit">"go"</button></form>"#)),
        ("a number with a step", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="number" aria-label="n" min="0" step="0.01" />{/if}<button type="submit">"go"</button></form>"#)),
        ("a number that has no steps", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="number" aria-label="n" min="1" step={me} />{/if}<button type="submit">"go"</button></form>"#)),
        ("a day from one on", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="date" aria-label="n" min="2026-01-01" />{/if}<button type="submit">"go"</button></form>"#)),
        ("a day before the first", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="date" aria-label="n" min="2026-02-01" max="2026-01-01" />{/if}<button type="submit">"go"</button></form>"#)),
        ("a length to reach", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input aria-label="n" required minlength="3" maxlength="9" />{/if}<button type="submit">"go"</button></form>"#)),
        ("a length nobody can reach", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input aria-label="n" required minlength="9" maxlength="3" />{/if}<button type="submit">"go"</button></form>"#)),
        ("a choice with an answer", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<select required aria-label="n"><option value="">"-"</option><option value="a">"a"</option></select>{/if}<button type="submit">"go"</button></form>"#)),
        ("a choice with none for some", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<select required aria-label="n"><option value="">"-"</option><option value="a" disabled>"a"</option></select>{/if}<button type="submit">"go"</button></form>"#)),
        ("a button that asks nothing", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><div hidden><input required aria-label="n" /></div>{#if me == "x"}<button type="submit" formnovalidate>"a"</button>{/if}<button type="submit">"go"</button></form>"#)),
        ("one where nothing is refused", page("P", r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}><input required aria-label="n" />{#if me == "x"}<button type="submit" formnovalidate>"a"</button>{/if}<button type="submit">"go"</button></form>"#)),
        // Enter presses a button that nobody sees.
        ("a hidden button and a field", page("P", r#"<form method="get" action="/P">{#if me == "x"}<input aria-label="n" />{/if}<button type="submit" hidden on:press={() => { «ship("k") }}>"go"</button></form>"#)),
        ("a field that is elsewhere", page("P", r#"{#if me == "x"}<input aria-label="n" form="f" />{/if}<form id="f" method="get" action="/P"><button type="submit" hidden on:press={() => { «ship("k") }}>"go"</button></form>"#)),
        ("a hidden button in a view", view("Hid()", r#"<button type="submit" hidden on:press={() => { «ship("k") }}>"go"</button>"#) + &page("P", r#"<form method="get" action="/P">{#if me == "x"}<input aria-label="n" />{/if}<Hid /></form>"#)),
        ("a button that is seen", page("P", r#"<form method="get" action="/P">{#if me == "x"}<input aria-label="n" />{/if}<button type="submit" on:press={() => { ship("k") }}>"go"</button></form>"#)),
        // What has nothing in it has no room.
        ("a text that may be empty", page("P", r#"<span role="button" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{if me == "x" { "a" } else { "" }}</span>"#)),
        ("a text that is never", page("P", r#"<span role="button" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { ship("k"); other = "c" }}>{"for {me}"}</span>"#)),
        ("a text that may be no more", page("P", r#"<span role="button" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{"{me}"}</span>"#)),
        ("a link that has no text", page("P", r#"<nav role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<a href="/P" aria-label="a"></a>{/if}</nav>"#)),
        ("what is in a link", page("P", r#"<a href="/P" aria-label="a" on:press={() => { ship("k"); other = "c" }}>{#if me == "x"}"a"{/if}</a>"#)),
        ("an empty li", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<ul><li></li></ul>{/if}</div>"#)),
        ("an empty q", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<q></q>{/if}</div>"#)),
        ("an empty fieldset", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<fieldset></fieldset>{/if}</div>"#)),
        ("an empty table", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<table></table>{/if}</div>"#)),
        ("an empty br", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<br />{/if}</div>"#)),
        ("an empty paragraph", page("P", r#"<div role="group" tabindex="0" aria-label="n" on:keydown={() => { other = "d" }} on:press={() => { ship("k"); other = "c" }}>"a"{#if me == "x"}<p></p>{/if}</div>"#)),
        ("a details' own summary", page("P", r#"<form on:keydown={() => { «ship("k") }}><p>"t"</p>{#if me == "x"}<details><p>"a"</p></details>{/if}</form>"#)),
        // What a list suggests is not shown.
        ("a button in a list of suggestions", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><datalist id="l"><button type="submit">"go"</button></datalist>{#if me == "x"}<button type="submit">"go"</button>{/if}</form>"#)),
        ("a button in a group of options", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><select aria-label="n"><optgroup label="g"><button type="submit">"go"</button></optgroup><option>"a"</option></select>{#if me == "x"}<button type="submit">"go"</button>{/if}</form>"#)),
        ("a choice of two in a group", page("P", r#"<select aria-label="n" on:change={() => { ship("k"); other = "c" }} ><optgroup label="g"><option>"a"</option><option>"b"</option></optgroup>{#if me == "x"}<option>"c"</option>{/if}</select>"#)),
        ("a choice with room for more", page("P", r#"<select aria-label="n" size={if me == "x" { "2" } else { "1" }} on:change={() => { «ship("k"); other = "c" }} ><option>"a"</option></select>"#)),
        // Escape may be kept from a dialog, and others may close it.
        ("a dialog that Escape does not close", page("P", r#"<button type="button" on:press={() => { shared = me; open = true }}>"o"</button>{#if open}<section role="group" tabindex="0" aria-label="s" on:keydown|prevent={() => { other = "d" }}><dialog id="d" aria-label="n" on:close={() => { «ship("k"); open = false }}><button type="button" commandfor="d" command={shared}>"c"</button></dialog></section>{/if}"#).replace("provide other", "signal open: Bool = false\n    provide other")),
        ("a dialog that it does", page("P", r#"<button type="button" on:press={() => { shared = me; open = true }}>"o"</button>{#if open}<section><dialog id="d" aria-label="n" on:close={() => { ship("k"); open = false }}><button type="button" commandfor="d" command={shared}>"c"</button></dialog></section>{/if}"#).replace("provide other", "signal open: Bool = false\n    provide other")),
        ("a text in a dialog", page("P", r#"<dialog open aria-label="n" on:close={() => { ship("k") }}>{#if me == "x"}<p>"a"</p>{/if}<form method="dialog"><button type="submit">"go"</button></form></dialog>"#)),
        ("a button in a dialog", page("P", r#"<dialog open aria-label="n" on:close={() => { «ship("k") }}>{#if me == "x"}<form method="dialog"><button type="submit">"go"</button></form>{/if}</dialog>"#)),
        // Where one way is always there, another tells nothing.
        ("one of two that open it", page("P", r#"<button type="button" popovertarget="m">"o"</button>{#if me == "x"}<button type="button" popovertarget="m">"o"</button>{/if}<div id="m" popover><button type="button" on:press={() => { ship("k") }}>"go"</button></div>"#)),
        ("the only one that opens it", page("P", r#"{#if me == "x"}<button type="button" popovertarget="m">"o"</button>{/if}<div id="m" popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div>"#)),
        ("one of two that hides it", page("P", r#"<button type="button" popovertargetaction="hide" popovertarget="m">"o"</button>{#if me == "x"}<button type="button" popovertarget="m">"o"</button>{/if}<div id="m" popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div>"#)),
        ("a button outside, and one in it", page("P", r#"<form id="f" on:submit|prevent={() => { ship("k") }}><button type="submit">"go"</button></form>{#if me == "x"}<button type="submit" form="f">"too"</button>{/if}"#)),
        ("a button outside what is shut", page("P", r#"<div hidden={other == "x"}><form id="f" on:submit|prevent={() => { «ship("k") }}><button type="submit">"go"</button></form></div>{#if me == "x"}<button type="submit" form="f">"too"</button>{/if}"#)),
        ("a hidden button in a view of another", view("Hid(to: String)", r#"<div><button type="submit" hidden form={to}>"h"</button></div>"#) + &page("P", r#"<Hid to={other} /><form id="b" on:submit|prevent={() => { «ship("k") }}><button type="submit" disabled={other == "b"}>"off"</button>{#if me == "x"}<input aria-label="n" />{/if}</form>"#)),
        // HTML reads a tag in any case.
        ("a button in two cases", page("P", r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<bUTTON type="submit">"go"</bUTTON>{/if}</form>"#)),
        ("a picture's own name", page("P", r#"<a href="/P" aria-label="a" on:press={() => { ship("k"); other = "c" }}><svg viewBox="0 0 1 1"><linearGradient></linearGradient></svg>{#if me == "x"}<span>"2"</span>{/if}</a>"#)),
        // And a bar shows no more than it may.
        ("the most a bar shows", page("P", r#"<progress tabindex="0" role="button" aria-label="n" value="5" max={me} on:blur={(e: BlurEvent) => { ship(«e.value); other = "c" }}></progress>"#)),
        ("the title of a bar", page("P", r#"<progress tabindex="0" role="button" aria-label="n" value="5" title={me} on:blur={(e: BlurEvent) => { ship(e.value); other = "c" }}></progress>"#)),
    ]);
}

/// A name is the page's that it is written in: another page's is no matter.
#[test]
fn a_name_is_of_one_page() {
    let popover = r#"<div id="m" popover><button type="button" on:press={() => { ship("k") }}>"go"</button></div>"#;
    let told = popover.replace("ship", "«ship");
    let opens = r#"{#if me == "x"}<button type="button" popovertarget="m">"o"</button>{/if}"#;
    let opener = view(
        "Opens(at: String, to: String)",
        r#"{#if at == "x"}<button type="button" popovertarget={to}>"o"</button>{/if}"#,
    );
    judge(&[
        (
            "another page's",
            page("P", popover) + &page("Q", &format!("<div id=\"m\" popover></div>{opens}")),
        ),
        ("its own", page("P", &(told.clone() + opens))),
        (
            "a view of another page's",
            opener.clone() + &page("P", popover) + &page("Q", "<Opens at={me} to={other} />"),
        ),
        (
            "a view of its own",
            opener + &page("P", &(told.clone() + "<Opens at={me} to={other} />")),
        ),
    ]);
}

/// **What a page of any program holds**: a button that waits, a form beside
/// another, a choice a reader has made. The review of what is above found that
/// these were refused, and that some a page seldom holds were accepted.
#[test]
fn what_most_pages_hold_is_read_as_it_is() {
    judge(&[
        // A button is pressed whatever it says.
        (
            "a name in a button that waits",
            page(
                "P",
                r#"<button type="button" disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>"Hi "{me}</button>"#,
            ),
        ),
        (
            "a name alone in one",
            page(
                "P",
                r#"<button type="button" disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>{me}</button>"#,
            ),
        ),
        (
            "one of two words in one",
            page(
                "P",
                r#"<button type="button" disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>{#if me == "x"}"Leave"{/if}</button>"#,
            ),
        ),
        (
            "a name in a link",
            page(
                "P",
                r#"<a href="/P" hidden={other == "z"} on:press={() => { ship("k"); other = "c" }}>{me}</a>"#,
            ),
        ),
        (
            "a button in a view",
            view(
                "Follow(name: String)",
                r#"<button type="button" disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>{name}</button>"#,
            ) + &page("P", r#"<Follow name={me} />"#),
        ),
        (
            "a name in what is no button",
            page(
                "P",
                r#"<div role="button" tabindex="0" on:press={() => { «ship("k"); other = "c" }}>{me}</div>"#,
            ),
        ),
        (
            "a name around a button",
            page(
                "P",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}"a"{/if}<button type="button" disabled={other == "z"}>"b"</button></div>"#,
            ),
        ),
        // Enter in a field presses the button of its own form.
        (
            "a field in no form",
            page(
                "P",
                r#"{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<button disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>"Save"</button>"#,
            ),
        ),
        (
            "a field in another form",
            page(
                "P",
                r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}</form><form><button hidden={other == "z"} on:press={() => { ship("k"); other = "c" }}>"Save"</button></form>"#,
            ),
        ),
        (
            "a field in its form",
            page(
                "P",
                r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<button hidden={other == "z"} on:press={() => { «ship("k"); other = "c" }}>"Save"</button></form>"#,
            ),
        ),
        (
            "a field in the form of one that waits",
            page(
                "P",
                r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<button disabled={other == "z"} on:press={() => { ship("k"); other = "c" }}>"Save"</button></form>"#,
            ),
        ),
        (
            "a button of a view that is hidden",
            view(
                "Go()",
                r#"<button  on:press={() => { «ship("k"); other = "c" }}>"Save"</button>"#,
            ) + &page(
                "P",
                r#"<form><div hidden><Go /></div>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}</form>"#,
            ),
        ),
        (
            "a button of a view that is not",
            view(
                "Go()",
                r#"<button  on:press={() => { ship("k"); other = "c" }}>"Save"</button>"#,
            ) + &page(
                "P",
                r#"<form><Go /></form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}"#,
            ),
        ),
        (
            "a form of a view that is hidden",
            view(
                "Go()",
                r#"<form><button  on:press={() => { ship("k"); other = "c" }}>"Save"</button></form>"#,
            ) + &page(
                "P",
                r#"<div hidden><Go /></div>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}"#,
            ),
        ),
        (
            "a view's hidden button",
            view("Go()", r#"<button hidden>"go"</button>"#)
                + &page(
                    "P",
                    r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><Go /></div></form>"#,
                ),
        ),
        (
            "a view's hidden button elsewhere",
            view("Go()", r#"<button hidden>"go"</button>"#)
                + &page(
                    "P",
                    r#"{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><Go /></div>"#,
                ),
        ),
        // Another can be chosen, whichever was.
        (
            "a choice that a reader has made",
            page(
                "P",
                r#"<select aria-label="n" on:change={() => { ship("k"); other = "c" }} ><option value="a" selected={me == "x"}>"a"</option><option value="b" selected={me == "y"}>"b"</option></select>"#,
            ),
        ),
        (
            "one of a form that asks for it",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}><div hidden><select required aria-label="n"><option value="a" selected={me == "x"}>"a"</option><option value="b" selected={me == "y"}>"b"</option></select></div><button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "radio buttons of a reader's choice",
            page(
                "P",
                r#"<input type="radio" name="plan" value="a" aria-label="a" checked={me == "x"} on:change={() => { ship("k"); other = "c" }} /><input type="radio" name="plan" value="b" aria-label="b" checked={me == "y"} on:change={() => { ship("k"); other = "c" }} />"#,
            ),
        ),
        (
            "which it was that is changed",
            page(
                "P",
                r#"<form on:change={(e: ChangeEvent) => { ship(«e.value) }}><input type="radio" name="plan" value="a" aria-label="a" checked={me == "x"} /><input type="radio" name="plan" value="b" aria-label="b" /></form>"#,
            ),
        ),
        (
            "the only radio button",
            page(
                "P",
                r#"<input type="radio" name="plan" value="a" aria-label="a" checked={me == "x"} on:change={() => { «ship("k"); other = "c" }} />"#,
            ),
        ),
        (
            "a field that a reader must fill in",
            page(
                "P",
                r#"<input aria-label="n" required={me == "x"} on:change={() => { ship("k"); other = "c" }} />"#,
            ),
        ),
        (
            "a form with a longest text",
            page(
                "P",
                r#"<form on:change={() => { ship("k"); other = "c" }} ><input aria-label="n" maxlength="80" />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a form with a text of none",
            page(
                "P",
                r#"<form on:change={() => { «ship("k"); other = "c" }} ><input aria-label="n" maxlength="0" />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a form with some days",
            page(
                "P",
                r#"<form on:change={() => { ship("k"); other = "c" }} ><input type="date" aria-label="n" min="2026-01-01" max="2026-01-09" />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a form with one day",
            page(
                "P",
                r#"<form on:change={() => { «ship("k"); other = "c" }} ><input type="date" aria-label="n" min="2026-01-01" max="2026-01-01" />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "an hour of the night",
            page(
                "P",
                r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="time" aria-label="n" min="22:00" max="06:00" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a form that refuses nothing",
            page(
                "P",
                r#"<form novalidate on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<div hidden><input required aria-label="n" /></div>{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        // A label is one of what is in it.
        (
            "a label around another view",
            view("Field()", r#"<input aria-label="n" />"#)
                + &view(
                    "Ask()",
                    r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}><button type="submit" disabled={other == "z"}>"a"</button></form>"#,
                )
                + &page(
                    "P",
                    r#"{#if me == "x"}<label>"Role"<Field /></label>{/if}<Ask />"#,
                ),
        ),
        (
            "a label around a view that shows it",
            view("Outer()", r#"<Inner />"#)
                + &view(
                    "Inner()",
                    r#"<input type="checkbox" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} />"#,
                )
                + &page("P", r#"{#if me == "x"}<label>"Role"<Outer /></label>{/if}"#),
        ),
        (
            "a form around another view",
            view("Field()", r#"<input aria-label="n" />"#)
                + &view(
                    "Ask()",
                    r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><button hidden>"b"</button></div>"#,
                )
                + &page(
                    "P",
                    r#"<form>{#if me == "x"}<input aria-label="n" />{/if}<Field /></form><Ask />"#,
                ),
        ),
        (
            "a label of a button alone",
            page(
                "P",
                r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for="c"><button type="button">"b"</button></label>{#if me == "x"}<label for="c">"l"</label>{/if}"#,
            ),
        ),
        (
            "a label with a text beside a button",
            page(
                "P",
                r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { ship("k"); other = "c" }} /><label for="c"><button type="button">"b"</button>"text"</label>{#if me == "x"}<label for="c">"l"</label>{/if}"#,
            ),
        ),
        (
            "a label with a reader's text beside a button",
            page(
                "P",
                r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for="c"><button type="button">"b"</button>{#if me == "x"}"text"{/if}</label>"#,
            ),
        ),
        // A button that submits a form opens nothing.
        (
            "an opener in a form",
            page(
                "P",
                r#"<form><button popovertarget="m">"o"</button></form><div id="m" popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div>{#if me == "x"}<button type="button" popovertarget="m">"p"</button>{/if}"#,
            ),
        ),
        (
            "an opener in none",
            page(
                "P",
                r#"<button popovertarget="m">"o"</button><div id="m" popover><button type="button" on:press={() => { ship("k") }}>"go"</button></div>{#if me == "x"}<button type="button" popovertarget="m">"p"</button>{/if}"#,
            ),
        ),
        (
            "one in a form that does not submit it",
            page(
                "P",
                r#"<form><button type="button" popovertarget="m">"o"</button></form><div id="m" popover><button type="button" on:press={() => { ship("k") }}>"go"</button></div>{#if me == "x"}<button type="button" popovertarget="m">"p"</button>{/if}"#,
            ),
        ),
        (
            "an opener of a view in a form",
            view(
                "Opens(at: String)",
                r#"<button popovertarget={at}>"o"</button>"#,
            ) + &page(
                "P",
                r#"<form><Opens at={other} /></form><div id="m" popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div>{#if me == "x"}<button type="button" popovertarget="m">"p"</button>{/if}"#,
            ),
        ),
        (
            "a field that names it",
            page(
                "P",
                r#"<input aria-label="n" popovertarget="m" /><div id="m" popover><button type="button" on:press={() => { «ship("k") }}>"go"</button></div>{#if me == "x"}<button type="button" popovertarget="m">"p"</button>{/if}"#,
            ),
        ),
        // What is not shown has no focus.
        (
            "a sound with nothing to use",
            page(
                "P",
                r#"<form on:keydown={() => { «ship("k") }}><audio tabindex="0" src="/a.mp3"></audio>{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
            ),
        ),
        (
            "a film to go to",
            page(
                "P",
                r#"<form on:keydown={() => { ship("k") }}><video tabindex="0" src="/a.mp4"></video>{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
            ),
        ),
        (
            "a picture to go to",
            page(
                "P",
                r#"<form on:keydown={() => { ship("k") }}><img tabindex="0" src="/a.png" alt="a" />{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
            ),
        ),
        // A `<details>` with no summary to use is not pressed.
        (
            "a details' press",
            page(
                "P",
                r#"<details on:press={() => { «ship("k") }}><summary hidden={me == "x"}>"s"</summary><p>"b"</p></details>"#,
            ),
        ),
        (
            "a details' press where it is open",
            page(
                "P",
                r#"<details on:press={() => { «ship("k") }} open={me == "x"}><summary hidden>"s"</summary><p>"b"</p></details>"#,
            ),
        ),
        (
            "a details' press where anyone opens it",
            page(
                "P",
                r#"<details on:press={() => { ship("k") }} open={me == "x"}><summary>"s"</summary><p>"b"</p></details>"#,
            ),
        ),
        // What is around a view may leave some of it to be used.
        (
            "a fieldset around a view",
            view(
                "V(at: String)",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button type="button">"b"</button>{#if at == "x"}"text"{/if}</div>"#,
            ) + &page(
                "P",
                r#"<fieldset disabled={other == "x"}><V at={me} /></fieldset>"#,
            ),
        ),
        (
            "a fieldset around a view of a view",
            view("W(at: String)", r#"<V at={at} />"#)
                + &view(
                    "V(at: String)",
                    r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button type="button">"b"</button>{#if at == "x"}"text"{/if}</div>"#,
                )
                + &page(
                    "P",
                    r#"<fieldset disabled={other == "x"}><W at={me} /></fieldset>"#,
                ),
        ),
        (
            "a section around a view",
            view(
                "V(at: String)",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><button type="button">"b"</button>{#if at == "x"}"text"{/if}</div>"#,
            ) + &page("P", r#"<section><V at={me} /></section>"#),
        ),
        (
            "a fieldset around a slot",
            laid(
                "<fieldset disabled={mine == \"x\"}><slot /></fieldset>",
                &[
                    r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button type="button">"b"</button>{#if me == "x"}"text"{/if}</div>"#,
                ],
            ),
        ),
    ]);
}

/// Two that act on others by a name, and may be named: each asked the other
/// what decided it, for ever.
#[test]
fn what_names_another_may_be_named() {
    let row = |held: &str| page("P", held);
    let popover = |id: &str| format!("<div id=\"{id}\" popover><p>\"a\"</p></div>");
    let opens = |id: &str, to: &str| {
        format!("<button type=\"button\" id={id} popovertarget={to}>\"o\"</button>")
    };
    judge(&[
        (
            "each the other",
            row(&(opens("\"a\"", "\"b\"") + &opens("\"b\"", "\"a\""))),
        ),
        (
            "two of a row",
            row(&(opens("{\"edit-{other}\"}", "\"e\"")
                + &opens("{\"drop-{other}\"}", "\"d\"")
                + &popover("e")
                + &popover("d"))),
        ),
        (
            "two fields of a row",
            row(
                "<form id=\"f\"></form><input id={other} aria-label=\"n\" form=\"f\" />\
                 <input id={shared} aria-label=\"m\" form=\"f\" />",
            ),
        ),
    ]);
}

/// **A tag names a view, whatever else has its name**: the page is rendered so.
#[test]
fn a_view_may_be_called_as_a_type_or_a_query_is() {
    let row = view("Member(who: String)", &press("ship(«who)"));
    let shown = page("P", "<Member who={me} />");
    let of_type = "type Member = Member { name: String }\n\n";
    let of_query = "query Member(id: String) -> String !{}\n    cache shared\n    \
                    key id\n{\n    \"a\"\n}\n\n";
    judge(&[
        ("a type", of_type.to_string() + &row + &shown),
        ("a query", of_query.to_string() + &row + &shown),
        ("neither", row + &shown),
    ]);
    let item = view("Member()", "<div><p>\"a\"</p></div>");
    let list = page("P", "<ul>«<Member /></ul>");
    let list = of_type.to_string() + &item + &list;
    judged(&[("what it renders at its top", list)], "PW5012", "Member");
}

/// **A form, a label and a time that a reader may be given**, as a breakage of
/// each rule showed that no test had one.
#[test]
fn what_a_reader_may_be_given_to_use_is_read_as_it_is() {
    judge(&[
        // What a view that is read after this one names here.
        (
            "a label in a view that comes later",
            page(
                "P",
                r#"<input type="checkbox" id={me} aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><Lab at={other} />"#,
            ) + &view("Lab(at: String)", r#"<label for={at}>"l"</label>"#),
        ),
        (
            "a button of a view that comes later",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<Go at={other} />{/if}</form>"#,
            ) + &view(
                "Go(at: String)",
                r#"<button type="submit" disabled={at == "z"}>"go"</button>"#,
            ),
        ),
        (
            "a press beside what a list suggests",
            page(
                "P",
                r#"<div role="button" tabindex="0" on:press={() => { ship("k"); other = "c" }}><datalist id="l"><option>{me}</option></datalist>{#if other == "z"}"t"{/if}</div>"#,
            ),
        ),
        // A label in a block may not be there.
        (
            "a label in a block of anyone's",
            page(
                "P",
                r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} />{#if other == "z"}<label for="c">"l"</label>{/if}{#if me == "x"}<label for="c">"l"</label>{/if}"#,
            ),
        ),
        (
            "a label of another",
            page(
                "P",
                r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { ship("k"); other = "c" }} />{#if me == "x"}<label>"l"<input aria-label="m" /></label>{/if}"#,
            ),
        ),
        (
            "a label of a view's button alone",
            view("Go()", r#"<button type="button">"b"</button>"#)
                + &page(
                    "P",
                    r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { «ship("k"); other = "c" }} /><label for="c"><Go /></label>{#if me == "x"}<label for="c">"l"</label>{/if}"#,
                ),
        ),
        (
            "a press on a view's text",
            view("Go()", "<p>\"b\"</p>")
                + &page(
                    "P",
                    r#"<div role="button" tabindex="0" on:press={() => { ship("k"); other = "c" }}><Go />{me}</div>"#,
                ),
        ),
        (
            "a press on a view's text in a block",
            view("Go()", "<p>\"b\"</p>")
                + &page(
                    "P",
                    r#"<div role="button" tabindex="0" on:press={() => { «ship("k"); other = "c" }}>{#if me == "x"}<Go />{/if}</div>"#,
                ),
        ),
        (
            "a label of a view's text",
            view("Go()", r#"<p>"b"</p>"#)
                + &page(
                    "P",
                    r#"<input type="checkbox" id="c" aria-label="n" hidden on:change={() => { ship("k"); other = "c" }} /><label for="c"><Go /></label>{#if me == "x"}<label for="c">"l"</label>{/if}"#,
                ),
        ),
        // What a `<details>` holds that anyone can open.
        (
            "a field in a details with no summary",
            page(
                "P",
                r#"<form on:change={() => { ship("k"); other = "c" }} ><details><input aria-label="n" /></details>{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a field in one written open",
            page(
                "P",
                r#"<form on:change={() => { ship("k"); other = "c" }} ><details open><summary hidden>"s"</summary><input aria-label="n" /></details>{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a field in one that nothing opens",
            page(
                "P",
                r#"<form on:change={() => { «ship("k"); other = "c" }} ><details><summary hidden>"s"</summary><input aria-label="n" /></details>{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        // A time that a reader can give.
        (
            "a month of some",
            page(
                "P",
                r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="month" aria-label="n" min="2026-01" max="2026-09" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a month of none",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="month" aria-label="n" min="2026-09" max="2026-01" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a week of some",
            page(
                "P",
                r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="week" aria-label="n" min="2026-W01" max="2026-W09" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a week of none",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="week" aria-label="n" min="2026-W09" max="2026-W01" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a datetime-local of some",
            page(
                "P",
                r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}>{#if me == "x"}<input type="datetime-local" aria-label="n" min="2026-01-01T10:00" max="2026-01-01T11:00" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a datetime-local of none",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="datetime-local" aria-label="n" min="2026-01-01T11:00" max="2026-01-01T10:00" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a time of nobody knows when",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input type="time" aria-label="n" min={me} />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        (
            "a text of no length",
            page(
                "P",
                r#"<form on:submit|prevent={() => { «ship("k"); other = "c" }}>{#if me == "x"}<input aria-label="n" required maxlength="0" />{/if}<button type="submit">"go"</button></form>"#,
            ),
        ),
        // The form that a button nobody sees is in.
        (
            "a view's own form",
            view(
                "V(at: String)",
                r#"<form>{#if at == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<button hidden>"b"</button></form>"#,
            ) + &page(
                "P",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><V at={me} /></div>"#,
            ),
        ),
        (
            "a view's own form of anyone's",
            view("V()", r#"<form><button hidden>"b"</button></form>"#)
                + &page(
                    "P",
                    r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><V /></div>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}"#,
                ),
        ),
        (
            "a field that names the form",
            page(
                "P",
                r#"<form id="f"><div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button hidden>"b"</button></div></form>{#if me == "x"}<input type="checkbox" aria-label="n" form="f" />{/if}"#,
            ),
        ),
        (
            "a field that names another",
            page(
                "P",
                r#"<form id="f"><div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><button hidden>"b"</button></div></form><form id="g"></form>{#if me == "x"}<input type="checkbox" aria-label="n" form="g" />{/if}"#,
            ),
        ),
        (
            "a button that names a form",
            page(
                "P",
                r#"<form id="f">{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}</form><div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button hidden form="f">"b"</button></div>"#,
            ),
        ),
        (
            "a view's button that names a form",
            view("Go(at: String)", r#"<button hidden form={at}>"b"</button>"#)
                + &page(
                    "P",
                    r#"<form id="f">{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}</form><div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><Go at={other} /></div>"#,
                ),
        ),
        (
            "a view's button in a form around it",
            view(
                "Go()",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { «ship("k"); other = "c" }}><button hidden>"b"</button></div>"#,
            ) + &page(
                "P",
                r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<Go /></form>"#,
            ),
        ),
        (
            "a view's button beside a form",
            view(
                "Go()",
                r#"<div role="group" tabindex="0" aria-label="n" on:press={() => { ship("k"); other = "c" }}><button hidden>"b"</button></div>"#,
            ) + &page(
                "P",
                r#"<form>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}</form><Go />"#,
            ),
        ),
        // The control with the handler, and what it says of itself.
        (
            "a choice of some length",
            page(
                "P",
                r#"<input aria-label="n" minlength={if me == "x" { 1 } else { 2 }} on:change={() => { ship("k"); other = "c" }} />"#,
            ),
        ),
        (
            "a form with a box that is checked",
            page(
                "P",
                r#"<form on:change={() => { ship("k"); other = "c" }}><input type="checkbox" aria-label="n" checked />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
            ),
        ),
        (
            "a box that was checked",
            page(
                "P",
                r#"<input type="checkbox" aria-label="n" checked={me == "x"} on:change={() => { ship("k"); other = "c" }} />"#,
            ),
        ),
    ]);
}

/// What it is, the views that it uses, and what a page shows.
type Heard<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);

/// The same of pages that hold `markup`, by the views before it. `LOG` is a
/// handler that logs a word, and `«LOG` one that is told whose it is.
fn heard(cases: &[Heard<'_>]) {
    let handled = |s: &str| {
        s.replace("«LOG", "{() => { «ship(\"k\"); other = \"c\" }}")
            .replace("LOG", "{() => { ship(\"k\"); other = \"c\" }}")
    };
    let cases = cases.iter().map(|(name, views, markup)| {
        let views = views.iter().map(|(sig, held)| view(sig, &handled(held)));
        (
            *name,
            views.collect::<String>() + &page("P", &handled(markup)),
        )
    });
    judge(&cases.collect::<Vec<_>>());
}

/// An option that nobody can choose may be the one that is shown as chosen. From
/// it any other is a change, and from the only one that can be there is none.
#[test]
fn an_option_that_nobody_can_choose_may_be_the_one_chosen() {
    let opts = |held: &'static str| [("Opts(x: String)", held)];
    let first = opts(r#"<option value="" disabled selected={x == "x"}>"a"</option>"#);
    let second = opts(r#"<option value="b" selected={x == "x"}>"b"</option>"#);
    heard(&[
        (
            "a first option that is disabled",
            &[],
            r#"<select aria-label="n" on:change=«LOG><option value="" disabled selected={me == "x"}>"a"</option><option value="b">"b"</option></select>"#,
        ),
        (
            "a first option that is hidden",
            &[],
            r#"<select aria-label="n" on:change=«LOG><option value="" hidden>"a"</option><option value="b" selected={me == "x"}>"b"</option></select>"#,
        ),
        (
            "a group of options that is disabled",
            &[],
            r#"<select aria-label="n" on:change=LOG><option value="a" selected={me == "x"}>"a"</option><optgroup label="g" disabled><option value="b">"b"</option></optgroup></select>"#,
        ),
        (
            "an option that waits, in a form",
            &[],
            r#"<form on:change=LOG><select aria-label="n"><option value="a" selected={me == "x"}>"a"</option><option value="b" disabled={other == "z"}>"b"</option></select></form>"#,
        ),
        (
            "a view's option that is disabled",
            &first,
            r#"<select aria-label="n" on:change=«LOG><Opts x={me} /><option value="b">"b"</option></select>"#,
        ),
        (
            "a view's option beside one that is disabled",
            &second,
            r#"<select aria-label="n" on:change=LOG><option value="" disabled>"a"</option><Opts x={me} /></select>"#,
        ),
        (
            "a first option that is disabled, and two",
            &[],
            r#"<select aria-label="n" on:change=LOG><option value="" disabled selected={me == ""}>"a"</option><option value="b" selected={me == "x"}>"b"</option><option value="c">"c"</option></select>"#,
        ),
        (
            "a view's option that is disabled, and two",
            &first,
            r#"<select aria-label="n" on:change=LOG><Opts x={me} /><option value="b">"b"</option><option value="c">"c"</option></select>"#,
        ),
        (
            "two options that wait together",
            &[],
            r#"<fieldset disabled={other == "z"}><select aria-label="n" on:change=LOG><option value="a" selected={me == "x"}>"a"</option><option value="b">"b"</option></select></fieldset>"#,
        ),
        (
            "a view's option and another",
            &second,
            r#"<select aria-label="n" on:change=LOG><option value="a">"a"</option><Opts x={me} /></select>"#,
        ),
        (
            "what is chosen of a field that a form refuses",
            &[],
            r#"<form on:submit|prevent=LOG><select aria-label="n"><option value="" disabled selected={me == "x"}>"a"</option><option value="b">"b"</option></select><button>"go"</button></form>"#,
        ),
    ]);
}

/// Radio buttons of one name are of one group in one form, and another lets this
/// one be chosen where it can be chosen wherever this one can.
#[test]
fn a_group_of_radio_buttons_is_of_one_form() {
    let other = [(
        "Two()",
        r#"<input type="radio" name="p" value="b" aria-label="b" />"#,
    )];
    heard(&[
        (
            "one in each of two forms",
            &[],
            r#"<form><input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=«LOG /></form><form><input type="radio" name="p" aria-label="b" /></form>"#,
        ),
        (
            "one in a form and one in none",
            &[],
            r#"<form on:change=«LOG><input type="radio" name="p" aria-label="a" checked={me == "x"} /></form><input type="radio" name="p" aria-label="b" />"#,
        ),
        (
            "one that names another form",
            &[],
            r#"<form id="f"><p>"a"</p></form><input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=«LOG /><input type="radio" form="f" name="p" aria-label="b" />"#,
        ),
        (
            "two that name one form",
            &[],
            r#"<form id="f"><p>"a"</p></form><input type="radio" form="f" name="p" aria-label="a" checked={me == "x"} on:change=LOG /><input type="radio" form="f" name="p" aria-label="b" />"#,
        ),
        (
            "two with an empty name",
            &[],
            r#"<input type="radio" name="" aria-label="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="" aria-label="b" />"#,
        ),
        (
            "two with no name",
            &[],
            r#"<input type="radio" aria-label="a" checked={me == "x"} on:change=«LOG /><input type="radio" aria-label="b" />"#,
        ),
        (
            "another that waits",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="b" disabled={other == "z"} />"#,
        ),
        (
            "two that wait on what is not the same",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} disabled={other == "z"} on:change=«LOG /><input type="radio" name="p" aria-label="b" disabled={other != "z"} />"#,
        ),
        (
            "one that waits hidden and one that waits disabled",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} disabled={other == "z"} on:change=LOG /><input type="radio" name="p" aria-label="b" hidden={other == "z"} />"#,
        ),
        (
            "two that wait on what may not be the same",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} disabled={if other == "z" { true } else { false }} on:change=«LOG /><input type="radio" name="p" aria-label="b" disabled={if other == "z" { true } else { false }} />"#,
        ),
        (
            "one that a set leaves on",
            &[],
            r#"<fieldset disabled={other == "z"}><legend><label>"a" <input type="radio" name="p" checked={me == "x"} on:change=«LOG /></label></legend><input type="radio" name="p" aria-label="b" /></fieldset>"#,
        ),
        (
            "another in a block",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=«LOG />{#if other == "z"}<input type="radio" name="p" aria-label="b" />{/if}"#,
        ),
        (
            "another that nobody can choose, and may be chosen",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked on:change=«LOG /><input type="radio" name="p" aria-label="b" checked={me == "x"} disabled />"#,
        ),
        (
            "another that nobody can choose",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked on:change=LOG /><input type="radio" name="p" aria-label="b" disabled />"#,
        ),
        (
            "two in the branches of a block",
            &[],
            r#"{#if menu == "a"}<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=«LOG />{:else}<input type="radio" name="p" aria-label="b" />{/if}"#,
        ),
        (
            "another in a view",
            &other,
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="b" /><Two />"#,
        ),
        (
            "two in each of two forms",
            &[],
            r#"<form><input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="b" /></form><form><input type="radio" name="p" aria-label="c" /></form>"#,
        ),
        (
            "two that wait in a section",
            &[],
            r#"<section hidden={other == "z"}><input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="b" checked={me != "x"} on:change=LOG /></section>"#,
        ),
        (
            "two that wait in a set, one deeper",
            &[],
            r#"<fieldset disabled={other == "z"}><legend>"l"</legend><p><input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG /></p><input type="radio" name="p" aria-label="b" /></fieldset>"#,
        ),
        (
            "two that wait together",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} disabled={other == "z"} on:change=LOG /><input type="radio" name="p" aria-label="b" checked={me != "x"} disabled={other == "z"} on:change=LOG />"#,
        ),
        (
            "two in one branch of a block",
            &[],
            r#"{#if menu == "a"}<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="b" />{:else}<p>"a"</p>{/if}"#,
        ),
        (
            "one that waits and another that does not",
            &[],
            r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} disabled={other == "z"} on:change=LOG /><input type="radio" name="p" aria-label="b" />"#,
        ),
    ]);
}

/// What a stream shows is there or not as what a block shows is.
#[test]
fn a_form_in_a_stream_is_as_one_in_a_block() {
    let streamed = "query Public(store: String) -> Result<String, String> !{}\n    cache shared\n    \
                    key store\n    delivery streamed\n    timeout 3.seconds\n{\n    Ok(\"a\")\n}\n\n";
    let page = |query: &str, before: &str, shown: &str, after: &str| {
        let log = "{() => { ship(\"k\"); other = \"c\" }}";
        let told = "{() => { «ship(\"k\"); other = \"c\" }}";
        let markup = format!(
            "{before}<stream query={{{query}}}><placeholder><p>\"a\"</p></placeholder>\
             <ready as={{m}}><p>{{m}}</p>{shown}</ready><failed><p>\"f\"</p></failed>\
             </stream>{after}"
        );
        streamed.to_string() + &page("P", &markup.replace("«LOG", told).replace("LOG", log))
    };
    let (public, own) = ("Public(menu)", "Late(context.current_user())");
    let form = |log: &str, held: &str| {
        format!("<form id=\"f\" on:submit|prevent={log}>{held}<button>\"b\"</button></form>")
    };
    let field = r#"<input aria-label="n" value={if me == "x" { "a" } else { "" }} required />"#;
    let edit = view(
        "Edit(x: String, i: String)",
        &form(
            "{() => { ship(\"k\"); other = \"c\" }}",
            &field.replace("me", "x"),
        )
        .replace("\"f\"", "{i}"),
    );
    let refused = r#"<input aria-label="n" pattern="[a-z]+" required />"#;
    let (one, other) = (
        r#"<input type="radio" name="p" aria-label="a" checked={me == "x"} on:change=LOG />"#,
        r#"<input type="radio" name="p" aria-label="b" />"#,
    );
    judge(&[
        ("a form in one", page(public, "", &form("LOG", field), "")),
        (
            "a view with a form in one, and a button elsewhere",
            edit + &page(
                public,
                "",
                "<Edit x={me} i={other} />",
                "<button form={other}>\"b\"</button>",
            ),
        ),
        (
            "a form and a button of it in one",
            page(
                public,
                "",
                &(form("LOG", field) + "<button form=\"f\">\"b\"</button>"),
                "",
            ),
        ),
        (
            "two radio buttons in one",
            page(public, "", &(one.to_string() + other), ""),
        ),
        (
            "a radio button in one, and another shown before it",
            page(public, "", &one.replace("LOG", "«LOG"), "").replace("<p>\"a\"</p>", other),
        ),
        (
            "a radio button in one, and one that is not",
            page(public, &one.replace("LOG", "«LOG"), other, ""),
        ),
        (
            "a field in one of a reader's own",
            page(
                own,
                "<form on:submit|prevent=«LOG>",
                refused,
                "<button>\"b\"</button></form>",
            ),
        ),
        (
            "what is changed in one of a reader's own",
            page(
                own,
                "<form on:change=«LOG>",
                "<input aria-label=\"n\" />",
                "</form>",
            ),
        ),
    ]);
}

/// A form asks nothing of a field in a `<fieldset>` that is `disabled`, and nothing
/// submits it by a button there.
#[test]
fn a_form_asks_nothing_of_a_field_that_is_disabled() {
    let field = [(
        "Field(x: String)",
        r#"<p><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></p>"#,
    )];
    let form = [(
        "Form(x: String)",
        r#"<form on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /><button>"b"</button></form>"#,
    )];
    let far = [(
        "Far(f: String, x: String)",
        r#"<input aria-label="n" form={f} required disabled={x == "x"} />"#,
    )];
    heard(&[
        (
            "a set round a form",
            &[],
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /><button>"b"</button></form></fieldset>"#,
        ),
        (
            "the same of a box",
            &[],
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=LOG><input type="checkbox" aria-label="n" checked={me == "x"} required /><button>"b"</button></form></fieldset>"#,
        ),
        (
            "a field in a view",
            &field,
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=LOG><Field x={me} /><button>"b"</button></form></fieldset>"#,
        ),
        (
            "a form in a view",
            &form,
            r#"<fieldset disabled={other == "z"}><Form x={me} /></fieldset>"#,
        ),
        (
            "and a button outside",
            &[],
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /><button>"b"</button></form></fieldset><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a set that is hidden as well, and a button outside",
            &[],
            r#"<fieldset disabled={other == "z"} hidden={other == "b"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></fieldset><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a field that anybody can correct",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "1" }} pattern="[a-z]+" /><button>"b"</button></form>"#,
        ),
        (
            "a field of a view in a set that is off",
            &far,
            r#"<form id={other} on:submit|prevent=LOG><button>"b"</button></form><fieldset disabled={other == "z"}><Far f={other} x={me} /></fieldset>"#,
        ),
        (
            "a field of a view in a section that is shut",
            &far,
            r#"<form id={other} on:submit|prevent=«LOG><button>"b"</button></form><section hidden={other == "z"}><Far f={other} x={me} /></section>"#,
        ),
        (
            "a box that is off, of the name of a radio button",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=LOG><input type="checkbox" name="p" aria-label="n" required checked /><input type="radio" name="p" aria-label="n" checked={me == "x"} /></form><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a button elsewhere for some, and a set round the form",
            &[],
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=«LOG><button>"b"</button></form></fieldset>{#if me == "x"}<footer><button form="f">"s"</button></footer>{/if}"#,
        ),
        (
            "a field elsewhere that some have",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><button>"b"</button></form>{#if me == "x"}<input aria-label="n" form="f" required />{/if}"#,
        ),
        (
            "a view with a form in what is not known",
            &[(
                "Form(x: String)",
                r#"<form on:submit|prevent=«LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /><button>"b"</button></form>"#,
            )],
            r#"<x-tabs><Form x={me} /></x-tabs>"#,
        ),
        (
            "the same in a card",
            &form,
            r#"<section><Form x={me} /></section>"#,
        ),
    ]);
}

/// What is beside a form in the same section is shut with it, and submits nothing
/// that nobody can fill in. What is elsewhere may.
#[test]
fn what_is_beside_a_form_in_a_panel_is_shut_with_it() {
    let panel = [(
        "Panel(x: String)",
        r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form><footer><button form="f">"s"</button></footer>"#,
    )];
    heard(&[
        (
            "a section that is hidden",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "one that is inert",
            &[],
            r#"<section inert={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "one that opens",
            &[],
            r#"<button type="button" popovertarget="m">"o"</button><div id="m" popover><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><footer><button form="f">"s"</button></footer></div>"#,
        ),
        (
            "two that are shut by the same",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></section><section hidden={other == "z"}><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "a view that is shown in one",
            &panel,
            r#"<section hidden={other == "z"}><Panel x={me} /></section>"#,
        ),
        (
            "two that are shut in turn",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></section><section hidden={other != "z"}><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "one in another",
            &[],
            r#"<section hidden={other == "z"}><section hidden={other == "b"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></section><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "a button in no section",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></section><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a button in the same, but for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><footer><button form="f" disabled={me == "x"}>"s"</button></footer></section>"#,
        ),
        (
            "a button that is hidden as well",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><footer><button form="f" hidden={other == "b"}>"s"</button></footer></section>"#,
        ),
        (
            "a set that is off in one",
            &[],
            r#"<section hidden={other == "z"}><fieldset disabled={other == "b"}><form id="f" on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></fieldset><footer><button form="f">"s"</button></footer></section>"#,
        ),
        (
            "a button elsewhere of a form that opens",
            &[],
            r#"<button type="button" popovertarget="m">"o"</button><div id="m" popover><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></div><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a button elsewhere of a form that nobody can open",
            &[],
            r#"<details><summary hidden>"s"</summary><form id="f" on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form></details><footer><button form="f">"s"</button></footer>"#,
        ),
    ]);
}

/// Where all of a form is shut, a `<label>` of what is in it, a button elsewhere and
/// Enter in a field elsewhere are all there is.
#[test]
fn what_is_outside_a_shut_form_acts_on_it() {
    let go = [("Go()", r#"<p><button id="b">"b"</button></p>"#)];
    let tick = [(
        "Tick(i: String)",
        r#"<p><input type="checkbox" aria-label="n" id={i} /></p>"#,
    )];
    let some = [(
        "Some(x: String)",
        r#"<p>{#if x == "x"}<input type="checkbox" aria-label="n" />{/if}</p>"#,
    )];
    heard(&[
        (
            "a label of the second of two",
            &[],
            r#"<form hidden={other == "z"} on:change=«LOG><input type="checkbox" aria-label="n" id="c" /><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /></form><label for="d">"t"</label>"#,
        ),
        (
            "a label of the one that is always there",
            &[],
            r#"<form hidden={other == "z"} on:change=LOG><input type="checkbox" aria-label="n" id="c" /><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /></form><label for="c">"t"</label>"#,
        ),
        (
            "labels that are shut with it",
            &[],
            r#"<form hidden={other == "z"} on:change=LOG><input type="checkbox" aria-label="n" id="c" /><label for="c">"t"</label><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /><label for="d">"t"</label></form>"#,
        ),
        (
            "a label of the second of two buttons",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><button id="c">"b"</button><button id="d" disabled={me == "x"}>"b"</button></form><label for="d">"t"</label>"#,
        ),
        (
            "a label for some of the button",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><button id="b">"b"</button></form>{#if me == "x"}<label for="b">"t"</label>{/if}"#,
        ),
        (
            "a label for some of what is in a card",
            &[],
            r#"<div hidden={other == "z"} role="button" tabindex="0" aria-label="n" on:press=«LOG>"t"<input type="checkbox" aria-label="n" id="c" /></div>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label round a section",
            &[],
            r#"<section hidden={other == "z"}><form on:change=«LOG><input type="checkbox" aria-label="n" id="c" /><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /></form></section><label for="d">"t"</label>"#,
        ),
        (
            "a field elsewhere for some",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><button>"b"</button></form>{#if me == "x"}<input aria-label="n" form="f" />{/if}"#,
        ),
        (
            "a field elsewhere for all",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=LOG><button>"b"</button></form><input aria-label="n" form="f" />"#,
        ),
        (
            "a field elsewhere, and one in it for some",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><input aria-label="n" form="f" />"#,
        ),
        (
            "a field elsewhere, and a button in it for some",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG>{#if me == "x"}<button>"b"</button>{/if}<input aria-label="n" /></form><input aria-label="n" form="f" />"#,
        ),
        (
            "a field elsewhere, shut with it",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button>"b"</button></form>{#if me == "x"}<input aria-label="n" form="f" />{/if}</section>"#,
        ),
        (
            "what is refused, and a label of the button",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /><button id="b">"b"</button></form><label for="b">"t"</label>"#,
        ),
        (
            "what is refused, and a field elsewhere",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /><button>"b"</button></form><input aria-label="n" form="f" />"#,
        ),
        (
            "what is refused, and a button of a view with a label",
            &go,
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=LOG><input aria-label="n" value={if me == "x" { "a" } else { "" }} required /><Go /></form>"#,
        ),
        (
            "a label in a set that is off",
            &[],
            r#"<form hidden={other == "z"} on:change=«LOG><input type="checkbox" aria-label="n" id="c" /><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /></form><fieldset disabled={other == "z"}><label for="d">"t"</label></fieldset>"#,
        ),
        (
            "a label for all and one for some",
            &[],
            r#"<form hidden={other == "z"} on:change=LOG><input type="checkbox" aria-label="n" id="c" /></form><label for="c">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of what no key can reach",
            &[],
            r#"<div hidden={other == "z"} role="button" tabindex="0" aria-label="n" on:keydown=LOG>"t"<input type="checkbox" aria-label="n" id="c" /></div>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a button for some, and one elsewhere for all",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<button>"b"</button>{/if}</form><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a label of what opens",
            &[],
            r#"<button type="button" popovertarget="m">"o"</button><div id="m" popover><form on:change=«LOG><input type="checkbox" aria-label="n" id="c" /><input type="checkbox" aria-label="n" id="d" disabled={me == "x"} /></form></div><label for="d">"t"</label>"#,
        ),
        (
            "a label of a box in a view, for some",
            &tick,
            r#"<form hidden={other == "z"} on:change=«LOG><Tick i={other} /></form>{#if me == "x"}<label for={other}>"t"</label>{/if}"#,
        ),
        (
            "a view that holds a box for some, and no label",
            &some,
            r#"<form hidden={other == "z"} on:change=LOG><input type="checkbox" aria-label="n" id="c" /><Some x={me} /></form>"#,
        ),
        (
            "a field elsewhere, and a first button that is off for some",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><button disabled={me == "x"}>"a"</button><button>"b"</button></form><input aria-label="n" form="f" />"#,
        ),
        (
            "a label for some, and one in the view",
            &[(
                "Tick(i: String)",
                r#"<p><label>"u"<input type="checkbox" aria-label="n" id={i} hidden /></label></p>"#,
            )],
            r#"<form hidden={other == "z"} on:change=«LOG><Tick i={other} /></form>{#if me == "x"}<label for={other}>"t"</label>{/if}"#,
        ),
        (
            "a label of another name that is computed, and one for some",
            &[],
            r#"<form hidden={other == "z"} on:change=«LOG><input type="checkbox" aria-label="n" id={other} /></form><label for={shared}>"a"</label>{#if me == "x"}<label for={other}>"t"</label>{/if}"#,
        ),
    ]);
}

/// A `<select>` that shows one option as chosen can be changed only to another.
#[test]
fn a_choice_of_one_option_is_none() {
    let two = [(
        "Two(x: String)",
        r#"<option value="a" selected={x == "a"}>"a"</option><option value="b" selected={x == "x"}>"b"</option>"#,
    )];
    let one = [(
        "One(x: String)",
        r#"<option value="b" selected={x == "x"}>"b"</option>"#,
    )];
    let both = [(
        "Both(x: String)",
        r#"<optgroup label="g"><option value="a">"a"</option><option value="b" selected={x == "x"}>"b"</option></optgroup>"#,
    )];
    heard(&[
        (
            "one that may be off after one that is not",
            &[],
            r#"<select aria-label="n" on:change=LOG><option value="a" selected={me == "x"}>"a"</option><option value="b" disabled={other == "z"}>"b"</option></select>"#,
        ),
        (
            "one that may be off later before it",
            &[],
            r#"<select aria-label="n" on:change=«LOG><option value="b" disabled={other == "z"}>"b"</option><option value="a" selected={me == "x"}>"a"</option></select>"#,
        ),
        (
            "one that is off, and a view of two",
            &two,
            r#"<select aria-label="n" on:change=LOG><option value="" disabled>"c"</option><Two x={me} /></select>"#,
        ),
        (
            "one that is off and may be chosen, and one",
            &[],
            r#"<select aria-label="n" on:change=«LOG><option value="" disabled selected={me == "x"}>"c"</option><option value="a">"a"</option></select>"#,
        ),
        (
            "one row of one",
            &[],
            r#"<select aria-label="n" on:change=LOG><option selected={me == "x"}>"a"</option></select>"#,
        ),
        (
            "two rows of one",
            &[],
            r#"<select aria-label="n" size="2" on:change=«LOG><option selected={me == "x"}>"a"</option></select>"#,
        ),
        (
            "two rows of two",
            &[],
            r#"<select aria-label="n" size="2" on:change=LOG><option selected={me == "x"}>"a"</option><option>"b"</option></select>"#,
        ),
        (
            "many of one",
            &[],
            r#"<select aria-label="n" multiple on:change=LOG><option selected={me == "x"}>"a"</option></select>"#,
        ),
        (
            "a view in a group that waits",
            &one,
            r#"<select aria-label="n" on:change=«LOG><option value="a">"a"</option><optgroup label="g" disabled={other == "z"}><One x={me} /></optgroup></select>"#,
        ),
        (
            "a view in a view in a group that waits",
            &[
                (
                    "One(x: String)",
                    r#"<option value="b" selected={x == "x"}>"b"</option>"#,
                ),
                (
                    "Group(x: String)",
                    r#"<optgroup label="g" disabled={other == "z"}><One x={x} /></optgroup>"#,
                ),
            ],
            r#"<select aria-label="n" on:change=«LOG><option value="a">"a"</option><Group x={me} /></select>"#,
        ),
        (
            "a view in a view in a group",
            &[
                (
                    "One(x: String)",
                    r#"<option value="b" selected={x == "x"}>"b"</option>"#,
                ),
                (
                    "Group(x: String)",
                    r#"<optgroup label="g"><One x={x} /></optgroup>"#,
                ),
            ],
            r#"<select aria-label="n" on:change=LOG><option value="a">"a"</option><Group x={me} /></select>"#,
        ),
        (
            "a group in a view",
            &both,
            r#"<select aria-label="n" on:change=LOG><Both x={me} /></select>"#,
        ),
        (
            "one that is off, in a view in a view",
            &[
                (
                    "Off(x: String)",
                    r#"<option value="" disabled selected={x == "x"}>"c"</option>"#,
                ),
                ("Outer(x: String)", r#"<Off x={x} />"#),
            ],
            r#"<select aria-label="n" on:change=«LOG><Outer x={me} /><option value="a">"a"</option></select>"#,
        ),
        (
            "two that can be chosen, in one that waits",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=LOG><option value="" disabled selected={me == "x"}>"c"</option><option value="a">"a"</option><option value="b">"b"</option></select>"#,
        ),
        (
            "one that may be off after one that may not be there",
            &[],
            r#"<select aria-label="n" on:change=«LOG>{#if other == "z"}<option value="a">"a"</option>{/if}<option value="b" disabled={other == "y"}>"b"</option><option value="c" selected={me == "x"}>"c"</option></select>"#,
        ),
        (
            "rows that are computed",
            &[],
            r#"<select aria-label="n" size={if other == "z" { 2 } else { 1 }} on:change=«LOG><option selected={me == "x"}>"a"</option></select>"#,
        ),
        (
            "one that is off and may be chosen, another, and one of a view",
            &one,
            r#"<select aria-label="n" on:change=LOG><option value="" disabled selected={me == "x"}>"c"</option><option value="a">"a"</option><One x={me} /></select>"#,
        ),
        (
            "the same, where the view may not be there",
            &one,
            r#"<select aria-label="n" on:change=«LOG><option value="" disabled selected={me == "x"}>"c"</option><option value="a">"a"</option>{#if other == "z"}<One x={me} />{/if}</select>"#,
        ),
    ]);
}

/// A radio button that is hidden is chosen by its `<label>`, which is the way most
/// that are styled are made.
#[test]
fn a_radio_button_is_chosen_by_its_label() {
    let tock = [(
        "Tock(x: String)",
        r#"<i><input type="checkbox" aria-label="n" /></i>"#,
    )];
    heard(&[
        (
            "each in a label",
            &[],
            r#"<label><input type="radio" name="p" hidden checked={me == "x"} on:change=LOG />"a"</label><label><input type="radio" name="p" hidden />"b"</label>"#,
        ),
        (
            "each with a label",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=LOG /><label for="a">"t"</label><input type="radio" name="p" aria-label="n" id="b" hidden /><label for="b">"t"</label>"#,
        ),
        (
            "each in a label that is shut by the same",
            &[],
            r#"<label hidden={other == "z"}><input type="radio" name="p" checked={me == "x"} on:change=LOG />"a"</label><label hidden={other == "z"}><input type="radio" name="p" />"b"</label>"#,
        ),
        (
            "each in a set that is shut by the same",
            &[],
            r#"<fieldset disabled={other == "z"}><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=LOG /></fieldset><fieldset disabled={other == "z"}><input type="radio" name="p" aria-label="n" id="b" /></fieldset>"#,
        ),
        (
            "a label of the first alone",
            &[],
            r#"<section hidden={other == "z"}><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" id="b" /></section><label for="a">"t"</label>"#,
        ),
        (
            "a label of each",
            &[],
            r#"<section hidden={other == "z"}><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="n" id="b" /></section><label for="a">"t"</label><label for="b">"t"</label>"#,
        ),
        (
            "a label of the other for some",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><input type="radio" name="p" aria-label="n" id="b" hidden />{#if me != "x"}<label for="b">"t"</label>{/if}"#,
        ),
        (
            "a label of the other that says nothing",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><input type="radio" name="p" aria-label="n" id="b" hidden /><label for="b"><i></i></label>"#,
        ),
        (
            "a label round the other, and another before it",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><label>"t"<input type="checkbox" aria-label="n" id="c" /><input type="radio" name="p" aria-label="n" id="b" hidden /></label>"#,
        ),
        (
            "one that names the form it is in",
            &[],
            r#"<form id="f"><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=LOG /><input type="radio" name="p" aria-label="n" form="f" /></form>"#,
        ),
        (
            "one that names another form",
            &[],
            r#"<form id="g"><p>"a"</p></form><form id="f"><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" form="g" /></form>"#,
        ),
        (
            "a label of the first of two boxes",
            &[],
            r#"<form><label>"t"<input type="checkbox" aria-label="n" id="c" /><input type="checkbox" id="d" aria-label="n" hidden on:change=«LOG /></label>{#if me == "x"}<label for="d">"t"</label>{/if}</form>"#,
        ),
        (
            "each in a label, with what is sent for none",
            &[],
            r#"<label><input type="hidden" name="q" value="0" /><input type="radio" name="p" hidden checked={me == "x"} on:change=LOG />"a"</label><label><input type="hidden" name="q" value="0" /><input type="radio" name="p" hidden />"b"</label>"#,
        ),
        (
            "one that names either of two forms",
            &[],
            r#"{#if other == "z"}<form id="f"><input type="radio" name="p" aria-label="n" /></form>{:else}<form id="f"><p>"a"</p></form>{/if}<input type="radio" name="p" form="f" aria-label="n" checked={me == "x"} on:change=«LOG />"#,
        ),
        (
            "another that may be a box",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type={if other == "z" { "radio" } else { "checkbox" }} name="p" aria-label="n" />"#,
        ),
        (
            "another whose name is computed",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name={other} aria-label="n" />"#,
        ),
        (
            "one alone, and one for some in another form",
            &[],
            r#"<form><input type="radio" name="p" aria-label="n" on:change=LOG /></form><form>{#if me == "x"}<input type="radio" name="p" aria-label="n" />{/if}</form>"#,
        ),
        (
            "each in a label, with a name that is computed",
            &[],
            r#"<label><input type="radio" name="p" id={other} hidden checked={me == "x"} on:change=LOG />"a"</label><label><input type="radio" name="p" id={shared} hidden />"b"</label>"#,
        ),
        (
            "a label of a name that is computed",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><input type="radio" name="p" aria-label="n" id="b" hidden /><label for={other}>"t"</label>"#,
        ),
        (
            "a label of another that may be a box",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><input type={if other == "z" { "radio" } else { "checkbox" }} name="p" aria-label="n" id="b" hidden /><label for="b">"t"</label>"#,
        ),
        (
            "a label of another that may be off",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><input type="radio" name="p" aria-label="n" id="b" disabled={other == "z"} /><label for="b">"t"</label>"#,
        ),
        (
            "a label round the other, after what else it may be of",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><label>"t"<output>"o"</output><input type="radio" name="p" aria-label="n" id="b" hidden /></label>"#,
        ),
        (
            "another that cannot be pressed",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" on:press|prevent={() => { other = "c" }} />"#,
        ),
        (
            "another in a second legend",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><fieldset disabled={other == "z"}><legend>"l"</legend><legend><input type="radio" name="p" aria-label="n" id="b" /></legend></fieldset>"#,
        ),
        (
            "another in a legend",
            &[],
            r#"<fieldset><legend><input type="radio" name="p" aria-label="n" id="b" /></legend><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=LOG /></fieldset>"#,
        ),
        (
            "two in what is not known",
            &[],
            r#"<x-tabs><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" id="b" /></x-tabs>"#,
        ),
        (
            "one that names either of two forms, and one in none",
            &[],
            r#"{#if other == "z"}<form id="f"><p>"z"</p></form>{:else}<form id="f"><p>"a"</p></form>{/if}<input type="radio" name="p" form="f" aria-label="n" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" id="b" />"#,
        ),
        (
            "one that names a form, and one in a form whose name is computed",
            &[],
            r#"<form id={other}>{#if me == "x"}<input type="radio" name="p" aria-label="n" id="b" />{/if}</form><form id="f"><p>"a"</p></form><input type="radio" name="p" form="f" aria-label="n" checked on:change=«LOG />"#,
        ),
        (
            "two that wait on two of one name",
            &[],
            r#"{#each ["a", "z"] as o (o)}<input type="radio" name="p" aria-label="n" disabled={o == "z"} />{#each ["a", "z"] as o (o)}<input type="radio" name="p" aria-label="n" disabled={o == "z"} checked={me == "x"} on:change=«LOG />{/each}{/each}"#,
        ),
        (
            "one that names either of two forms, and one that some have in the second",
            &[],
            r#"{#if other == "z"}<form id="f"><p>"z"</p></form>{:else}<form id="f">{#if me == "x"}<input type="radio" name="p" aria-label="n" id="b" />{/if}</form>{/if}<input type="radio" name="p" form="f" aria-label="n" checked on:change=«LOG />"#,
        ),
        (
            "one in the first legend, and another in the second",
            &[],
            r#"<fieldset disabled={other == "z"}><legend><input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /></legend><legend><input type="radio" name="p" aria-label="n" id="b" /></legend></fieldset>"#,
        ),
        (
            "a label of another, in what nobody opens",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" checked={me == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="n" id="b" hidden /><details><summary hidden>"s"</summary><label for="b">"t"</label></details>"#,
        ),
        (
            "one that is checked, and one of another form for some",
            &[],
            r#"<form><input type="radio" name="p" aria-label="n" id="a" checked on:change=LOG /></form><form>{#if me == "x"}<input type="radio" name="p" aria-label="n" id="b" />{/if}</form>"#,
        ),
        (
            "a label round the other, after a view",
            &tock,
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><label>"t"<Tock x={me} /><input type="radio" name="p" aria-label="n" id="b" hidden /></label>"#,
        ),
        (
            "a label round the other, after an element of its own",
            &[],
            r#"<input type="radio" name="p" aria-label="n" id="a" hidden checked={me == "x"} on:change=«LOG /><label for="a">"t"</label><label>"t"<x-box></x-box><input type="radio" name="p" aria-label="n" id="b" hidden /></label>"#,
        ),
    ]);
}

/// Whoever can use the private one could have used the other.
#[test]
fn what_can_be_used_whenever_another_can_tells_nothing() {
    let task = [(
        "Task(x: String)",
        r#"<p><input type="checkbox" aria-label="n" /></p>"#,
    )];
    let tick = [(
        "Tick()",
        r#"<p><input type="checkbox" aria-label="n" /></p>"#,
    )];
    let tock = [(
        "Tock(x: String)",
        r#"<p>{#if x == "x"}<input type="checkbox" aria-label="n" />{/if}</p>"#,
    )];
    let card = [(
        "Card(x: String)",
        r#"<form on:change=LOG><input type="checkbox" aria-label="n" />{#if x == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
    )];
    heard(&[
        (
            "two tabs of a form",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /></section><section hidden={other != "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "two tabs, and one that is all for some",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /></section><section hidden={other != "z"}>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "two in a set that waits",
            &[],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</fieldset></form>"#,
        ),
        (
            "one beside a set that waits",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" /></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "two in two branches",
            &[],
            r#"<form on:change=«LOG>{#if other == "z"}<input type="checkbox" aria-label="n" />{:else}{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}{/if}</form>"#,
        ),
        (
            "a set whose first child may be a view for some",
            &task,
            r#"<form on:change=LOG><fieldset disabled={other == "z"}>{#if me == "x"}<Task x={me} />{/if}<input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</fieldset></form>"#,
        ),
        (
            "a set whose first child is a view for some, with a legend",
            &[(
                "Task(x: String)",
                r#"<legend><input type="checkbox" aria-label="n" /></legend>"#,
            )],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}>{#if me == "x"}<Task x={me} />{/if}<input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a set whose first child is a view for some, of a view with a legend",
            &[
                ("Task()", r#"<Own />"#),
                (
                    "Own()",
                    r#"<legend><input type="checkbox" aria-label="n" /></legend>"#,
                ),
            ],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}>{#if me == "x"}<Task />{/if}<input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a set whose second legend may be a view for some",
            &[(
                "Task(x: String)",
                r#"<legend><input type="checkbox" aria-label="n" /></legend>"#,
            )],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><legend>"l"</legend><input type="checkbox" aria-label="n" />{#if me == "x"}<Task x={me} />{/if}</fieldset></form>"#,
        ),
        (
            "one that waits itself",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" disabled={other != "z"} />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one that is off, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" disabled />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one of a view, in a tab",
            &tick,
            r#"<form on:change=LOG><section hidden={other == "z"}><Tick />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one that a view may have, in a tab",
            &[(
                "Tick()",
                r#"<p>{#if other == "z"}<input type="checkbox" aria-label="n" />{/if}</p>"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><Tick />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one that a view has for some, in a tab",
            &tock,
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><Tock x={me} /></section></form>"#,
        ),
        (
            "one that a view has for some, outside the tab",
            &tock,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /></section><Tock x={me} /></form>"#,
        ),
        (
            "a label of one for some, outside the tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id="c" disabled={me == "x"} /></section></form><label for="c">"t"</label>"#,
        ),
        (
            "a label of one that a view has for some, outside the tab",
            &[
                (
                    "Tock(x: String)",
                    r#"<p><input type="checkbox" aria-label="n" id="a" disabled={x == "x"} /></p>"#,
                ),
                ("Mark(i: String)", r#"<label for={i}>"t"</label>"#),
            ],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><Tock x={me} /></section></form><Mark i={shared} />"#,
        ),
        (
            "a label of each, outside the tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="b" /><input type="checkbox" aria-label="n" id="c" disabled={me == "x"} /></section></form><label for="b">"t"</label><label for="c">"t"</label>"#,
        ),
        (
            "a list of one option, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><select aria-label="n"><option value="a">"a"</option></select>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "a list of two, in a tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><select aria-label="n"><option value="a">"a"</option><option value="b">"b"</option></select>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "what may be a button, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type={if other == "z" { "text" } else { "button" }} aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "two in a tab of what is not known",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><x-box><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</x-box></section></form>"#,
        ),
        (
            "two in a view that is in a set that waits",
            &card,
            r#"<fieldset disabled={other == "z"}><Card x={me} /></fieldset>"#,
        ),
        (
            "two in a tab of a view, in what is not known",
            &[(
                "Card(x: String)",
                r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if x == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
            )],
            r#"<x-box><Card x={me} /></x-box>"#,
        ),
        (
            "a set whose first child may be a block",
            &[],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}>{#if me == "x"}<p><input type="checkbox" aria-label="n" /></p>{/if}<input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a set whose legend is for some",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}>{#if me == "x"}<legend><input type="checkbox" aria-label="n" /></legend>{/if}<input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a box in the legend that opens the rest",
            &[],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><legend><input type="checkbox" aria-label="n" /></legend>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</fieldset></form>"#,
        ),
        (
            "a box in the legend of a set that is off for some",
            &[],
            r#"<form on:change=LOG><fieldset disabled={me == "x"}><legend><input type="checkbox" aria-label="n" /></legend><input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a box in what is no legend, in a set that is off for some",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={me == "x"}><legend>"l"</legend><legend><input type="checkbox" aria-label="n" /></legend></fieldset></form>"#,
        ),
        (
            "a box in a legend that comes after what a view may have",
            &[("Task()", r#"<legend>"l"</legend>"#)],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><Task /><legend><input type="checkbox" aria-label="n" /></legend></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a box in a legend that comes after a view with none",
            &[("Task()", r#"<p>"l"</p>"#)],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><Task /><legend><input type="checkbox" aria-label="n" /></legend></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a box in the legend of a set that is hidden",
            &[],
            r#"<form on:change=«LOG><fieldset hidden={other == "z"}><legend><input type="checkbox" aria-label="n" /></legend></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a list with a label outside the tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><select aria-label="n" id="q"><option value="a">"a"</option><option value="b">"b"</option></select></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="q">"t"</label>"#,
        ),
        (
            "a list that waits, with a label outside",
            &[],
            r#"<form on:change=«LOG><section inert={other == "z"}><select aria-label="n" id="q"><option value="a">"a"</option><option value="b">"b"</option></select></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="q">"t"</label>"#,
        ),
        (
            "a box with a label outside the tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="q" /></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="q">"t"</label>"#,
        ),
        (
            "a box with a label outside the tab, and its keys",
            &[],
            r#"<form on:keydown=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="q" /></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="q">"t"</label>"#,
        ),
        (
            "a list and one for some, each with a label outside the tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><select aria-label="n" id="q"><option value="a">"a"</option><option value="b">"b"</option></select><input type="checkbox" aria-label="n" id="c" disabled={me == "x"} /></section></form><label for="q">"t"</label><label for="c">"t"</label>"#,
        ),
        (
            "a list, and one for some with a label outside the tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><select aria-label="n" id="q"><option value="a">"a"</option><option value="b">"b"</option></select><select aria-label="n" id="c" disabled={me == "x"}><option value="a">"a"</option><option value="b">"b"</option></select></section></form><label for="c">"t"</label>"#,
        ),
    ]);
}

/// That Enter in a field submits its form too tells nothing where a button does.
#[test]
fn a_button_that_can_be_pressed_whenever_a_field_can_be_used() {
    let save = [("Save()", r#"<p><button>"b"</button></p>"#)];
    let tock = [(
        "Tock(x: String)",
        r#"<p>{#if x == "x"}<input aria-label="n" />{/if}</p>"#,
    )];
    let card = [(
        "Card(x: String)",
        r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" /><button>"b"</button></form>{#if x == "x"}<button form="f">"s"</button>{/if}"#,
    )];
    heard(&[
        (
            "a set that waits, round the form",
            &[],
            r#"<fieldset disabled={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<button>"b"</button></form></fieldset>"#,
        ),
        (
            "a drawer with its button beside the form",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><button form="f">"s"</button></section>"#,
        ),
        (
            "a drawer with its button in a view",
            &save,
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<Save /></form></section>"#,
        ),
        (
            "a drawer, and a field outside it for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" /></form><button form="f">"s"</button></section>{#if me == "x"}<input form="f" aria-label="n" />{/if}"#,
        ),
        (
            "a field for some, and a button in a tab",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}<section hidden={other == "z"}><button>"b"</button></section></form>"#,
        ),
        (
            "a field of a view for some, and a button in a tab",
            &tock,
            r#"<form id="f" on:submit|prevent=«LOG><Tock x={me} /><section hidden={other == "z"}><button>"b"</button></section></form>"#,
        ),
        (
            "a button for some, and a button in a tab",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><input aria-label="n" /><button>"b"</button></section>{#if me == "x"}<button>"b"</button>{/if}</form>"#,
        ),
        (
            "two buttons in a tab, one for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><section hidden={other == "z"}><input aria-label="n" /><button>"b"</button>{#if me == "x"}<button>"b"</button>{/if}</section></form>"#,
        ),
        (
            "a tab with a button of another form",
            &[],
            r#"<form id="g"></form><section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><button form="g">"s"</button></section>"#,
        ),
        (
            "a tab with a button that names one that is computed",
            &[],
            r#"<section hidden={other == "z"}><form id={shared} on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><button form={other}>"s"</button></section>"#,
        ),
        (
            "a tab with a button of the same computed name",
            &[],
            r#"<section hidden={other == "z"}><form id={shared} on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><button form={shared}>"s"</button></section>"#,
        ),
        (
            "a view in a tab, with a button for some beside its form",
            &card,
            r#"<section hidden={other == "z"}><Card x={me} /></section>"#,
        ),
        (
            "a field outside a tab whose first button is off for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input aria-label="n" /><section hidden={other == "z"}><button disabled={me == "x"}>"a"</button><button>"b"</button></section></form>"#,
        ),
        (
            "a field elsewhere for some, and a button in a tab",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><button>"b"</button></section></form>{#if me == "x"}<input form="f" aria-label="n" />{/if}"#,
        ),
        (
            "a drawer with two buttons beside its form, one for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" /></form><button form="f">"s"</button>{#if me == "x"}<button form="f">"s"</button>{/if}</section>"#,
        ),
        (
            "a tab whose button may be off, that a field outside it submits",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}<section hidden={other == "z"}><button disabled={other != "z"}>"s"</button></section></form>"#,
        ),
    ]);
}

/// What is written the same names the same, and what names nothing tells nothing.
#[test]
fn a_name_that_is_computed_is_what_it_is_written_as() {
    let task = [(
        "Task(x: String)",
        r#"<label><input type="checkbox" aria-label="n" id={"t-{x}"} checked={x == "x"} />"b"</label>"#,
    )];
    let mark = [("Mark(i: String)", r#"<label for={i}>"t"</label>"#)];
    let pair = [(
        "Pair(x: String)",
        r#"<input type="radio" name={"p-{x}"} aria-label="n" checked={x == "x"} on:change=LOG /><input type="radio" name={"p-{x}"} aria-label="n" />"#,
    )];
    heard(&[
        (
            "boxes in labels, in a tab",
            &[],
            r#"<section hidden={other == "z"}><form on:change=LOG><label><input type="checkbox" aria-label="n" />"a"</label><label><input type="checkbox" aria-label="n" id={shared} disabled={me == "x"} />"b"</label></form></section>"#,
        ),
        (
            "the same as a view",
            &task,
            r#"<section hidden={other == "z"}><form on:change=LOG><label><input type="checkbox" aria-label="n" />"a"</label><Task x={me} /></form></section>"#,
        ),
        (
            "a hidden box in a view, and its label",
            &[(
                "Task(x: String)",
                r#"<form on:change=LOG><label for={"t-{x}"}>"b"</label><input type="checkbox" aria-label="n" id={"t-{x}"} hidden /></form>"#,
            )],
            r#"<Task x={me} />"#,
        ),
        (
            "a hidden box in a view, and the label of another",
            &[(
                "Task(x: String)",
                r#"<form on:change=«LOG><label for={"u-{x}"}>"b"</label><input type="checkbox" aria-label="n" id={"t-{x}"} hidden /></form>"#,
            )],
            r#"<Task x={me} />"#,
        ),
        (
            "a hidden box in a view, that its label may be around",
            &[(
                "Task(x: String)",
                r#"<form on:change=LOG><label>{#if other == "z"}<input type="checkbox" aria-label="n" />{/if}<input type="checkbox" aria-label="n" id={"t-{x}"} hidden />"b"</label></form>"#,
            )],
            r#"<Task x={me} />"#,
        ),
        (
            "a label of it outside the tab",
            &[],
            r#"<section hidden={other == "z"}><form on:change=«LOG><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={shared} disabled={me == "x"} /></form></section><label for={shared}>"t"</label>"#,
        ),
        (
            "a label of what may be it, outside the tab",
            &[],
            r#"<section hidden={other == "z"}><form on:change=«LOG><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={if other == "z" { "a" } else { "b" }} disabled={me == "x"} /></form></section><label for={shared}>"t"</label>"#,
        ),
        (
            "a label in a view, of what may be it",
            &mark,
            r#"<section hidden={other == "z"}><form on:change=«LOG><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" id="a" />{/if}</form></section><Mark i={shared} />"#,
        ),
        (
            "radio buttons of one computed name",
            &[],
            r#"<input type="radio" name={shared} aria-label="n" checked={me == "x"} on:change=LOG /><input type="radio" name={shared} aria-label="n" />"#,
        ),
        (
            "radio buttons of two",
            &[],
            r#"<input type="radio" name={shared} aria-label="n" checked={me == "x"} on:change=«LOG /><input type="radio" name={other} aria-label="n" />"#,
        ),
        (
            "radio buttons whose name has a part that is computed",
            &pair,
            r#"<Pair x={me} />"#,
        ),
        (
            "radio buttons of two such names",
            &[(
                "Pair(x: String)",
                r#"<input type="radio" name={"p-{x}"} aria-label="n" checked={x == "x"} on:change=«LOG /><input type="radio" name={"q-{x}"} aria-label="n" />"#,
            )],
            r#"<Pair x={me} />"#,
        ),
        (
            "radio buttons whose names a call makes",
            &[],
            r#"<input type="radio" name={if shared == "a" { "p" } else { "q" }} aria-label="n" checked={me == "x"} on:change=«LOG /><input type="radio" name={if shared == "b" { "p" } else { "r" }} aria-label="n" />"#,
        ),
    ]);
}

/// A label in a popover is there no more than what it is of.
#[test]
fn what_is_shut_with_its_form_is_not_outside_it() {
    heard(&[
        (
            "a form that is a popover",
            &[],
            r#"<button type="button" popovertarget="f">"o"</button><form id="f" popover on:change=LOG><label><input type="checkbox" aria-label="n" />"a"</label>{#if me == "x"}<label><input type="checkbox" aria-label="n" />"b"</label>{/if}</form>"#,
        ),
        (
            "a card that is one",
            &[],
            r#"<button type="button" popovertarget="f">"o"</button><div id="f" popover role="button" tabindex="0" aria-label="n" on:press=LOG><b>"t"</b>{#if me == "x"}<label><input type="checkbox" aria-label="n" />"b"</label>{/if}</div>"#,
        ),
        (
            "a form that nobody opens, and a label outside it",
            &[],
            r#"<form id="f" popover on:change=«LOG><input type="checkbox" aria-label="n" id="c" /></form>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
    ]);
}

/// A `disabled` `<fieldset>` leaves a link and a text that can be edited on, a
/// `|stop` keeps a change from what is around it, an `accesskey` works on what is
/// hidden, and a radio button that is alone changes once.
#[test]
fn what_is_not_used_alike_stands_for_nothing() {
    let note = [(
        "Note(x: String)",
        r#"<p><div contenteditable="true" tabindex="0" role="textbox" aria-label="n"></div></p>"#,
    )];
    let tick = [(
        "Tick()",
        r#"<p on:change|stop={() => { other = "b" }} role="button" tabindex="0"><input type="checkbox" aria-label="n" /></p>"#,
    )];
    let pin = [(
        "Pin(x: String)",
        r#"<p><input type="checkbox" aria-label="n" accesskey="p" /></p>"#,
    )];
    let head = [("Head()", r#"<summary>"s"</summary>"#)];
    let name = [("Name(x: String)", r#"<p><input aria-label="n" /></p>"#)];
    heard(&[
        (
            "a button of another form, in a tab",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button form="g">"b"</button>{#if me == "x"}<button>"b"</button>{/if}</form></section><form id="g"><p>"g"</p></form>"#,
        ),
        (
            "a text to edit in a set that waits",
            &[],
            r#"<form on:input=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<div contenteditable="true" tabindex="0" role="textbox" aria-label="n"></div>{/if}</fieldset></form>"#,
        ),
        (
            "a text to edit in a tab",
            &[],
            r#"<form on:input=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<div contenteditable="true" tabindex="0" role="textbox" aria-label="n"></div>{/if}</section></form>"#,
        ),
        (
            "one in a view in a set that waits",
            &note,
            r#"<form on:input=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Note x={me} />{/if}</fieldset></form>"#,
        ),
        (
            "one in a view of a view",
            &[
                ("Note(x: String)", r#"<Text x={x} />"#),
                (
                    "Text(x: String)",
                    r#"<p><div contenteditable="true" tabindex="0" role="textbox" aria-label="n"></div></p>"#,
                ),
            ],
            r#"<form on:input=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Note x={me} />{/if}</fieldset></form>"#,
        ),
        (
            "one in a form of a view that is in one",
            &[(
                "Card(x: String)",
                r#"<form on:input=«LOG><input type="checkbox" aria-label="n" />{#if x == "x"}<div contenteditable="true" tabindex="0" role="textbox" aria-label="n"></div>{/if}</form>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Card x={me} /></fieldset>"#,
        ),
        (
            "a link in a set that waits, and its keys",
            &[],
            r#"<form on:keydown=«LOG><fieldset disabled={other == "z"}><input aria-label="n" />{#if me == "x"}<a href="/P">"a"</a>{/if}</fieldset></form>"#,
        ),
        (
            "one in a form of a view that is in one, and its keys",
            &[(
                "Card(x: String)",
                r#"<form on:keydown=«LOG><input aria-label="n" />{#if x == "x"}<a href="/P">"a"</a>{/if}</form>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Card x={me} /></fieldset>"#,
        ),
        (
            "one that stops its change",
            &[],
            r#"<form on:change=«LOG><label on:change|stop={() => { other = "b" }}><input type="checkbox" aria-label="n" />"a"</label>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "one in a view that does, in a tab",
            &tick,
            r#"<form on:change=«LOG><section hidden={other == "z"}><Tick />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one deep in what stops it, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><div on:change|stop={() => { other = "b" }} role="group" tabindex="0"><p><input type="checkbox" aria-label="n" /></p></div>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "a button that is always there, beside a key",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><button>"b"</button></form>{#if me == "x"}<button form="f">"b"</button>{/if}<button type="button" accesskey="k">"k"</button>"#,
        ),
        (
            "one stopped where it is heard, in a tab",
            &[],
            r#"<form on:change|stop=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "a list in a set that waits",
            &[],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<select aria-label="n"><option>"a"</option><option>"b"</option></select>{/if}</fieldset></form>"#,
        ),
        (
            "a view that starts with a legend, in a set that waits, and one beside that",
            &[(
                "Tick()",
                r#"<legend>"l"</legend><p><input type="checkbox" aria-label="n" /></p>"#,
            )],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><Tick /></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "one in a legend that is not always the first, and one beside its set",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}>{#if other == "z"}<legend>"l"</legend>{/if}<legend><input type="checkbox" aria-label="n" /></legend></fieldset>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a view in what stops it, in a tab",
            &[(
                "Tick()",
                r#"<p><input type="checkbox" aria-label="n" /></p>"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label on:change|stop={() => { other = "b" }}>"a"<Tick /></label>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one that is changed by a key, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="p" />{/if}</section></form>"#,
        ),
        (
            "one in a view that is, in a tab",
            &pin,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Pin x={me} />{/if}</section></form>"#,
        ),
        (
            "a button that is pressed by a key, in a form that is shut",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>"b"</button>{#if me == "x"}<button accesskey="p">"p"</button>{/if}</form></section>"#,
        ),
        (
            "one in a view that is, in a form that is shut",
            &[(
                "Pin(x: String)",
                r#"<p><button accesskey="p">"p"</button></p>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>"b"</button>{#if me == "x"}<Pin x={me} />{/if}</form></section>"#,
        ),
        (
            "one in a view that is not, in a form that is shut",
            &[("Pin(x: String)", r#"<p><button>"p"</button></p>"#)],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button>"b"</button>{#if me == "x"}<Pin x={me} />{/if}</form></section>"#,
        ),
        (
            "a box by a label that waits, by an id of its reader",
            &[],
            r#"<input type="checkbox" id={me} aria-label="n" hidden on:change=«LOG />{#if other == "b"}<label for={me}>"a"</label>{/if}"#,
        ),
        (
            "one by a label of another id of its reader",
            &[],
            r#"<input type="checkbox" id={me} aria-label="n" hidden on:change=«LOG />{#if other == "b"}<label for={shared}>"a"</label>{/if}"#,
        ),
        (
            "a radio button that is alone, in a tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "two of a group, in a tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" /><input type="radio" name="p" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "two of which one is chosen for some, in a tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" checked={me == "x"} /><input type="radio" name="p" aria-label="n" checked={me != "x"} />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "boxes that wait each",
            &[],
            r#"<form on:change=LOG><input type="checkbox" aria-label="n" disabled={other == "z"} /><p hidden={me == "x"}><input type="checkbox" aria-label="n" disabled={other == "z"} /></p></form>"#,
        ),
        (
            "boxes that wait each, for something else",
            &[],
            r#"<form on:change=«LOG><input type="checkbox" aria-label="n" disabled={other == "z"} /><p hidden={me == "x"}><input type="checkbox" aria-label="n" disabled={other == "b"} /></p></form>"#,
        ),
        (
            "one that stops its keys, in a tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><p on:keydown|stop={() => { other = "b" }} role="button" tabindex="0"><input type="checkbox" aria-label="n" /></p>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one that hears its change, in a tab",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><label on:change={() => { other = "b" }}><input type="checkbox" aria-label="n" />"a"</label>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "boxes that are hidden each",
            &[],
            r#"<form on:change=LOG><input type="checkbox" aria-label="n" hidden={other == "z"} /><p hidden={me == "x"}><input type="checkbox" aria-label="n" hidden={other == "z"} /></p></form>"#,
        ),
        (
            "boxes that are inert each",
            &[],
            r#"<form on:change=LOG><input type="checkbox" aria-label="n" inert={other == "z"} /><p hidden={me == "x"}><input type="checkbox" aria-label="n" inert={other == "z"} /></p></form>"#,
        ),
        (
            "a view that shows a summary, in a menu that has one",
            &head,
            r#"<form on:change=LOG><details><Head /><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</details></form>"#,
        ),
        (
            "a summary before the legend of a set that waits",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><summary>"s"</summary><legend>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}"l"</legend><input type="checkbox" aria-label="n" /></fieldset></form>"#,
        ),
        (
            "a label round a tab, with a field for some before the box",
            &[],
            r#"<form on:change=«LOG><label>"a"<section hidden={other == "z"}>{#if me == "x"}<input aria-label="n" />{/if}<input type="checkbox" aria-label="n" /></section></label></form>"#,
        ),
        (
            "a label round a tab, with a view for some before the box",
            &name,
            r#"<form on:change=«LOG><label>"a"<section hidden={other == "z"}>{#if me == "x"}<Name x={me} />{/if}<input type="checkbox" aria-label="n" /></section></label></form>"#,
        ),
        (
            "a label round a tab, with a view that has one for some",
            &[(
                "Name(x: String)",
                r#"<p>{#if x == "x"}<input aria-label="n" />{/if}</p>"#,
            )],
            r#"<form on:change=«LOG><label>"a"<section hidden={other == "z"}><Name x={me} /><input type="checkbox" aria-label="n" /></section></label></form>"#,
        ),
        (
            "a label round a tab, with a text of a view for some before the box",
            &[("Name(x: String)", r#"<b>"a"</b>"#)],
            r#"<form on:change=LOG><label>"a"<section hidden={other == "z"}>{#if me == "x"}<Name x={me} />{/if}<input type="checkbox" aria-label="n" /></section></label></form>"#,
        ),
        (
            "a label round a tab",
            &[],
            r#"<form on:change=LOG><label>"a"<section hidden={other == "z"}><input aria-label="n" /><input type="checkbox" aria-label="n" /></section></label></form>"#,
        ),
    ]);
}

/// Whether it asks at all decides that it is sent.
#[test]
fn what_a_form_asks_of_a_field_nobody_can_fill_in_tells() {
    let field = [(
        "Field(x: String)",
        r#"<p><input aria-label="n" required={x == "x"} /></p>"#,
    )];
    heard(&[
        (
            "a field that is required of some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required={me == "x"} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "one in a tab, by a view",
            &field,
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><Field x={me} /></section><button>"b"</button></form>"#,
        ),
        (
            "one that some can only read",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required readonly={me == "x"} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "one with a pattern for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" value="1" pattern={if me == "x" { "a" } else { "1" }} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "a number with a least for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input type="number" aria-label="n" value="1" min={if me == "x" { "2" } else { "1" }} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "a field that is seen, required of some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" required={me == "x"} /><button>"b"</button></form>"#,
        ),
        (
            "a radio button that is off, and another for some that is hidden",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}<button>"b"</button></form>"#,
        ),
        (
            "a radio button that is off, and another that anybody has",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required disabled /><input type="radio" name="p" aria-label="n" />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}<button>"b"</button></form>"#,
        ),
    ]);
}

/// A label gives a field the focus, where that can have it, and changes nothing.
#[test]
fn a_label_changes_a_box_and_not_what_is_typed() {
    heard(&[
        (
            "a label of a field, and one of a box for some",
            &[],
            r#"<form hidden on:change=«LOG><input id="q" aria-label="n" /><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of a list, and one of a box for some",
            &[],
            r#"<form hidden on:change=«LOG><select aria-label="n" id="q"><option value="a">"a"</option><option value="b">"b"</option></select><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of a range, and one of a box for some",
            &[],
            r#"<form hidden on:change=«LOG><input type="range" id="q" aria-label="n" /><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of a radio button, and one of a box for some",
            &[],
            r#"<form hidden on:change=LOG><input type="radio" name="p" aria-label="n" id="q" /><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of what may be a box, and one of a box for some",
            &[],
            r#"<form hidden on:change=«LOG><input type={if other == "z" { "text" } else { "checkbox" }} id="q" aria-label="n" /><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label for some of a file",
            &[],
            r#"<div role="button" tabindex="0" aria-label="n" on:change=«LOG hidden><input type="checkbox" aria-label="n" /><input type="file" id="q" aria-label="n" /></div>{#if me == "x"}<label for="q">"t"</label>{/if}"#,
        ),
        (
            "a label for some of a colour",
            &[],
            r#"<form hidden on:change=«LOG><input type="checkbox" aria-label="n" /><input type="color" id="q" aria-label="n" /></form>{#if me == "x"}<label for="q">"t"</label>{/if}"#,
        ),
        (
            "a label of a colour, and one of a box for some",
            &[],
            r#"<form hidden on:change=«LOG><input type="color" id="q" aria-label="n" /><input type="checkbox" aria-label="n" id="c" /></form><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label for some of a field",
            &[],
            r#"<form hidden on:change=LOG><input id="q" aria-label="n" /></form>{#if me == "x"}<label for="q">"t"</label>{/if}"#,
        ),
        (
            "a label for some of what may be a box",
            &[],
            r#"<form hidden on:change=«LOG><input type="checkbox" aria-label="n" /><input type={if other == "z" { "text" } else { "checkbox" }} id="q" aria-label="n" /></form>{#if me == "x"}<label for="q">"t"</label>{/if}"#,
        ),
    ]);
}

/// Nothing is pressed by a label of a link, or of a group.
#[test]
fn a_label_presses_a_control_and_no_link() {
    heard(&[
        (
            "a label of a link, and one of a box for some",
            &[],
            r#"<div hidden role="button" tabindex="0" aria-label="n" on:press=«LOG>"c"<a id="q" href="/P">"m"</a><input type="checkbox" aria-label="n" id="c" /></div><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of a group, and one of a box for some",
            &[],
            r#"<div hidden role="button" tabindex="0" aria-label="n" on:press=«LOG>"c"<div id="q" tabindex="0">"m"</div><input type="checkbox" aria-label="n" id="c" /></div><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of a button, and one of a box for some",
            &[],
            r#"<div hidden role="button" tabindex="0" aria-label="n" on:press=LOG>"c"<button type="button" id="q">"m"</button><input type="checkbox" aria-label="n" id="c" /></div><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
        (
            "a label of what may be sent and not shown, and one of a box for some",
            &[],
            r#"<div hidden role="button" tabindex="0" aria-label="n" on:press=«LOG>"c"<input type={if other == "z" { "hidden" } else { "button" }} value="v" id="q" aria-label="n" /><input type="checkbox" aria-label="n" id="c" /></div><label for="q">"t"</label>{#if me == "x"}<label for="c">"t"</label>{/if}"#,
        ),
    ]);
}

/// So who has the label is told.
#[test]
fn a_label_of_what_opens_something_opens_it() {
    heard(&[
        (
            "of a button that nobody sees",
            &[],
            r#"<button type="button" id="o" popovertarget="m" hidden>"o"</button><div id="m" popover><button type="button" on:press=«LOG>"g"</button></div>{#if me == "x"}<label for="o">"t"</label>{/if}"#,
        ),
        (
            "of one in a tab",
            &[],
            r#"<section hidden={other == "z"}><button type="button" id="o" popovertarget="m">"o"</button></section><div id="m" popover><button type="button" on:press=«LOG>"g"</button></div>{#if me == "x"}<label for="o">"t"</label>{/if}"#,
        ),
        (
            "of one by its command",
            &[],
            r#"<button type="button" id="o" commandfor="m" command="show-popover" hidden>"o"</button><div id="m" popover><button type="button" on:press=«LOG>"g"</button></div>{#if me == "x"}<label for="o">"t"</label>{/if}"#,
        ),
        (
            "of one that anyone sees",
            &[],
            r#"<button type="button" id="o" popovertarget="m">"o"</button><div id="m" popover><button type="button" on:press=LOG>"g"</button></div>{#if me == "x"}<label for="o">"t"</label>{/if}"#,
        ),
        (
            "for anyone, of a button that nobody sees",
            &[],
            r#"<button type="button" id="o" popovertarget="m" hidden>"o"</button><div id="m" popover><button type="button" on:press=LOG>"g"</button></div><label for="o">"t"</label>"#,
        ),
    ]);
}

/// A browser opens the box it has for one.
#[test]
fn enter_in_a_colour_submits_nothing() {
    heard(&[
        (
            "a colour outside, and a field for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG><button>"b"</button></form><input type="color" form="f" aria-label="n" />{#if me == "x"}<input form="f" aria-label="n" />{/if}"#,
        ),
        (
            "a field outside, and another for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG><button>"b"</button></form><input form="f" aria-label="n" />{#if me == "x"}<input form="f" aria-label="n" />{/if}"#,
        ),
    ]);
}

/// Any other field that is `disabled` is asked for nothing.
#[test]
fn a_group_asks_for_a_radio_button_though_that_is_off() {
    heard(&[
        (
            "and nobody can choose the other",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled={me == "x"} /><input type="radio" name="p" aria-label="n" hidden /><button>"b"</button></form>"#,
        ),
        (
            "and anyone can choose the other",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required disabled={me == "x"} /><input type="radio" name="p" aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "and the other may be hidden",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled={me == "x"} /><input type="radio" name="p" aria-label="n" hidden={other == "z"} /><button>"b"</button></form>"#,
        ),
        (
            "and it is one of a set that is off for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={me == "x"}><input type="radio" name="p" aria-label="n" required /></fieldset><input type="radio" name="p" aria-label="n" hidden /><button>"b"</button></form>"#,
        ),
        (
            "and the other is of another form",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled={me == "x"} /><input type="radio" name="p" aria-label="n" hidden /><button>"b"</button></form><form><input type="radio" name="p" aria-label="n" /></form>"#,
        ),
        (
            "and the other is of another group",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled={me == "x"} /><input type="radio" name="p" aria-label="n" hidden /><input type="radio" name="q" aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "and it is off for everyone at once",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required disabled={other == "z"} /><input type="radio" name="p" aria-label="n" disabled={other == "z"} /><button>"b"</button></form>"#,
        ),
        (
            "and it is a box",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="checkbox" aria-label="n" required disabled={me == "x"} /><button>"b"</button></form>"#,
        ),
    ]);
}

/// Of radio buttons that are `disabled`, a form asks for one only where another of
/// their group is on.
#[test]
fn a_group_that_is_off_together_is_asked_for_nothing() {
    let two = [(
        "Two(x: String)",
        r#"<p hidden><input type="radio" name="p" value="b" aria-label="b" /></p>"#,
    )];
    heard(&[
        (
            "plans in a set that waits",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><label><input type="radio" name="p" value="x" required checked={me == "x"} />"x"</label><label><input type="radio" name="p" value="y" required checked={me == "y"} />"y"</label></fieldset><button disabled={other == "z"}>"b"</button></form>"#,
        ),
        (
            "plans that wait each",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><label><input type="radio" name="p" value="x" required checked={me == "x"} disabled={other == "z"} />"x"</label><label><input type="radio" name="p" value="y" required checked={me == "y"} disabled={other == "z"} />"y"</label><button disabled={other == "z"}>"b"</button></form>"#,
        ),
        (
            "one for some, in a set that waits",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><label><input type="radio" name="p" value="x" required />"x"</label><label><input type="radio" name="p" value="y" required />"y"</label>{#if me == "x"}<label><input type="radio" name="p" value="z" required />"z"</label>{/if}</fieldset><button>"b"</button></form>"#,
        ),
        (
            "plans that are off for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><label><input type="radio" name="p" value="x" required disabled={me == "x"} />"x"</label><label><input type="radio" name="p" value="y" required disabled={me == "x"} />"y"</label><button>"b"</button></form>"#,
        ),
        (
            "one that waits, and one for some that does not",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><label><input type="radio" name="p" value="x" required disabled={other == "z"} />"x"</label>{#if me == "x"}<label><input type="radio" name="p" value="y" required />"y"</label>{/if}<button>"b"</button></form>"#,
        ),
        (
            "one that waits, and one for something else",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><label><input type="radio" name="p" value="x" required disabled={other == "z"} />"x"</label><input type="radio" name="p" aria-label="n" hidden={me == "x"} disabled={other == "c"} /><button>"b"</button></form>"#,
        ),
        (
            "one that is off, and one that is chosen by a label for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><label><input type="radio" name="p" value="x" required disabled />"x"</label><input type="radio" name="p" id="r" aria-label="n" hidden />{#if me == "x"}<label for="r">"r"</label>{/if}<button>"b"</button></form>"#,
        ),
        (
            "one that is off, and one that is chosen by a label for all",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><label><input type="radio" name="p" value="x" required disabled />"x"</label><input type="radio" name="p" id="r" aria-label="n" hidden /><label for="r">"r"</label>{#if me == "x"}<label for="r">"r"</label>{/if}<button>"b"</button></form>"#,
        ),
        (
            "one that is on, and one of a view that some see",
            &two,
            r#"<form id="f" on:submit|prevent=LOG><label><input type="radio" name="p" value="x" required />"x"</label>{#if me == "x"}<Two x={me} />{/if}<button>"b"</button></form>"#,
        ),
        (
            "one that waits, and one of a view that some see",
            &two,
            r#"<form id="f" on:submit|prevent=«LOG><label><input type="radio" name="p" value="x" required disabled />"x"</label>{#if me == "x"}<Two x={me} />{/if}<button>"b"</button></form>"#,
        ),
        (
            "one in what may not be the first legend, and one for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><fieldset disabled={other == "c"}>{#if other == "c"}<legend>"o"</legend>{/if}<legend><label><input type="radio" name="p" value="x" required />"x"</label></legend></fieldset><span hidden>{#if me == "x"}<label><input type="radio" name="p" value="y" />"y"</label>{/if}</span></fieldset><button>"b"</button></form>"#,
        ),
        (
            "one in the first legend, and one for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><fieldset disabled={other == "c"}><legend><label><input type="radio" name="p" value="x" required />"x"</label></legend></fieldset><span hidden>{#if me == "x"}<label><input type="radio" name="p" value="y" />"y"</label>{/if}</span></fieldset><button>"b"</button></form>"#,
        ),
        (
            "a box that is off, and another of its name",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="checkbox" name="p" aria-label="n" required disabled /><p hidden={me == "x"}><input type="checkbox" name="p" aria-label="n" /></p><button>"b"</button></form>"#,
        ),
    ]);
}

/// What nobody sees is sent as it is by an `accesskey` as by a button elsewhere.
#[test]
fn a_key_works_on_what_is_hidden() {
    let own = [(
        "Own(x: String)",
        r#"{#if x == "x"}<option value="c" accesskey="c">"c"</option>{/if}"#,
    )];
    let wk = [(
        "Wk(v: String)",
        r#"<input aria-label="n" required value={if v == "x" { "a" } else { "" }} /><button id="b">"b"</button><label for="b" accesskey="s">"b"</label>"#,
    )];
    let wz = [(
        "Wz(v: String)",
        r#"<option value="a">"a"</option><option value="b">"b"</option>{#if v == "x"}<option value="c" accesskey="a">"c"</option>{/if}"#,
    )];
    heard(&[
        (
            "a form in a tab whose button has one",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required value={if me == "x" { "a" } else { "" }} /><button accesskey="s">"b"</button></form></section>"#,
        ),
        (
            "one whose button has a label with one",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required value={if me == "x" { "a" } else { "" }} /><button id="b">"b"</button><label for="b" accesskey="s">"b"</label></form></section>"#,
        ),
        (
            "one that asks for it of some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required={me == "x"} /><button accesskey="s">"b"</button></form></section>"#,
        ),
        (
            "one that is hidden itself",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG><input aria-label="n" required value={if me == "x" { "a" } else { "" }} /><button accesskey="s">"b"</button></form>"#,
        ),
        (
            "one with a button beside it that has one",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input aria-label="n" required value={if me == "x" { "a" } else { "" }} /></form><button form="f" accesskey="s">"b"</button></section>"#,
        ),
        (
            "one that is seen",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" required value={if me == "x" { "a" } else { "" }} /><button accesskey="s">"b"</button></form>"#,
        ),
        (
            "one with nothing of its reader in it",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input aria-label="n" required /><button accesskey="s">"b"</button></form></section>"#,
        ),
        (
            "a list that waits, with an option for some that has one",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=«LOG><option value="a">"a"</option><option value="b">"b"</option>{#if me == "x"}<option value="c" accesskey="c">"c"</option>{/if}</select>"#,
        ),
        (
            "a list that anyone can use, with such an option",
            &[],
            r#"<select aria-label="n" on:change=LOG><option value="a">"a"</option><option value="b">"b"</option>{#if me == "x"}<option value="c" accesskey="c">"c"</option>{/if}</select>"#,
        ),
        (
            "a list that waits, with an option for all that has one",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=LOG><option value="a">"a"</option><option value="b">"b"</option><option value="c" accesskey="c">"c"</option></select>"#,
        ),
        (
            "a list in a tab, with an option for some that has one",
            &[],
            r#"<section hidden={other == "z"}><form on:change=«LOG><select aria-label="n"><option value="a">"a"</option><option value="b">"b"</option>{#if me == "x"}<option value="c" accesskey="c">"c"</option>{/if}</select></form></section>"#,
        ),
        (
            "a list in a tab, with an option of a view for some that has one",
            &own,
            r#"<section hidden={other == "z"}><form on:change=«LOG><select aria-label="n"><option value="a">"a"</option><option value="b">"b"</option><Own x={me} /></select></form></section>"#,
        ),
        (
            "a list of a view in a tab, with such an option",
            &[(
                "Own(x: String)",
                r#"<p><select aria-label="n"><option value="a">"a"</option><option value="b">"b"</option>{#if x == "x"}<option value="c" accesskey="c">"c"</option>{/if}</select></p>"#,
            )],
            r#"<section hidden={other == "z"}><form on:change=«LOG><Own x={me} /></form></section>"#,
        ),
        (
            "a box for some in a tab, and a link with one elsewhere",
            &[],
            r#"<a href="/P" accesskey="k">"s"</a><form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "a box for some in a tab, and a label with one elsewhere",
            &[],
            r#"<label for="q" accesskey="k">"s"</label><form on:change=LOG><section hidden={other == "z"}><input type="checkbox" id="q" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "one in a view, whose button has a label with one",
            &wk,
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Wk v={me} /></form></section>"#,
        ),
        (
            "one in a view, whose button is in a label with one",
            &[(
                "Wk(v: String)",
                r#"<input aria-label="n" required value={if v == "x" { "a" } else { "" }} /><label accesskey="s">"b"<button>"b"</button></label>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Wk v={me} /></form></section>"#,
        ),
        (
            "one in a view of a view, whose button has a label with one",
            &[
                (
                    "Wk(v: String)",
                    r#"<input aria-label="n" required value={if v == "x" { "a" } else { "" }} /><button id="b">"b"</button><label for="b" accesskey="s">"b"</label>"#,
                ),
                ("Vk(v: String)", r#"<p><Wk v={v} /></p>"#),
            ],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Vk v={me} /></form></section>"#,
        ),
        (
            "one in a view with nothing of its reader",
            &[(
                "Wk()",
                r#"<input aria-label="n" required /><button id="b">"b"</button><label for="b" accesskey="s">"b"</label>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><Wk /></form></section>"#,
        ),
        (
            "one in a view that is seen",
            &wk,
            r#"<form id="f" on:submit|prevent=LOG><Wk v={me} /></form>"#,
        ),
        (
            "one in a view, whose button has a label with none",
            &[(
                "Wk(v: String)",
                r#"<input aria-label="n" required value={if v == "x" { "a" } else { "" }} /><button id="b">"b"</button><label for="b">"b"</label>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><Wk v={me} /></form></section>"#,
        ),
        (
            "an option of a view that some have, beside a box",
            &wz,
            r#"<form on:change=«LOG><section hidden={other == "z"}><select aria-label="s"><Wz v={me} /></select><input type="checkbox" aria-label="n" /></section></form>"#,
        ),
        (
            "one without a key",
            &[(
                "Wz(v: String)",
                r#"<option value="a">"a"</option><option value="b">"b"</option>{#if v == "x"}<option value="c">"c"</option>{/if}"#,
            )],
            r#"<form on:change=LOG><section hidden={other == "z"}><select aria-label="s"><Wz v={me} /></select><input type="checkbox" aria-label="n" /></section></form>"#,
        ),
    ]);
}

/// What else some may choose in it is no matter, but to who reads the value.
#[test]
fn a_list_of_two_that_anyone_has_changes() {
    heard(&[
        (
            "one that waits, with options of its reader",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=LOG><option value="a">"a"</option><option value="b">"b"</option>{#if me == "x"}<option value="c">"c"</option>{/if}</select>"#,
        ),
        (
            "one that waits, with one of its reader that is chosen",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=LOG><option value="a">"a"</option><option value="b">"b"</option>{#if me == "x"}<option value="c" selected>"c"</option>{/if}</select>"#,
        ),
        (
            "one that waits, with one that anyone has",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=«LOG><option value="a">"a"</option>{#if me == "x"}<option value="c">"c"</option>{/if}</select>"#,
        ),
        (
            "one that waits, with two that may be off",
            &[],
            r#"<select aria-label="n" disabled={other == "z"} on:change=«LOG><option value="a">"a"</option><option value="b" disabled={me == "x"}>"b"</option></select>"#,
        ),
        (
            "one that is required, and shows more rows to some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><select aria-label="n" required size={if me == "x" { "2" } else { "1" }}><option value="a">"a"</option><option value="b">"b"</option></select></form></section><button form="f">"s"</button>"#,
        ),
    ]);
}

/// That one is always there to use says that whoever has another tells nothing,
/// also where nothing is compared by what it needs (`accesskey`).
#[test]
fn what_can_always_be_used_is_there_to_use() {
    heard(&[
        (
            "a box that is checked, and one for some, beside a key",
            &[],
            r#"<form on:change=LOG><label accesskey="k">"k"</label><input type="checkbox" aria-label="n" checked />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a box that waits, and one for some, beside a key",
            &[],
            r#"<form on:change=«LOG><label accesskey="k">"k"</label><input type="checkbox" aria-label="n" disabled={other == "z"} />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a button of another form, and one for some, beside a key",
            &[],
            r#"<form id="g"><button accesskey="k">"g"</button></form><form id="f" on:submit|prevent=«LOG><button form="g" accesskey="j">"g"</button>{#if me == "x"}<button>"b"</button>{/if}</form>"#,
        ),
        (
            "a button to press, and Enter in a field for some",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=LOG><button type="button">"b"</button><form>{#if me == "x"}<input aria-label="n" />{/if}<button hidden>"b"</button></form></div>"#,
        ),
        (
            "no button to press, and Enter in a field for some",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=«LOG><form>{#if me == "x"}<input aria-label="n" />{/if}<button hidden>"b"</button></form></div>"#,
        ),
        (
            "an address of some length for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input type="email" aria-label="n" minlength="40" required />{/if}<button>"b"</button></form>"#,
        ),
        (
            "a text of some length for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input type="text" aria-label="n" minlength="4" required />{/if}<button>"b"</button></form>"#,
        ),
        (
            "a paragraph for some that has nothing in it",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=LOG>{#if me == "x"}<p></p>{/if}</div>"#,
        ),
        (
            "a paragraph for some that has a text in it",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=«LOG>{#if me == "x"}<p>"p"</p>{/if}</div>"#,
        ),
        (
            "a picture for some, whose parts have names in two cases",
            &[],
            r#"<form on:change=LOG>{#if me == "x"}<svg><linearGradient id="l"></linearGradient></svg>{/if}</form>"#,
        ),
        (
            "a label in a tab, and one for some",
            &[],
            r#"<form on:change=«LOG><input type="checkbox" id="q" aria-label="n" hidden /><section hidden={other == "z"}><label for="q">"q"</label></section>{#if me == "x"}<label for="q">"q"</label>{/if}</form>"#,
        ),
        (
            "a label for all, and one for some",
            &[],
            r#"<form on:change=LOG><input type="checkbox" id="q" aria-label="n" hidden /><label for="q">"q"</label>{#if me == "x"}<label for="q">"q"</label>{/if}</form>"#,
        ),
    ]);
}

/// What a view holds or names may be all public, and be there for some alone.
#[test]
fn a_view_is_read_again_once_one_after_it_is_read() {
    heard(&[
        (
            "a view for some of a view with a button that waits",
            &[
                ("Out(o: String)", r#"<p><In o={o} /></p>"#),
                (
                    "In(o: String)",
                    r#"{#if o == "z"}<button>"b"</button>{/if}"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<Out o={other} />{/if}</form>"#,
        ),
        (
            "a view for all of a view with a button that waits",
            &[
                ("Out(o: String)", r#"<p><In o={o} /></p>"#),
                (
                    "In(o: String)",
                    r#"{#if o == "z"}<button>"b"</button>{/if}"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><Out o={other} /></form>"#,
        ),
        (
            "a form called by its reader, and a button in a view after it",
            &[
                (
                    "Out(x: String)",
                    r#"<form id={x} on:submit|prevent=«LOG><p>"p"</p></form>"#,
                ),
                ("In(n: String)", r#"<p><button form={n}>"b"</button></p>"#),
            ],
            r#"<Out x={me} /><In n={other} />"#,
        ),
        (
            "a form called as the button says, and that in a view after it",
            &[
                (
                    "Out(x: String)",
                    r#"<form id="f" on:submit|prevent=LOG><p>{x}</p></form>"#,
                ),
                ("In(n: String)", r#"<p><button form={n}>"b"</button></p>"#),
            ],
            r#"<Out x={me} /><In n={other} />"#,
        ),
    ]);
}

/// What is in another view is not shut with this one: a label or a button there\n/// works while this one is hidden, and on what no reader could correct.
#[test]
fn what_another_view_does_to_one_that_is_shut() {
    let mark = [("Mark(i: String)", r#"<label for={i}>"t"</label>"#)];
    heard(&[
        (
            "a form in a view in a tab, and a button in another",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=«LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<section hidden={other == "z"}><Vw x={me} i={shared} /></section><Snd i={shared} />"#,
        ),
        (
            "a form in a view that is hidden itself",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=«LOG hidden={other == "z"}><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<Vw x={me} i={shared} /><Snd i={shared} />"#,
        ),
        (
            "a form in a view that is there",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<Vw x={me} i={shared} /><Snd i={shared} />"#,
        ),
        (
            "a form in a view in a set that is off",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<fieldset disabled={other == "z"}><Vw x={me} i={shared} /></fieldset><Snd i={shared} />"#,
        ),
        (
            "a form in a view in a drawer",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<details><summary>"s"</summary><Vw x={me} i={shared} /></details><Snd i={shared} />"#,
        ),
        (
            "a button in a view for some, of a form in a set that is off",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form id={i} on:submit|prevent=«LOG><button>"b"</button></form>"#,
                ),
                ("Snd(i: String)", r#"<p><button form={i}>"s"</button></p>"#),
            ],
            r#"<fieldset disabled={other == "z"}><Vw x={me} i={shared} /></fieldset>{#if me == "x"}<Snd i={shared} />{/if}"#,
        ),
        (
            "a view in a tab, and a button outside",
            &[(
                "Vw(x: String, i: String)",
                r#"<form id={i} on:submit|prevent=«LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form>"#,
            )],
            r#"<section hidden={other == "z"}><Vw x={me} i={shared} /></section><button form={shared}>"s"</button>"#,
        ),
        (
            "boxes in a view in a tab, and a label in another",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form on:change=«LOG><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={i} disabled={x == "x"} /></form>"#,
                ),
                ("Mark(i: String)", r#"<label for={i}>"t"</label>"#),
            ],
            r#"<section hidden={other == "z"}><Vw x={me} i={shared} /></section><Mark i={shared} />"#,
        ),
        (
            "boxes in a view that is hidden itself",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form on:change=«LOG hidden={other == "z"}><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={i} disabled={x == "x"} /></form>"#,
                ),
                ("Mark(i: String)", r#"<label for={i}>"t"</label>"#),
            ],
            r#"<Vw x={me} i={shared} /><Mark i={shared} />"#,
        ),
        (
            "boxes in a view that is there",
            &[
                (
                    "Vw(x: String, i: String)",
                    r#"<form on:change=LOG><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={i} disabled={x == "x"} /></form>"#,
                ),
                ("Mark(i: String)", r#"<label for={i}>"t"</label>"#),
            ],
            r#"<Vw x={me} i={shared} /><Mark i={shared} />"#,
        ),
        (
            "boxes in a view in a tab, and a label outside",
            &[(
                "Vw(x: String, i: String)",
                r#"<form on:change=«LOG><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={i} disabled={x == "x"} /></form>"#,
            )],
            r#"<section hidden={other == "z"}><Vw x={me} i={shared} /></section><label for={shared}>"t"</label>"#,
        ),
        (
            "a label in a view, of one for some in a tab",
            &mark,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><input type="checkbox" aria-label="n" id={shared} disabled={me == "x"} /></section></form><Mark i={shared} />"#,
        ),
        (
            "a label in a view, of a radio button in a tab",
            &mark,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" id={shared} checked={me == "x"} /><input type="radio" name="p" aria-label="n" /></section></form><Mark i={shared} />"#,
        ),
    ]);
}

/// A form that nobody sees is sent by Enter in a field elsewhere: by its first\n/// button, where that is on, and by one field alone where it has none.
#[test]
fn enter_in_a_field_outside_a_form_that_nobody_sees() {
    let go = [(
        "Go(x: String)",
        r#"<p><button disabled={x == "x"}>"b"</button></p>"#,
    )];
    heard(&[
        (
            "a field for some in it, and a button outside that waits",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" /><button form="f" disabled={other == "z"}>"s"</button>"#,
        ),
        (
            "a field for some in it, and no button",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button for some in it",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if me == "x"}<button>"b"</button>{/if}<input aria-label="n" /></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button outside that is off for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG><input aria-label="n" /></form><input form="f" aria-label="n" /><button form="f" disabled={me == "x"}>"s"</button>"#,
        ),
        (
            "a first button outside that is off for some",
            &[],
            r#"<button form="f" disabled={me == "x"}>"s"</button><form id="f" hidden on:submit|prevent=«LOG><input aria-label="n" /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a first button outside that is off",
            &[],
            r#"<button form="f" disabled>"s"</button><form id="f" hidden on:submit|prevent=LOG><input aria-label="n" /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a first button of a view that is off for some",
            &go,
            r#"<form id="f" hidden on:submit|prevent=«LOG><input aria-label="n" /><Go x={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a first button of a view that is off",
            &[("Go(x: String)", r#"<p><button disabled>"b"</button></p>"#)],
            r#"<form id="f" hidden on:submit|prevent=LOG><input aria-label="n" /><Go x={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "which form a button outside sends",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG><p>"p"</p></form><button form={if me == "x" { "f" } else { "g" }}>"s"</button>"#,
        ),
        (
            "a field for some, and a button in a set that is off",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input aria-label="n" />{/if}<fieldset disabled><button>"b"</button></fieldset></form>"#,
        ),
        (
            "a field for some, and a button in a set that waits",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if me == "x"}<input aria-label="n" />{/if}<fieldset disabled={other == "z"}><button>"b"</button></fieldset></form>"#,
        ),
        (
            "a field for some, and no button",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input aria-label="n" />{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
        ),
        (
            "a first button that sends nothing, for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if me == "x"}<button on:press|prevent={() => { other = "d" }}>"n"</button>{/if}<button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "that in a view",
            &[(
                "Go(x: String)",
                r#"<p>{#if x == "x"}<button on:press|prevent={() => { other = "d" }}>"n"</button>{/if}</p>"#,
            )],
            r#"<form id="f" hidden on:submit|prevent=«LOG><Go x={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "that for all",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG><button on:press|prevent={() => { other = "d" }}>"n"</button><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
    ]);
}

/// Enter in a field presses the first button of its form, whichever view each is in.
#[test]
fn enter_presses_a_button_that_a_view_has() {
    let fm = [(
        "Fm(n: String)",
        r#"<form id={n}><p hidden><button>"b"</button></p></form>"#,
    )];
    let go = [(
        "Go()",
        r#"<form id="f"><p>"p"</p></form><div role="group" tabindex="0" aria-label="n" on:press=LOG><p hidden><button form="f">"b"</button></p></div>"#,
    )];
    let vw = [(
        "Vw(x: String)",
        r#"<form id="f" on:submit|prevent=LOG><button>"b"</button></form><legend>"l"{#if x == "x"}<button form="f">"s"</button>{/if}</legend>"#,
    )];
    let wz = [(
        "Wz(v: String)",
        r#"<button disabled={v == "x"}>"o"</button><button>"b"</button>"#,
    )];
    heard(&[
        (
            "a field elsewhere for some, of a form in a view",
            &fm,
            r#"<div role="group" tabindex="0" aria-label="n" on:press=«LOG><Fm n={shared} /></div>{#if me == "x"}<input form={shared} aria-label="n" />{/if}"#,
        ),
        (
            "a field elsewhere for all",
            &fm,
            r#"<div role="group" tabindex="0" aria-label="n" on:press=LOG><Fm n={shared} /></div><input form={shared} aria-label="n" />"#,
        ),
        (
            "a field for some in the view with the form",
            &[(
                "Fm(x: String)",
                r#"<form><p hidden><button>"b"</button></p>{#if x == "x"}<input aria-label="n" />{/if}</form>"#,
            )],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=«LOG><Fm x={me} /></div>"#,
        ),
        (
            "a field for all in it",
            &[(
                "Fm()",
                r#"<form><p hidden><button>"b"</button></p><input aria-label="n" /></form>"#,
            )],
            r#"<div role="group" tabindex="0" aria-label="n" on:press=LOG><Fm /></div>"#,
        ),
        (
            "a view of a view of a view, and a field for some",
            &[
                ("Out(o: String)", r#"<p><Mid o={o} /></p>"#),
                ("Mid(o: String)", r#"<b><In o={o} /></b>"#),
                ("In(o: String)", r#"<b hidden><button>"b"</button></b>"#),
            ],
            r#"<form>{#if me == "x"}<input aria-label="n" />{/if}<div role="group" tabindex="0" aria-label="n" on:press=«LOG><Out o={other} /></div></form>"#,
        ),
        (
            "a view of a view of a view, and a field for all",
            &[
                ("Out(o: String)", r#"<p><Mid o={o} /></p>"#),
                ("Mid(o: String)", r#"<b><In o={o} /></b>"#),
                ("In(o: String)", r#"<b hidden><button>"b"</button></b>"#),
            ],
            r#"<form><input aria-label="n" /><div role="group" tabindex="0" aria-label="n" on:press=LOG><Out o={other} /></div></form>"#,
        ),
        (
            "a field in a view of the form that one in another names",
            &[
                (
                    "Go(n: String)",
                    r#"<div role="group" tabindex="0" aria-label="n" on:press=«LOG><p hidden><button form={n}>"b"</button></p></div>"#,
                ),
                (
                    "Fl(n: String, x: String)",
                    r#"{#if x == "x"}<input form={n} aria-label="n" />{/if}"#,
                ),
            ],
            r#"<form id={shared}><p>"p"</p></form><Go n={shared} /><Fl n={shared} x={me} />"#,
        ),
        (
            "a field for all in that",
            &[
                (
                    "Go(n: String)",
                    r#"<div role="group" tabindex="0" aria-label="n" on:press=LOG><p hidden><button form={n}>"b"</button></p></div>"#,
                ),
                (
                    "Fl(n: String, x: String)",
                    r#"<input form={n} aria-label="n" />"#,
                ),
            ],
            r#"<form id={shared}><p>"p"</p></form><Go n={shared} /><Fl n={shared} x={me} />"#,
        ),
        (
            "a form elsewhere that may be the one that is named",
            &[(
                "Go()",
                r#"<form id="f"><p>"p"</p></form><div role="group" tabindex="0" aria-label="n" on:press=«LOG><p hidden><button form="f">"b"</button></p></div>"#,
            )],
            r#"<form id={shared}>{#if me == "x"}<input aria-label="n" />{/if}</form><Go />"#,
        ),
        (
            "that with a field for all",
            &go,
            r#"<form id={shared}><input aria-label="n" /></form><Go />"#,
        ),
        (
            "a button in the legend of a view for some, in a set that waits",
            &[(
                "Vw(x: String)",
                r#"<form id="f" on:submit|prevent=«LOG><button>"b"</button></form><legend>"l"{#if x == "x"}<button form="f">"s"</button>{/if}</legend>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
        (
            "a button in the legend of a view for some, in a set that is on",
            &vw,
            r#"<fieldset><Vw x={me} /></fieldset>"#,
        ),
        (
            "the first of two in a view, off for some",
            &wz,
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Wz v={me} /></form></section><input form="f" aria-label="n" />"#,
        ),
        (
            "one in a view of a view, off for some, before another",
            &[
                (
                    "Wz(v: String)",
                    r#"<button disabled={v == "x"}>"o"</button>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
            ],
            r#"<form id="f" hidden on:submit|prevent=«LOG><Vv v={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "the same three deep",
            &[
                (
                    "Wz(v: String)",
                    r#"<button disabled={v == "x"}>"o"</button>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<form id="f" hidden on:submit|prevent=«LOG><Uv v={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "one that is on, three deep",
            &[
                ("Wz(v: String)", r#"<button>"b"</button>"#),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<form id="f" hidden on:submit|prevent=LOG><Uv v={me} /><button>"b"</button></form><input form="f" aria-label="n" />"#,
        ),
        (
            "one that is on, where some have a field elsewhere",
            &[("Wz(v: String)", r#"<button>"b"</button>"#)],
            r#"<form id="f" hidden on:submit|prevent=LOG><Wz v={me} /><button>"b"</button></form><input form="f" aria-label="n" />{#if me == "x"}<input form="f" aria-label="n" />{/if}"#,
        ),
        (
            "one of a view three deep that asks itself, in a form with a field for some",
            &[
                (
                    "Wz(v: String)",
                    r#"<button hidden on:press|prevent=«LOG>"b"</button>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<form>{#if me == "x"}<input aria-label="n" />{/if}<Uv v={me} /></form>"#,
        ),
        (
            "the same with a field for all",
            &[
                (
                    "Wz(v: String)",
                    r#"<button hidden on:press|prevent=LOG>"b"</button>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<form><input aria-label="n" /><Uv v={me} /></form>"#,
        ),
    ]);
}

/// A label with nothing to press does nothing, one may open a colour and no more, and\n/// one is of the first control in it.
#[test]
fn a_label_does_what_it_may() {
    let vw = [(
        "Vw(x: String)",
        r#"<button popovertarget="m">"o"</button>{#if x == "x"}<button type="button" popovertarget="m">"o"</button>{/if}<div id="m" popover><p><input type="checkbox" aria-label="n" on:change=LOG /></p></div>"#,
    )];
    heard(&[
        (
            "a label whose text waits",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="c" /></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="c">{#if other != "z"}"t"{/if}</label>"#,
        ),
        (
            "a label that has one",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="c" /></section>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form><label for="c">"t"</label>"#,
        ),
        (
            "a colour with a label outside the tab",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><input type="color" aria-label="n" id="c" disabled={me == "x"} /></section><label for="c">"t"</label></form>"#,
        ),
        (
            "a colour in a tab, with a label, and a box for some",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="color" aria-label="n" id="c" /></section><label for="c">"t"</label>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a box in a tab, with a label, and a box for some",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" id="c" /></section><label for="c">"t"</label>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "a text for some in a label of a view of a view",
            &[
                ("Out()", r#"<p><In /></p>"#),
                (
                    "In()",
                    r#"<i><input type="checkbox" aria-label="n" hidden on:change=«LOG /></i>"#,
                ),
            ],
            r#"<label>{#if me == "x"}"t"{/if}<Out /></label>"#,
        ),
        (
            "a text for all in it",
            &[
                ("Out()", r#"<p><In /></p>"#),
                (
                    "In()",
                    r#"<i><input type="checkbox" aria-label="n" hidden on:change=LOG /></i>"#,
                ),
            ],
            r#"<label>"t"<Out /></label>"#,
        ),
        (
            "a control before it that is hidden for some",
            &[],
            r#"<label>"t"<input type={if me == "x" { "hidden" } else { "text" }} /><input type="checkbox" aria-label="n" hidden on:change=«LOG /></label>"#,
        ),
        (
            "a control before it that is hidden",
            &[],
            r#"<label>"t"<input type="hidden" /><input type="checkbox" aria-label="n" hidden on:change=LOG /></label>"#,
        ),
        (
            "a button that opens, in a form, and one for some",
            &[(
                "Vw(x: String)",
                r#"<button popovertarget="m">"o"</button>{#if x == "x"}<button type="button" popovertarget="m">"o"</button>{/if}<div id="m" popover><p><input type="checkbox" aria-label="n" on:change=«LOG /></p></div>"#,
            )],
            r#"<form><Vw x={me} /></form>"#,
        ),
        (
            "a button that opens, in none, and one for some",
            &vw,
            r#"<Vw x={me} />"#,
        ),
    ]);
}

/// Which of a group can be chosen, and which of a list, is what tells.
#[test]
fn what_may_be_chosen_is_of_its_group() {
    heard(&[
        (
            "an option in a group that waits",
            &[],
            r#"<select aria-label="n" on:change=«LOG><option value="a">"a"</option><optgroup label="g" disabled={other == "z"}><option value="b" selected={me == "x"}>"b"</option></optgroup></select>"#,
        ),
        (
            "a group that is off, with one that some have chosen",
            &[],
            r#"<select aria-label="n" on:change=«LOG><optgroup label="g" disabled><option value="b" selected={me == "x"}>"b"</option></optgroup><option value="a">"a"</option></select>"#,
        ),
        (
            "a list of two, one that nobody can choose is chosen for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><select aria-label="n" required><option value="">"a"</option><option value="">"b"</option><option value="c" disabled selected={me == "x"}>"c"</option></select><button>"b"</button></form>"#,
        ),
        (
            "a list of three, one that anyone can choose is chosen for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><select aria-label="n" required><option value="">"a"</option><option value="">"b"</option><option value="c" selected={me == "x"}>"c"</option></select><button>"b"</button></form>"#,
        ),
        (
            "two of a group, each checked for some, and a key",
            &[],
            r#"<form on:change=LOG><label accesskey="k">"k"</label><input type="radio" name="p" aria-label="n" checked={me == "x"} /><input type="radio" name="p" aria-label="n" checked={me != "x"} />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "one of a group that is hidden, and one of what may be the group",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}<input type="radio" name={shared} aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "one of a group that is hidden, and one that is not",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required disabled />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}<input type="radio" name="p" aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "a box that is off, and a radio button of its name for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="checkbox" name="p" aria-label="n" required disabled />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}<button>"b"</button></form>"#,
        ),
        (
            "one of a group in a tab, with a label outside for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input type="radio" name="p" aria-label="n" required disabled /><input type="radio" name="p" aria-label="n" id="b" /></form></section><button form="f">"s"</button>{#if me == "x"}<label for="b">"t"</label>{/if}"#,
        ),
        (
            "one of a group in a tab, with a label outside for all",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required disabled /><input type="radio" name="p" aria-label="n" id="b" /></form></section><button form="f">"s"</button><label for="b">"t"</label>"#,
        ),
        (
            "one of a group that may be off alone, and one for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><input type="radio" name="p" aria-label="n" required disabled={other == "b"} />{#if me == "x"}<input type="radio" name="p" aria-label="n" hidden />{/if}</fieldset><button>"b"</button></form>"#,
        ),
    ]);
}

/// Where a key works on what is hidden, one that is always there is still enough.
#[test]
fn what_a_key_leaves_is_what_is_always_there() {
    let vw = [(
        "Vw(x: String)",
        r#"<p><input type="checkbox" aria-label="n" accesskey="k" /></p>"#,
    )];
    heard(&[
        (
            "a key, a button for some, and one elsewhere for all",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<button>"b"</button>{/if}<button type="button" accesskey="k">"k"</button></form><footer><button form="f">"s"</button></footer>"#,
        ),
        (
            "a key, and a button for some",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<button>"b"</button>{/if}<button type="button" accesskey="k">"k"</button></form>"#,
        ),
        (
            "a key, a button for all, and one elsewhere for some",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><label accesskey="k">"k"</label><input aria-label="n" /><button>"b"</button></form>{#if me == "x"}<button form="f">"s"</button>{/if}"#,
        ),
        (
            "a button elsewhere that may be no button of it",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<button>"b"</button>{/if}</form><button form="f" type={if other == "z" { "button" } else { "submit" }}>"s"</button>"#,
        ),
        (
            "a view with a key, there for some, in a tab",
            &vw,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vw x={me} />{/if}</section></form>"#,
        ),
        (
            "a view with no key, there for some, in a tab",
            &[(
                "Vw(x: String)",
                r#"<p><input type="checkbox" aria-label="n" /></p>"#,
            )],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vw x={me} />{/if}</section></form>"#,
        ),
        (
            "an address elsewhere, of a form that is hidden",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG><button>"b"</button></form><button form="f">"s"</button><input form="f" type="email" aria-label="n" value={if me == "x" { "a@b.co" } else { "a" }} />"#,
        ),
        (
            "a field for some in a summary that opens nothing, and one in the drawer",
            &[],
            r#"<form on:change=«LOG><details><summary on:press|prevent={() => { other = "d" }}>"s"{#if me == "x"}<input aria-label="n" />{/if}</summary><input aria-label="n" /></details></form>"#,
        ),
        (
            "a field for some in a summary, and one in the drawer",
            &[],
            r#"<form on:change=LOG><details><summary>"s"{#if me == "x"}<input aria-label="n" />{/if}</summary><input aria-label="n" /></details></form>"#,
        ),
        (
            "both in the summary",
            &[],
            r#"<form on:change=LOG><details><summary hidden={other == "z"}>"s"<input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</summary></details></form>"#,
        ),
    ]);
}

/// A view may hold a label with a key, which works where the rest is hidden.
#[test]
fn a_key_in_a_view_works_where_that_is_hidden() {
    let vk = [(
        "Vk(x: String)",
        r#"<p><label accesskey="k">"t"<input type="checkbox" aria-label="n" /></label></p>"#,
    )];
    let vw = [(
        "Vw(x: String)",
        r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" value={if x == "x" { "a" } else { "" }} required /></form><footer><button form="f" accesskey="k">"s"</button></footer>"#,
    )];
    heard(&[
        (
            "a view for some, with a label that has a key, in a tab",
            &vk,
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vk x={me} />{/if}</section></form>"#,
        ),
        (
            "a label for some in it",
            &[(
                "Vk(x: String)",
                r#"<p>{#if x == "x"}<label accesskey="k">"t"<input type="checkbox" aria-label="n" /></label>{/if}</p>"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><Vk x={me} /></section></form>"#,
        ),
        (
            "a view of one",
            &[
                (
                    "Vk(x: String)",
                    r#"<p><label accesskey="k">"t"<input type="checkbox" aria-label="n" /></label></p>"#,
                ),
                ("Vm(x: String)", r#"<b><Vk x={x} /></b>"#),
            ],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vm x={me} />{/if}</section></form>"#,
        ),
        (
            "a label by the id of a box in it",
            &[(
                "Vk(x: String)",
                r#"<p><label for="q" accesskey="k">"t"</label><input type="checkbox" id="q" aria-label="n" /></p>"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vk x={me} />{/if}</section></form>"#,
        ),
        (
            "a label that has no key",
            &[(
                "Vk(x: String)",
                r#"<p><label>"t"<input type="checkbox" aria-label="n" /></label></p>"#,
            )],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<Vk x={me} />{/if}</section></form>"#,
        ),
        (
            "a label that has one, in no tab",
            &vk,
            r#"<form on:change=LOG><input type="checkbox" aria-label="n" />{#if me == "x"}<Vk x={me} />{/if}</form>"#,
        ),
        (
            "a button with a key in a view, beside its form in a set that waits",
            &vw,
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
    ]);
}

/// Where a form may have no button, how many fields it has says whether Enter submits
/// it, also from a field elsewhere.
#[test]
fn a_button_that_may_not_be_there_leaves_the_fields() {
    let bt = [(
        "Bt(o: String)",
        r#"<p>{#if o == "z"}<button>"b"</button>{/if}</p>"#,
    )];
    let tx = [(
        "Tx(x: String)",
        r#"<p>{#if x == "x"}<input aria-label="n" />{/if}</p>"#,
    )];
    heard(&[
        (
            "a button that waits to be there, and a field for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if other == "z"}<button>"b"</button>{/if}{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button in a view that does",
            &bt,
            r#"<form id="f" hidden on:submit|prevent=«LOG><Bt o={other} />{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a field for some in a view",
            &tx,
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if other == "z"}<button>"b"</button>{/if}<Tx x={me} /></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a field in a tab",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if other == "z"}<button>"b"</button>{/if}<section hidden={other == "z"}>{#if me == "x"}<input aria-label="n" />{/if}</section></form><input form="f" aria-label="n" />"#,
        ),
        (
            "a second field elsewhere, for some",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if other == "z"}<button>"b"</button>{/if}</form>{#if me == "x"}<input form="f" aria-label="n" />{/if}<input form="f" aria-label="n" />"#,
        ),
        (
            "a button elsewhere that waits to be there",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />{#if other == "z"}<button form="f">"s"</button>{/if}"#,
        ),
        (
            "a button that may be none",
            &[],
            r#"<form id="f" hidden on:submit|prevent=«LOG><button type={if other == "z" { "submit" } else { "button" }}>"b"</button>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button in a set that waits",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG><fieldset disabled={other == "z"}><button>"b"</button></fieldset>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button that is off",
            &[],
            r#"<form id="f" hidden on:submit|prevent=LOG><button disabled>"b"</button>{#if me == "x"}<input aria-label="n" />{/if}</form><input form="f" aria-label="n" />"#,
        ),
        (
            "a button for some, and one elsewhere that sends nothing",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<button>"b"</button>{/if}<input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><button form="f" on:press|prevent={() => { other = "d" }}>"s"</button>"#,
        ),
        (
            "a button for some, and one elsewhere that does",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<button>"b"</button>{/if}<input aria-label="n" value={if me == "x" { "a" } else { "" }} required /></form><button form="f">"s"</button>"#,
        ),
        (
            "two forms, one that nobody can send, and a button of the other for some",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" hidden on:submit|prevent=«LOG><form id="f"><input aria-label="n" required /></form><form id="g"><p>"p"</p></form></div><button form="f">"s"</button>{#if me == "x"}<button form="g">"s"</button>{/if}"#,
        ),
        (
            "two forms, a button of each for all",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" hidden on:submit|prevent=LOG><form id="f"><input aria-label="n" required /></form><form id="g"><p>"p"</p></form></div><button form="f">"s"</button><button form="g">"s"</button>"#,
        ),
    ]);
}

/// A set that is off leaves its legend on, whichever view that is in.
#[test]
fn a_legend_in_a_view_is_left_on() {
    let vw = [(
        "Vw(x: String)",
        r#"<form id="f" on:submit|prevent=LOG><button>"b"</button></form><legend>"l"{#if x == "x"}<button form="f">"s"</button>{/if}</legend>"#,
    )];
    heard(&[
        (
            "a button for some in the legend, and one beside it",
            &[(
                "Vw(x: String)",
                r#"<form id="f" on:submit|prevent=«LOG><button>"b"</button></form><legend>"l"{#if x == "x"}<button form="f">"s"</button>{/if}</legend>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
        (
            "a form in the legend, and a button beside it",
            &[(
                "Vw(x: String)",
                r#"<legend>"l"<form id="f" on:submit|prevent=«LOG>{#if x == "x"}<button>"b"</button>{/if}</form></legend><button form="f">"s"</button>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
        (
            "that with a field",
            &[(
                "Vw(x: String)",
                r#"<legend>"l"<form id="f" on:submit|prevent=«LOG><input aria-label="n" />{#if x == "x"}<button>"b"</button>{/if}</form></legend><button form="f">"s"</button>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
        (
            "a set that is always off",
            &[(
                "Vw(x: String)",
                r#"<form id="f" on:submit|prevent=«LOG><button>"b"</button></form><legend>"l"{#if x == "x"}<button form="f">"s"</button>{/if}</legend>"#,
            )],
            r#"<fieldset disabled><Vw x={me} /></fieldset>"#,
        ),
        (
            "a field for some in the legend",
            &[(
                "Vw(x: String)",
                r#"<form id="f" on:submit|prevent=«LOG><input aria-label="n" /></form><legend>"l"{#if x == "x"}<input form="f" aria-label="n" />{/if}</legend>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Vw x={me} /></fieldset>"#,
        ),
        (
            "one that is on",
            &vw,
            r#"<fieldset><Vw x={me} /></fieldset>"#,
        ),
    ]);
}

/// A field that nobody can reach is asked for what it holds, and a view may hide
/// what another shows.
#[test]
fn what_a_view_hides_in_another_is_asked_for() {
    let wz = [(
        "Wz(v: String)",
        r#"<label>"n"<input name="a" required value={if v == "x" { "a" } else { "" }} /></label>"#,
    )];
    heard(&[
        (
            "a field of a view in a part that another hides",
            &[
                (
                    "Wz(v: String)",
                    r#"<label>"n"<input name="a" required value={if v == "x" { "a" } else { "" }} /></label>"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<section hidden={other == "z"}><Wz v={v} /></section>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Vv v={me} /><button>"b"</button></form>"#,
        ),
        (
            "the same in the page",
            &wz,
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><Wz v={me} /></section><button>"b"</button></form>"#,
        ),
        (
            "a field that some have, in a view that another hides",
            &[
                (
                    "Wz(v: String)",
                    r#"{#if v == "x"}<input aria-label="n" required />{/if}"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<section hidden={other == "z"}><Wz v={v} /></section>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Vv v={me} /><button>"b"</button></form>"#,
        ),
        (
            "where the page hides both",
            &[
                (
                    "Wz(v: String)",
                    r#"<label>"n"<input name="a" required value={if v == "x" { "a" } else { "" }} /></label>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><Vv v={me} /></section><button>"b"</button></form>"#,
        ),
        (
            "one that is out of reach itself, for some",
            &[(
                "Wz(v: String)",
                r#"{#if v == "x"}<input aria-label="n" required hidden />{/if}"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><Wz v={me} /></section><button>"b"</button></form>"#,
        ),
        (
            "a field of a view that some are shown, where that is hidden",
            &wz,
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}>{#if me == "x"}<Wz v={shared} />{/if}</section><button>"b"</button></form>"#,
        ),
        (
            "where nothing is hidden",
            &[
                (
                    "Wz(v: String)",
                    r#"<label>"n"<input name="a" required value={if v == "x" { "a" } else { "" }} /></label>"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
            ],
            r#"<form id="f" on:submit|prevent=LOG><Vv v={me} /><button>"b"</button></form>"#,
        ),
        (
            "where it is off",
            &[
                (
                    "Wz(v: String)",
                    r#"<label>"n"<input name="a" required value={if v == "x" { "a" } else { "" }} /></label>"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<fieldset disabled={other == "z"}><Wz v={v} /></fieldset>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><Vv v={me} /><button>"b"</button></form>"#,
        ),
    ]);
}

/// Another of its group that is on is asked for one, in whichever view each is.
#[test]
fn a_radio_button_that_is_off_is_asked_of_wherever_its_group_is() {
    let wz = [(
        "Wz(v: String)",
        r#"<input type="radio" name="p" value="a" aria-label="a" required />"#,
    )];
    heard(&[
        (
            "off by the page, the other in the page",
            &wz,
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={me == "x"}><Wz v={me} /></fieldset><input type="radio" name="p" value="b" aria-label="b" hidden /><button>"b"</button></form>"#,
        ),
        (
            "off itself, the other in the page",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" value="a" aria-label="a" required disabled={v == "x"} />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><Wz v={me} /><input type="radio" name="p" value="b" aria-label="b" hidden /><button>"b"</button></form>"#,
        ),
        (
            "off in the page, the other in a view",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" value="b" aria-label="b" hidden />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><input type="radio" name="p" value="a" aria-label="a" required disabled={me == "x"} /><Wz v={me} /><button>"b"</button></form>"#,
        ),
        (
            "each in a view",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required disabled={v == "x"} />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Wz v={me} /><Vv v={me} /><button>"b"</button></form>"#,
        ),
        (
            "each in a view, one off by the page",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={me == "x"}><Wz v={me} /></fieldset><Vv v={me} /><button>"b"</button></form>"#,
        ),
        (
            "both in one view, one off",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" value="a" aria-label="a" required disabled={v == "x"} /><input type="radio" name="p" value="b" aria-label="b" hidden />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><Wz v={me} /><button>"b"</button></form>"#,
        ),
        (
            "one off, the other in a view that waits",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required disabled={v == "x"} />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Wz v={me} /><fieldset disabled={other == "z"}><Vv v={me} /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "both in one view, off together",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" value="a" aria-label="a" required /><input type="radio" name="p" value="b" aria-label="b" />"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Wz v={me} /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "both in one view, one off for some and one that is always on",
            &[(
                "Wz(v: String)",
                r#"<fieldset disabled={v == "x"}><input type="radio" name="p" value="a" aria-label="a" required /></fieldset><input type="radio" name="p" value="b" aria-label="b" />"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><Wz v={me} /><button>"b"</button></form>"#,
        ),
        (
            "each in a view, off together",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Wz v={me} /><Vv v={me} /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "each in a view, off together, one chosen for some",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required checked={v == "x"} />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" required />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Wz v={me} /><Vv v={me} /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "one off and one that is always on",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="radio" name="p" value="a" aria-label="a" required />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<input type="radio" name="p" value="b" aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Wz v={me} /></fieldset><Vv v={me} /><button>"b"</button></form>"#,
        ),
    ]);
}

/// One that is chosen already is no change, where the others cannot be chosen.
#[test]
fn one_of_a_group_that_a_view_leaves_alone_on_is_alone() {
    let wz = [(
        "Wz(v: String)",
        r#"<legend><input type="radio" name="p" aria-label="a" checked={v == "x"} /></legend><legend><input type="radio" name="p" aria-label="b" /></legend>"#,
    )];
    heard(&[
        (
            "the first of two legends",
            &wz,
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><Wz v={me} /></fieldset></form>"#,
        ),
        (
            "the same in the page",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><legend><input type="radio" name="p" aria-label="a" checked={me == "x"} /></legend><legend><input type="radio" name="p" aria-label="b" /></legend></fieldset></form>"#,
        ),
        (
            "both beside a legend",
            &[(
                "Wz(v: String)",
                r#"<legend>"t"</legend><input type="radio" name="p" aria-label="a" checked={v == "x"} /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><Wz v={me} /></fieldset></form>"#,
        ),
        (
            "one in a legend, where the set is on",
            &[(
                "Wz(v: String)",
                r#"<legend><input type="radio" name="p" aria-label="a" checked={v == "x"} on:change=LOG /></legend><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<fieldset><Wz v={me} /></fieldset>"#,
        ),
        (
            "one in the legend of a set in the view",
            &[(
                "Wz(v: String)",
                r#"<fieldset><legend><input type="radio" name="p" aria-label="a" checked={v == "x"} /></legend><input type="radio" name="p" aria-label="b" /></fieldset>"#,
            )],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><Wz v={me} /></fieldset></form>"#,
        ),
        (
            "one with a label in another view",
            &[(
                "Wz(v: String, i: String)",
                r#"<input type="radio" name="p" aria-label="a" id={i} checked={v == "x"} /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><Wz v={me} i={shared} /></section></form><label for={shared}>"t"</label>"#,
        ),
        (
            "neither with a label",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" aria-label="a" checked={v == "x"} /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<form on:change=LOG><section hidden={other == "z"}><Wz v={me} /></section></form>"#,
        ),
        (
            "one in a legend, where nothing is off",
            &[(
                "Wz(v: String)",
                r#"<fieldset><legend><input type="radio" name="p" aria-label="a" checked={v == "x"} on:change=LOG /></legend><input type="radio" name="p" aria-label="b" /></fieldset>"#,
            )],
            r#"<Wz v={me} />"#,
        ),
        (
            "both in what is not known",
            &[(
                "Wz(v: String)",
                r#"<input type="radio" name="p" aria-label="a" checked={v == "x"} /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<form on:change=«LOG><x-t><Wz v={me} /></x-t></form>"#,
        ),
        (
            "one that asks itself, with a label in another view",
            &[(
                "Wz(v: String, i: String)",
                r#"<input type="radio" name="p" aria-label="a" id={i} checked={v == "x"} on:change=«LOG /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<section hidden={other == "z"}><Wz v={me} i={shared} /></section><label for={shared}>"t"</label>"#,
        ),
        (
            "the same where all is seen",
            &[(
                "Wz(v: String, i: String)",
                r#"<input type="radio" name="p" aria-label="a" id={i} checked={v == "x"} on:change=LOG /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<Wz v={me} i={shared} /><label for={shared}>"t"</label>"#,
        ),
        (
            "one with a label in another view, where all is seen",
            &[(
                "Wz(v: String, i: String)",
                r#"<input type="radio" name="p" aria-label="a" id={i} checked={v == "x"} /><input type="radio" name="p" aria-label="b" />"#,
            )],
            r#"<form on:change=LOG><Wz v={me} i={shared} /></form><label for={shared}>"t"</label>"#,
        ),
    ]);
}

/// It is of the first control in it, which a view may not hold.
#[test]
fn a_label_around_a_view_is_of_what_is_before_it() {
    let tick = [(
        "Tick()",
        r#"<p><input type="checkbox" aria-label="n" hidden on:change=LOG /></p>"#,
    )];
    let wz = [(
        "Wz(v: String)",
        r#"<span>"t"<button type="button">"?"</button><input type="checkbox" aria-label="n" hidden on:change=LOG /></span>"#,
    )];
    heard(&[
        (
            "a field for some before the view",
            &[(
                "Tick()",
                r#"<p><input type="checkbox" aria-label="n" hidden on:change=«LOG /></p>"#,
            )],
            r#"<label>"a"{#if me == "x"}<input aria-label="n" />{/if}<Tick /></label>"#,
        ),
        (
            "a field for all before the view",
            &tick,
            r#"<label>"a"<input aria-label="n" /><Tick /></label>"#,
        ),
        (
            "a field for some after the view",
            &tick,
            r#"<label>"a"<Tick />{#if me == "x"}<input aria-label="n" />{/if}</label>"#,
        ),
        (
            "a text for some before the view",
            &tick,
            r#"<label>"a"{#if me == "x"}<b>"b"</b>{/if}<Tick /></label>"#,
        ),
        (
            "a view that is given a name before the view",
            &[
                (
                    "Tick()",
                    r#"<p><input type="checkbox" aria-label="n" hidden on:change=LOG /></p>"#,
                ),
                ("Who(user: String)", r#"<b>{user}</b>"#),
            ],
            r#"<label>"a"<Who user={me} /><Tick /></label>"#,
        ),
        (
            "a view that is given one and has a link for all before the view",
            &[
                (
                    "Tick()",
                    r#"<p><input type="checkbox" aria-label="n" hidden on:change=LOG /></p>"#,
                ),
                ("Who(user: String)", r#"<a href="/P">{user}</a>"#),
            ],
            r#"<label>"a"<Who user={me} /><Tick /></label>"#,
        ),
        (
            "a view that is given one and has a field for some before the view",
            &[
                (
                    "Tick()",
                    r#"<p><input type="checkbox" aria-label="n" hidden on:change=«LOG /></p>"#,
                ),
                (
                    "Who(user: String)",
                    r#"<b>{#if user == "x"}<input aria-label="n" />{/if}</b>"#,
                ),
            ],
            r#"<label>"a"<Who user={me} /><Tick /></label>"#,
        ),
        (
            "a view for some that has a field before the view",
            &[
                (
                    "Tick()",
                    r#"<p><input type="checkbox" aria-label="n" hidden on:change=«LOG /></p>"#,
                ),
                ("Name(x: String)", r#"<p><input aria-label="n" /></p>"#),
            ],
            r#"<label>"a"{#if me == "x"}<Name x={me} />{/if}<Tick /></label>"#,
        ),
        (
            "a text for some, around a box three deep",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="checkbox" aria-label="n" hidden on:change=«LOG />"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<label>{#if me == "x"}"t"{/if}<Uv v={shared} /></label>"#,
        ),
        (
            "a text for all, around a box three deep",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="checkbox" aria-label="n" hidden on:change=LOG />"#,
                ),
                ("Vv(v: String)", r#"<p><Wz v={v} /></p>"#),
                ("Uv(v: String)", r#"<p><Vv v={v} /></p>"#),
            ],
            r#"<label>"t"<Uv v={shared} /></label>"#,
        ),
        (
            "a view with a button for some before its box",
            &[(
                "Wz(v: String)",
                r#"<span>"t"{#if v == "x"}<button type="button">"?"</button>{/if}<input type="checkbox" aria-label="n" hidden on:change=«LOG /></span>"#,
            )],
            r#"<label><Wz v={me} /></label>"#,
        ),
        (
            "one with a button for all before its box",
            &wz,
            r#"<label><Wz v={me} /></label>"#,
        ),
        (
            "one with a button for some after its box",
            &[(
                "Wz(v: String)",
                r#"<span>"t"<input type="checkbox" aria-label="n" hidden on:change=LOG />{#if v == "x"}<button type="button">"?"</button>{/if}</span>"#,
            )],
            r#"<label><Wz v={me} /></label>"#,
        ),
        (
            "one with a text for some before its box",
            &[(
                "Wz(v: String)",
                r#"<span>"t"{#if v == "x"}<b>"u"</b>{/if}<input type="checkbox" aria-label="n" hidden on:change=LOG /></span>"#,
            )],
            r#"<label><Wz v={me} /></label>"#,
        ),
        (
            "one with a button for some before a view of a box",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="checkbox" aria-label="n" hidden on:change=«LOG />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<span>"t"{#if v == "x"}<button type="button">"?"</button>{/if}<Wz v={v} /></span>"#,
                ),
            ],
            r#"<label><Vv v={me} /></label>"#,
        ),
        (
            "the same three deep",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="checkbox" aria-label="n" hidden on:change=«LOG />"#,
                ),
                ("Vv(v: String)", r#"<i><Wz v={v} /></i>"#),
                (
                    "Uv(v: String)",
                    r#"<span>"t"{#if v == "x"}<button type="button">"?"</button>{/if}<Vv v={v} /></span>"#,
                ),
            ],
            r#"<label><Uv v={me} /></label>"#,
        ),
        (
            "one with a button for some before a view, in no label",
            &[
                (
                    "Wz(v: String)",
                    r#"<input type="checkbox" aria-label="n" on:change=LOG />"#,
                ),
                (
                    "Vv(v: String)",
                    r#"<span>"t"{#if v == "x"}<button type="button">"?"</button>{/if}<Wz v={v} /></span>"#,
                ),
            ],
            r#"<p><Vv v={me} /></p>"#,
        ),
    ]);
}

/// Whatever that holds, its form takes it.
#[test]
fn a_form_asks_nothing_of_what_can_only_be_read() {
    heard(&[
        (
            "an address",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="email" aria-label="n" readonly value={if me == "x" { "a@b.co" } else { "a" }} /><input aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "one that is required",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" readonly required value={if me == "x" { "a" } else { "" }} /><button>"b"</button></form>"#,
        ),
        (
            "a text",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<textarea aria-label="n" readonly required></textarea>{/if}<button>"b"</button></form>"#,
        ),
        (
            "an address that may be read only",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="email" aria-label="n" readonly={other == "z"} value={if me == "x" { "a@b.co" } else { "a" }} /><button>"b"</button></form>"#,
        ),
        (
            "an address in a form that a button outside it sends",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><input type="email" aria-label="n" readonly value={if me == "x" { "a@b.co" } else { "a" }} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "one in it that may be read only",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input type="email" aria-label="n" readonly={other != "z"} value={if me == "x" { "a@b.co" } else { "a" }} /></form></section><button form="f">"s"</button>"#,
        ),
        (
            "a box, of which it says nothing",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type="checkbox" aria-label="n" readonly required hidden checked={me == "x"} /><button>"b"</button></form>"#,
        ),
        (
            "what may be a box",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><input type={if other == "z" { "text" } else { "checkbox" }} aria-label="n" required hidden checked={me == "x"} /><button>"b"</button></form>"#,
        ),
    ]);
}

/// In a link a text presses no `<label>`, and in a list there is no button.
#[test]
fn what_a_view_always_shows_is_there_only_where_it_can_be_used() {
    let zw = [("Zw()", r#"<button>"b"</button>"#)];
    heard(&[
        (
            "a text in a view, in a link of a view, in a label",
            &[
                ("Tw()", r#"<b>"t"</b>"#),
                ("Zw()", r#"<a href="/P"><Tw /></a>"#),
            ],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=«LOG /><label for="c"><Zw /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "the same in a summary",
            &[
                ("Tw()", r#"<b>"t"</b>"#),
                ("Zw()", r#"<details><summary><Tw /></summary></details>"#),
            ],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=«LOG /><label for="c"><Zw /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "the same one view further",
            &[
                ("Tw()", r#"<b>"t"</b>"#),
                ("Zw()", r#"<a href="/P"><Tw /></a>"#),
                ("Yw()", r#"<i><Zw /></i>"#),
            ],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=«LOG /><label for="c"><Yw /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "one in no link",
            &[("Tw()", r#"<b>"t"</b>"#), ("Zw()", r#"<i><Tw /></i>"#)],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=LOG /><label for="c"><Zw /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "one beside the link",
            &[
                ("Tw()", r#"<b>"t"</b>"#),
                ("Zw()", r#"<a href="/P"><Tw /></a><Tw />"#),
            ],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=LOG /><label for="c"><Zw /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "a button in a view, in a group of a list",
            &zw,
            r#"<form id="f" on:submit|prevent=«LOG><select aria-label="n"><optgroup label="g"><Zw /></optgroup><option>"a"</option></select>{#if me == "x"}<button>"go"</button>{/if}</form>"#,
        ),
        (
            "one in a group in a view",
            &[(
                "Zw()",
                r#"<optgroup label="g"><button>"b"</button></optgroup>"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><select aria-label="n"><Zw /><option>"a"</option></select>{#if me == "x"}<button>"go"</button>{/if}</form>"#,
        ),
        (
            "one whose list is in a view",
            &[
                ("Zw()", r#"<button>"b"</button>"#),
                (
                    "Yw()",
                    r#"<select aria-label="n"><optgroup label="g"><Zw /></optgroup><option>"a"</option></select>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Yw />{#if me == "x"}<button>"go"</button>{/if}</form>"#,
        ),
        (
            "one in a view in no list",
            &zw,
            r#"<form id="f" on:submit|prevent=LOG><Zw />{#if me == "x"}<button>"go"</button>{/if}</form>"#,
        ),
        (
            "an option chosen for some, beside a group of a view of options",
            &[
                (
                    "Zw()",
                    r#"<option value="a">"a"</option><option value="b">"b"</option>"#,
                ),
                ("Yw()", r#"<optgroup label="g"><Zw /></optgroup>"#),
            ],
            r#"<form on:change=LOG><select aria-label="n" size="3"><option value="c" selected={me == "x"}>"c"</option><Yw /></select></form>"#,
        ),
    ]);
}

/// The first `<legend>` of a set that is `disabled` is left on, whichever view has it.
#[test]
fn a_legend_that_a_view_may_have_decides_which_is_the_first() {
    let hw = [(
        "Hw(v: String)",
        r#"{#if v == "x"}<legend>"a"</legend>{/if}"#,
    )];
    heard(&[
        (
            "the second of a view",
            &[(
                "Hw(v: String)",
                r#"{#if v == "x"}<legend>"a"</legend>{/if}<legend><button type="button" on:press=«LOG>"go"</button></legend>"#,
            )],
            r#"<fieldset disabled><Hw v={me} /></fieldset>"#,
        ),
        (
            "one after a view that has one for some",
            &hw,
            r#"<fieldset disabled><Hw v={me} /><legend><button type="button" on:press=«LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "one after a view of such a view",
            &[
                (
                    "Hw(v: String)",
                    r#"{#if v == "x"}<legend>"a"</legend>{/if}"#,
                ),
                ("Gw(v: String)", r#"<Hw v={v} />"#),
            ],
            r#"<fieldset disabled><Gw v={me} /><legend><button type="button" on:press=«LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "one after such a view, in a set that waits",
            &hw,
            r#"<fieldset disabled={other == "z"}><Hw v={me} /><legend><button type="button" on:press=«LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "a button beside a view that has one for all",
            &[(
                "Hw(v: String)",
                r#"<legend>"a"</legend>{#if v == "x"}<p>"p"</p>{/if}"#,
            )],
            r#"<fieldset disabled={other == "z"}><Hw v={me} /><button type="button" on:press=LOG>"go"</button></fieldset>"#,
        ),
        (
            "one beside a view that has a set of its own for some",
            &[(
                "Hw(v: String)",
                r#"<legend>"a"</legend>{#if v == "x"}<fieldset><legend>"a"</legend><b>"c"</b></fieldset>{/if}"#,
            )],
            r#"<fieldset disabled={other == "z"}><Hw v={me} /><button type="button" on:press=LOG>"go"</button></fieldset>"#,
        ),
        (
            "one beside a view of a set with one for some",
            &[
                (
                    "Gw(v: String)",
                    r#"{#if v == "x"}<legend>"a"</legend>{/if}"#,
                ),
                (
                    "Hw(v: String)",
                    r#"<legend>"a"</legend><fieldset><Gw v={v} /></fieldset>"#,
                ),
            ],
            r#"<fieldset disabled={other == "z"}><Hw v={me} /><button type="button" on:press=LOG>"go"</button></fieldset>"#,
        ),
    ]);
}

/// That each is in something that may shut is not that one thing shuts both.
#[test]
fn a_radio_button_waits_with_another_only_where_one_thing_shuts_both() {
    heard(&[
        (
            "one in a set that waits, and one in a section that does",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Ra /></fieldset><section hidden={other == "z"}><Rb v={me} /></section><button>"go"</button></form>"#,
        ),
        (
            "both in the one set",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Ra /><Rb v={me} /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "both in the one set, each in a view of a view",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
                ("Sa()", "<p><Ra /></p>"),
                ("Sb(v: String)", "<p><Rb v={v} /></p>"),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Sa /><Sb v={me} /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one that is hidden, in the legend of the set",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><legend>"l"<Rb v={me} /></legend><Ra /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one that is hidden, and one in a set of its own in that",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><fieldset disabled={shared == "a"}><Ra /></fieldset><Rb v={me} /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "both, that one hidden, in the one set",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" hidden />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Ra /><Rb v={me} /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "each in a view that shuts it",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
                (
                    "Sa()",
                    r#"<fieldset disabled={other == "z"}><Ra /></fieldset>"#,
                ),
                (
                    "Sb(v: String)",
                    r#"<section hidden={other == "z"}><Rb v={v} /></section>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Sa /><Sb v={me} /><button>"go"</button></form>"#,
        ),
        (
            "one that a view shuts, in the one set",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" hidden />"#,
                ),
                (
                    "Sa()",
                    r#"<fieldset disabled={shared == "a"}><Ra /></fieldset>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Sa /><Rb v={me} /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one in the set and in a section",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Ra /><Rb v={shared} /></fieldset><section hidden={other == "z"}><Rb v={me} /></section><button>"go"</button></form>"#,
        ),
        (
            "one in a section and in the set",
            &[
                (
                    "Ra()",
                    r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
                ),
                (
                    "Rb(v: String)",
                    r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><Rb v={me} /></section><fieldset disabled={other == "z"}><Ra /><Rb v={shared} /></fieldset><button>"go"</button></form>"#,
        ),
    ]);
}

/// That a `<label>` is there tells what it is of, though it tells nothing of a reader.
#[test]
fn a_label_is_heard_by_what_it_is_of_whichever_is_read_first() {
    heard(&[
        (
            "one around a view of a view of the button",
            &[
                ("Btn()", r#"<button>"b"</button>"#),
                ("Bar()", "<p><Btn /></p>"),
                (
                    "Fd(v: String)",
                    r#"<input required aria-label="n" value={if v == "x" { "a" } else { "" }} />"#,
                ),
            ],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Fd v={me} /><label accesskey="s">"Save"<Bar /></label></form></section>"#,
        ),
        (
            "the same, the button last",
            &[
                (
                    "Fd(v: String)",
                    r#"<input required aria-label="n" value={if v == "x" { "a" } else { "" }} />"#,
                ),
                ("Bar()", "<p><Btn /></p>"),
                ("Btn()", r#"<button>"b"</button>"#),
            ],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Fd v={me} /><label accesskey="s">"Save"<Bar /></label></form></section>"#,
        ),
        (
            "one around a view of the button",
            &[("Btn()", r#"<button>"b"</button>"#)],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><input type="checkbox" required aria-label="n" checked={me == "x"} /><label accesskey="s">"Save"<Btn /></label></form></section>"#,
        ),
        (
            "one that names it by what it is given",
            &[
                ("Btn(i: String)", r#"<button id={i}>"b"</button>"#),
                ("Lb(i: String)", r#"<label for={i}>"Save"</label>"#),
                (
                    "Fo(i: String, v: String)",
                    r#"<form on:submit|prevent=«LOG><Btn i={i} /><input type="checkbox" required aria-label="n" checked={v == "x"} /></form>"#,
                ),
            ],
            r#"<Lb i={shared} /><section hidden={other == "z"}><Fo i={shared} v={me} /></section>"#,
        ),
        (
            "one around a section with a form of views",
            &[
                ("Btn()", r#"<button>"b"</button>"#),
                ("Bar()", "<p><Btn /></p>"),
                (
                    "Fd(v: String)",
                    r#"<input required aria-label="n" value={if v == "x" { "a" } else { "" }} />"#,
                ),
            ],
            r#"<label>"Save"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Bar /><Fd v={me} /></form></section></label>"#,
        ),
    ]);
}

/// A radio button that nobody sees is chosen by its `<label>`, and that lets the one
/// that was checked be chosen again.
#[test]
fn the_others_of_a_group_are_chosen_by_their_labels() {
    heard(&[
        (
            "one with a label for some",
            &[],
            r#"<fieldset><input type="radio" id="free" name="plan" value="free" checked on:change=«LOG /><label for="free">"Free"</label><input type="radio" id="gold" name="plan" value="gold" hidden />{#if me == "x"}<label for="gold">"Gold"</label>{/if}</fieldset>"#,
        ),
        (
            "one with a label for all",
            &[],
            r#"<fieldset><input type="radio" id="free" name="plan" value="free" checked on:change=LOG /><label for="free">"Free"</label><input type="radio" id="gold" name="plan" value="gold" hidden /><label for="gold">"Gold"</label></fieldset>"#,
        ),
        (
            "one with a label that some see",
            &[],
            r#"<input type="radio" id="free" name="plan" value="free" hidden checked on:change=«LOG /><label for="free">"Free"</label><input type="radio" id="gold" name="plan" value="gold" hidden /><section hidden={me == "x"}><label for="gold">"Gold"</label></section>"#,
        ),
        (
            "one with a text for some in its label",
            &[],
            r#"<input type="radio" id="free" name="plan" value="free" checked on:change=«LOG /><label for="free">"Free"</label><input type="radio" id="gold" name="plan" value="gold" hidden /><label for="gold">{#if me == "x"}"Gold"{/if}</label>"#,
        ),
        (
            "one that is asked for in a view",
            &[(
                "Off()",
                r#"<input type="radio" name="p" value="a" aria-label="a" required disabled />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><Off /><input type="radio" name="p" value="b" id="r" aria-label="n" hidden />{#if me == "x"}<label for="r">"r"</label>{/if}<button>"b"</button></form>"#,
        ),
        (
            "the same in a set that waits",
            &[(
                "Off()",
                r#"<input type="radio" name="p" value="a" aria-label="a" required />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Off /></fieldset><input type="radio" name="p" value="b" id="r" aria-label="n" hidden />{#if me == "x"}<label for="r">"r"</label>{/if}<button>"b"</button></form>"#,
        ),
        (
            "one that is asked for in a view, with a label for all",
            &[(
                "Off()",
                r#"<input type="radio" name="p" value="a" aria-label="a" required disabled />"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><Off /><input type="radio" name="p" value="b" id="r" aria-label="n" hidden /><label for="r">"r"</label><button>"b"</button></form>"#,
        ),
    ]);
}

/// What is written here is a control, whatever a view in it has.
#[test]
fn a_button_that_holds_a_view_is_one_all_the_same() {
    heard(&[
        (
            "one with a picture, for some",
            &[("Icon()", r#"<svg aria-hidden="true"></svg>"#)],
            r#"<label>"t"{#if me == "x"}<button type="button" aria-label="e"><Icon /></button>{/if}<input type="checkbox" aria-label="n" hidden on:change=«LOG /></label>"#,
        ),
        (
            "one for all",
            &[("Icon()", r#"<svg aria-hidden="true"></svg>"#)],
            r#"<label>"t"<button type="button" aria-label="e"><Icon /></button><input type="checkbox" aria-label="n" hidden on:change=LOG /></label>"#,
        ),
        (
            "one after the box",
            &[("Icon()", r#"<svg aria-hidden="true"></svg>"#)],
            r#"<label>"t"<input type="checkbox" aria-label="n" hidden on:change=LOG />{#if me == "x"}<button type="button" aria-label="e"><Icon /></button>{/if}</label>"#,
        ),
        (
            "a list whose options a view has",
            &[("Opts()", r#"<option value="a">"a"</option>"#)],
            r#"<label>"t"{#if me == "x"}<select aria-label="s"><Opts /></select>{/if}<input type="checkbox" aria-label="n" hidden on:change=«LOG /></label>"#,
        ),
        (
            "a view that has only a picture, for some",
            &[("Icon()", r#"<svg aria-hidden="true"></svg>"#)],
            r#"<label>"t"{#if me == "x"}<Icon />{/if}<input type="checkbox" aria-label="n" hidden on:change=LOG /></label>"#,
        ),
    ]);
}

/// A text in a `<label>` presses that one, and none around it.
#[test]
fn a_label_that_a_view_is_does_what_it_is_of() {
    heard(&[
        (
            "a view that is one, in a label",
            &[(
                "Zz()",
                r#"<label>"t"<input type="checkbox" aria-label="o" /></label>"#,
            )],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=«LOG /><label for="c"><Zz /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
        (
            "one beside a text",
            &[(
                "Zz()",
                r#"<label>"t"<input type="checkbox" aria-label="o" /></label>"#,
            )],
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=LOG /><label for="c">"u"<Zz /></label>{#if me == "x"}<label for="c">"m"</label>{/if}"#,
        ),
    ]);
}

/// Enter presses the first, where there is a field.
#[test]
fn enter_presses_a_button_that_nobody_sees_beside_one_that_waits() {
    heard(&[
        (
            "a view with one that waits",
            &[(
                "Save()",
                r#"<button disabled={other == "z"}>"Save"</button>"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><button hidden={other == "z"}>"Next"</button>{#if me == "x"}<input aria-label="Note" name="note" />{/if}<Save /></form>"#,
        ),
        (
            "the first in a section that is hidden",
            &[(
                "Save()",
                r#"<button disabled={other == "z"}>"Save"</button>"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden><button>"Next"</button></section>{#if me == "x"}<input aria-label="Note" name="note" />{/if}<Save /></form>"#,
        ),
        (
            "each in a view",
            &[
                ("Nx()", r#"<button hidden={other == "z"}>"Next"</button>"#),
                (
                    "Save()",
                    r#"<button disabled={other == "z"}>"Save"</button>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Nx />{#if me == "x"}<input aria-label="Note" name="note" />{/if}<Save /></form>"#,
        ),
        (
            "the field in a view",
            &[
                (
                    "Save()",
                    r#"<button disabled={other == "z"}>"Save"</button>"#,
                ),
                (
                    "Nt(v: String)",
                    r#"{#if v == "x"}<input aria-label="Note" name="note" />{/if}"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><button hidden={other == "z"}>"Next"</button><Nt v={me} /><Save /></form>"#,
        ),
        (
            "a view with one that is on",
            &[("Save()", r#"<button>"Save"</button>"#)],
            r#"<form id="f" on:submit|prevent=LOG><button hidden={other == "z"}>"Next"</button>{#if me == "x"}<input aria-label="Note" name="note" />{/if}<Save /></form>"#,
        ),
        (
            "no other than the one that waits",
            &[(
                "Save()",
                r#"<button disabled={other == "z"}>"Save"</button>"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input aria-label="Note" name="note" />{/if}<Save /></form>"#,
        ),
        (
            "two that wait",
            &[(
                "Save()",
                r#"<button disabled={other == "z"}>"Save"</button>"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input aria-label="Note" name="note" />{/if}<button disabled={other == "z"}>"go"</button><Save /></form>"#,
        ),
        (
            "a field for all",
            &[(
                "Save()",
                r#"<button disabled={other == "z"}>"Save"</button>"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><button hidden={other == "z"}>"Next"</button><input aria-label="n" /><Save /></form>"#,
        ),
    ]);
}

/// An `accesskey` presses what it is on, and so all that is around it, though nobody
/// sees that.
#[test]
fn a_key_in_a_button_presses_it() {
    heard(&[
        (
            "one that some have, in a section that waits",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
        (
            "one that all have",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><u accesskey="s">"S"</u>"ave"</button></form></section>"#,
        ),
        (
            "one in more than one",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button><b><i>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}</i></b>"ave"</button></form></section>"#,
        ),
        (
            "one in a view",
            &[(
                "Kv(v: String)",
                r#"{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button><Kv v={me} />"ave"</button></form></section>"#,
        ),
        (
            "one of a view that all have",
            &[("Ky()", r#"<u accesskey="s">"S"</u>"#)],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><Ky />"ave"</button></form></section>"#,
        ),
        (
            "one of a view that some have",
            &[("Ky()", r#"<u accesskey="s">"S"</u>"#)],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>{#if me == "x"}<Ky />{/if}"ave"</button></form></section>"#,
        ),
        (
            "one in a button of a view",
            &[(
                "Bt(v: String)",
                r#"<button>{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Bt v={me} /></form></section>"#,
        ),
        (
            "one in a label of the button",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button id="b">"b"</button><label for="b">{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</label></form></section>"#,
        ),
        (
            "one in a label around a box",
            &[],
            r#"<section hidden={other == "z"}><label>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"<input type="checkbox" on:change=«LOG /></label></section>"#,
        ),
        (
            "one in a button that is pressed",
            &[],
            r#"<section hidden={other == "z"}><button on:press=«LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></section>"#,
        ),
        (
            "one in a summary",
            &[],
            r#"<section hidden={other == "z"}><details><summary on:press=«LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</summary></details></section>"#,
        ),
        (
            "one in a button that is hidden itself",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><button hidden={other == "z"}>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form>"#,
        ),
        (
            "one that is empty for some",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button><u accesskey={if me == "x" { "s" } else { "" }}>"S"</u>"ave"</button></form></section>"#,
        ),
        (
            "one where the button is seen",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><button>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form>"#,
        ),
        (
            "one where that is off",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><button disabled={other == "z"}>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form>"#,
        ),
        (
            "one beside the button",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}<button>"ave"</button></form></section>"#,
        ),
        (
            "one beside another that all have",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><u accesskey="s">"S"</u>{#if me == "x"}<u accesskey="t">"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
        (
            "one in a button that has its own",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button accesskey="s">{#if me == "x"}<u accesskey="t">"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
        (
            "one in a button whose own is empty",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button accesskey="">{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
        (
            "one beside another that some have",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>{#if me == "x"}<u accesskey="t">"S"</u>{/if}{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
        (
            "one on what has a text for some in it",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><u accesskey="s">"S"{#if me == "x"}"T"{/if}</u>"ave"</button></form></section>"#,
        ),
        (
            "one in a view that is given one",
            &[(
                "Ky(v: String)",
                r#"<b title={v}><u accesskey="s">"S"</u></b>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><Ky v={me} />"ave"</button></form></section>"#,
        ),
        (
            "one on a button in a label of another",
            &[],
            r#"<section hidden={other == "z"}><input type="checkbox" id="c" aria-label="n" on:change=LOG /><label for="c">"t"{#if me == "x"}<button type="button" accesskey="s">"S"</button>{/if}</label></section>"#,
        ),
        (
            "one of an option in a label of another",
            &[],
            r#"<section hidden={other == "z"}><input type="checkbox" id="c" aria-label="n" on:change=LOG /><label for="c">"t"<select aria-label="s"><option>"a"</option>{#if me == "x"}<option accesskey="s">"b"</option>{/if}</select></label></section>"#,
        ),
        (
            "one in a label, all in a view",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=«LOG><button id="b">"b"</button><label for="b">{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one on that label, for some",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=«LOG><button id="b">"b"</button><label for="b" accesskey={if v == "x" { "s" } else { "" }}>"Save"</label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one on that label, for all",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=LOG><button id="b">"b"</button><label for="b" accesskey="s">"Save"</label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one in that label, for all",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=LOG><button id="b">"b"</button><label for="b"><u accesskey="s">"S"</u>"ave"</label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one in a label, all in a view that is seen",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=LOG><button id="b">"b"</button><label for="b">{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</label></form>"#,
            )],
            "<Zv v={me} />",
        ),
        (
            "one in a button elsewhere, all in a view",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=«LOG><input aria-label="n" /></form><button form="f">{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one on that button, for some",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=«LOG><input aria-label="n" /></form><button form="f" accesskey={if v == "x" { "s" } else { "" }}>"b"</button>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one on that button, for all",
            &[(
                "Zv(v: String)",
                r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" /></form><button form="f" accesskey="s">"b"</button>"#,
            )],
            r#"<section hidden={other == "z"}><Zv v={me} /></section>"#,
        ),
        (
            "one in a label of a button of a view, in a form here",
            &[(
                "Zv(v: String)",
                r#"<button id="b">"b"</button><label for="b">{#if v == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</label>"#,
            )],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><Zv v={me} /></form></section>"#,
        ),
        (
            "one in a button that some have, beside another",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG><button>"b"</button>{#if me == "x"}<button><u accesskey="p">"p"</u></button>{/if}</form></section>"#,
        ),
        (
            "one in a label that some have, beside a box",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<label><u accesskey="p">"p"</u><input type="checkbox" /></label>{/if}</section></form>"#,
        ),
        (
            "a view with a text that some have and no key",
            &[("Kv(v: String)", r#"{#if v == "x"}<u>"S"</u>{/if}"#)],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button><Kv v={me} />"ave"</button></form></section>"#,
        ),
        (
            "a text that some have and no key",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG><button>{#if me == "x"}<u>"S"</u>{:else}"S"{/if}"ave"</button></form></section>"#,
        ),
    ]);
}

/// Which `<legend>` is the first tells what is in one, and nothing of the rest of its
/// set.
#[test]
fn what_is_beside_a_legend_waits_on_none() {
    heard(&[
        (
            "beside a view with a legend and a set of its own",
            &[(
                "Lg(v: String)",
                r#"<legend>"a"</legend>{#if v == "x"}<fieldset><legend>"a"</legend></fieldset>{/if}"#,
            )],
            r#"<fieldset disabled={other == "z"}><Lg v={me} /><legend>"b"<button type="button" on:press=LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "beside a view with a legend and a set that has a view",
            &[
                (
                    "Lg(v: String)",
                    r#"<legend>"a"</legend>{#if v == "x"}<fieldset><Lh /></fieldset>{/if}"#,
                ),
                ("Lh()", r#"<legend>"a"</legend>"#),
            ],
            r#"<fieldset disabled={other == "z"}><Lg v={me} /><legend>"b"<button type="button" on:press=LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "beside a legend that a view has of a view",
            &[
                ("Lg(v: String)", r#"{#if v == "x"}<Lh />{/if}"#),
                ("Lh()", r#"<legend>"a"</legend>"#),
            ],
            r#"<fieldset disabled={other == "z"}><Lg v={me} /><legend>"b"<button type="button" on:press=«LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "one of two, in a view",
            &[(
                "Lg(v: String)",
                r#"{#if v == "x"}<legend>"Admin"</legend>{:else}<legend>"Reader"</legend>{/if}"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Lg v={me} /><button>"Save"</button></fieldset></form>"#,
        ),
        (
            "the same in the page",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}>{#if me == "x"}<legend>"Admin"</legend>{:else}<legend>"Reader"</legend>{/if}<button>"Save"</button></fieldset></form>"#,
        ),
        (
            "a second that some have, in a view",
            &[(
                "Lg(v: String)",
                r#"<legend>"Who"</legend>{#if v == "x"}<legend>"b"</legend>{/if}"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><Lg v={me} /><button>"Save"</button></fieldset></form>"#,
        ),
        (
            "one that some have, and a button in the other",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}>{#if me == "x"}<legend>"a"</legend>{/if}<legend>"b"<button>"Save"</button></legend></fieldset></form>"#,
        ),
        (
            "one that some have in a view, and a button in the other",
            &[(
                "Lg(v: String)",
                r#"{#if v == "x"}<legend>"a"</legend>{/if}"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Lg v={me} /><legend>"b"<button>"Save"</button></legend></fieldset></form>"#,
        ),
        (
            "one that some have, and a button in the other, in a set that is on",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset>{#if me == "x"}<legend>"a"</legend>{/if}<legend>"b"<button>"Save"</button></legend></fieldset></form>"#,
        ),
        (
            "two in a view, in a set that is on",
            &[(
                "Lg(v: String)",
                r#"{#if v == "x"}<legend>"a"</legend>{/if}<legend>"b"<button type="button" on:press=LOG>"go"</button></legend>"#,
            )],
            "<fieldset><Lg v={me} /></fieldset>",
        ),
        (
            "a button that is pressed, in the other, in a set that is on",
            &[],
            r#"<fieldset>{#if me == "x"}<legend>"a"</legend>{/if}<legend>"b"<button type="button" on:press=LOG>"go"</button></legend></fieldset>"#,
        ),
        (
            "one that some have in a view, and a button beside it there",
            &[(
                "Lg(v: String)",
                r#"{#if v == "x"}<legend>"a"</legend>{/if}<button type="button" on:press=LOG>"go"</button>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Lg v={me} /></fieldset>"#,
        ),
        (
            "two in a view, and a button in the second",
            &[(
                "Lg(v: String)",
                r#"{#if v == "x"}<legend>"a"</legend>{/if}<legend>"b"<button>"Save"</button></legend>"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Lg v={me} /></fieldset></form>"#,
        ),
    ]);
}

/// A browser gives a button that is `disabled` what a key does to something in it.
#[test]
fn a_key_in_a_button_that_is_off_presses_it() {
    heard(&[
        (
            "one for some",
            &[],
            r#"<button type="button" disabled on:press=«LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
        ),
        (
            "one for some, in a set that is off",
            &[],
            r#"<fieldset disabled><button type="button" on:press=«LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></fieldset>"#,
        ),
        (
            "one for some, in a set that is off at times",
            &[],
            r#"<fieldset disabled={other == "z"}><button type="button" on:press=«LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></fieldset>"#,
        ),
        (
            "one for some, in a view in such a set",
            &[(
                "Bv(x: String)",
                r#"<button type="button" on:press=«LOG>{#if x == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Bv x={me} /></fieldset>"#,
        ),
        (
            "one in a view, for some",
            &[(
                "Kv(x: String)",
                r#"{#if x == "x"}<u accesskey="s">"S"</u>{/if}"#,
            )],
            r#"<button type="button" disabled on:press=«LOG><Kv x={me} />"b"</button>"#,
        ),
        (
            "one for all",
            &[],
            r#"<button type="button" disabled on:press=LOG><u accesskey="s">"S"</u>"ave"</button>"#,
        ),
        (
            "one for some, in one that is on",
            &[],
            r#"<button type="button" on:press=LOG>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
        ),
        (
            "one for some, in a view that is on",
            &[(
                "Bv(x: String)",
                r#"<button type="button" on:press=LOG>{#if x == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button>"#,
            )],
            "<Bv x={me} />",
        ),
        (
            "one for some, in what nothing disables",
            &[],
            r#"<fieldset disabled={other == "z"}><div role="button" tabindex="0" aria-label="g" on:press=LOG>"sa"{#if me == "x"}<u accesskey="s">"v"</u>{/if}</div></fieldset>"#,
        ),
        (
            "one for some, in a button that is off and submits",
            &[],
            r#"<form on:submit|prevent=LOG><button disabled>{#if me == "x"}<u accesskey="s">"S"</u>{:else}"S"{/if}"ave"</button></form>"#,
        ),
        (
            "a link for some",
            &[],
            r#"<button type="button" disabled on:press=«LOG>{#if me == "x"}<a href="/P">"a"</a>{/if}"b"</button>"#,
        ),
        (
            "beside a field for all",
            &[],
            r#"<fieldset disabled={other == "z"}><button on:press=«LOG><input aria-label="n" accesskey="o" />{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></fieldset>"#,
        ),
        (
            "a link for some, beside a key for all",
            &[],
            r##"<fieldset disabled={other == "z"}><button on:press=LOG><u accesskey="o">"o"</u>{#if me == "x"}<a href="#e">"l"</a>{/if}</button></fieldset>"##,
        ),
        (
            "a link for some, beside a field for all",
            &[],
            r##"<fieldset disabled={other == "z"}><button on:press=«LOG><input aria-label="n" />{#if me == "x"}<a href="#e">"l"</a>{/if}</button></fieldset>"##,
        ),
        (
            "a link for all",
            &[],
            r#"<button type="button" disabled on:press=LOG>{#if me == "x"}<a href="/P">"a"</a>{/if}<a href="/P">"b"</a></button>"#,
        ),
        (
            "one of its own, and one in it for some",
            &[],
            r#"<button type="button" disabled accesskey="t" on:press=«LOG>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"b"</button>"#,
        ),
    ]);
}

/// Its form asks nothing of it, and asks its group for one: it is that where it is
/// `checked`, and no reader can check it.
#[test]
fn a_radio_button_that_is_off_answers_for_its_group() {
    heard(&[
        (
            "beside one that nobody sees",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={me != "x"} /></fieldset><section hidden={other != "z"}><input type="radio" name="q" value="2" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
        (
            "in a view, beside one that nobody sees",
            &[(
                "Ra(x: String)",
                r#"<input type="radio" name="q" value="1" aria-label="n" required checked={x != "x"} />"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other != "z"}><Ra x={me} /></fieldset><section hidden={other != "z"}><input type="radio" name="q" value="2" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
        (
            "each in a view",
            &[
                (
                    "Ra(x: String)",
                    r#"<input type="radio" name="q" value="1" aria-label="n" required checked={x != "x"} />"#,
                ),
                (
                    "Rb()",
                    r#"<input type="radio" name="q" value="2" aria-label="n" />"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other != "z"}><Ra x={me} /></fieldset><section hidden={other != "z"}><Rb /></section><button>"b"</button></form>"#,
        ),
        (
            "each shut in its view",
            &[
                (
                    "Ra(x: String)",
                    r#"<fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={x != "x"} /></fieldset>"#,
                ),
                (
                    "Rb()",
                    r#"<section hidden={other != "z"}><input type="radio" name="q" value="2" aria-label="n" /></section>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Ra x={me} /></fieldset><fieldset disabled={other == "z"}><Rb /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "each shut in its view, and a button outside",
            &[
                (
                    "Ra(x: String)",
                    r#"<fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={x != "x"} /></fieldset>"#,
                ),
                (
                    "Rb()",
                    r#"<section hidden={other != "z"}><input type="radio" name="q" value="2" aria-label="n" /></section>"#,
                ),
            ],
            r#"<form id="f" on:submit|prevent=«LOG><Ra x={me} /><Rb /></form><button form="f">"b"</button>"#,
        ),
        (
            "beside one that anyone can choose",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={me != "x"} /></fieldset><input type="radio" name="q" value="2" aria-label="n" /><button>"b"</button></form>"#,
        ),
        (
            "beside one that its label chooses",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={me != "x"} /></fieldset><section hidden={other != "z"}><input type="radio" name="q" id="r" value="2" aria-label="n" /></section><label for="r">"t"</label><button>"b"</button></form>"#,
        ),
        (
            "beside none",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={me != "x"} /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "beside one that is off too",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" required checked={me != "x"} /><input type="radio" name="q" value="2" aria-label="n" /></fieldset><button>"b"</button></form>"#,
        ),
        (
            "one that is not required",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other != "z"}><input type="radio" name="q" value="1" aria-label="n" checked={me != "x"} /></fieldset><section hidden={other != "z"}><input type="radio" name="q" value="2" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
    ]);
}

/// A `<details>` whose `<summary>` is `hidden` shows nothing.
#[test]
fn what_nobody_sees_of_a_details_is_nothing_to_press() {
    heard(&[
        (
            "a summary that keeps its press",
            &[],
            r#"<div role="group" tabindex="0" on:press=«LOG><details><summary on:press|stop={() => { keep("p") }}>"M"</summary></details>{#if me == "x"}<button type="button">"E"</button>{/if}</div>"#,
        ),
        (
            "what a summary that keeps its press opens",
            &[],
            r#"<details open={me == "x"}><summary on:press|stop={() => { other = "c" }}>"M"</summary><button type="button" on:press=LOG>"Go"</button></details>"#,
        ),
        (
            "a summary with a key",
            &[],
            r#"<ul><li role="option" tabindex="0" on:press=LOG><details><summary accesskey="m">"More"</summary><p>"d"</p></details>{#if me == "x"}<button type="button">"E"</button>{/if}</li></ul>"#,
        ),
        (
            "hidden for some",
            &[],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=«LOG><details><summary hidden={me == "x"}>"s"</summary><b>"t"</b></details></div>"#,
        ),
        (
            "a hidden one for some",
            &[],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=«LOG><details>{#if me == "x"}<summary hidden>"s"</summary>{/if}<b>"t"</b></details></div>"#,
        ),
        (
            "a hidden one, and open for some",
            &[],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=«LOG><details open={me == "x"}><summary hidden>"s"</summary><b>"t"</b></details></div>"#,
        ),
        (
            "one that anyone sees",
            &[],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=LOG><details open={me == "x"}><summary>{me}</summary><b>"t"</b></details></div>"#,
        ),
        (
            "one in a view",
            &[("Sv(x: String)", r#"<summary>"s"</summary>"#)],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=LOG><details><Sv x={me} /><b>"t"</b></details></div>"#,
        ),
        (
            "none",
            &[],
            r#"<div role="button" tabindex="0" aria-label="g" on:press=LOG><details>{me}</details></div>"#,
        ),
    ]);
}

/// Whatever else that view shows, a text or a name.
#[test]
fn a_key_in_a_view_presses_what_is_around_it() {
    heard(&[
        (
            "beside a text",
            &[(
                "Zl(v: String)",
                r#"<span>"Publish"</span>{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "beside a text, in a view of a view",
            &[
                ("Zl(v: String)", r#"<span>"Publish"</span><Zk v={v} />"#),
                (
                    "Zk(v: String)",
                    r#"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
                ),
            ],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "on what is empty",
            &[(
                "Zl(v: String)",
                r#"<span>"Publish"</span>{#if v == "x"}<i accesskey="s"></i>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "on a card",
            &[(
                "Zl(v: String)",
                r#"<span>"Publish"</span>{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><div role="button" tabindex="0" aria-label="g" on:press=«LOG><Zl v={me} /></div></section>"#,
        ),
        (
            "a letter in a label there",
            &[(
                "Zl(v: String)",
                r#"{#if v == "x"}<label><u accesskey="s">"S"</u></label>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button>"Go"<Zl v={me} /></button></form></section>"#,
        ),
        (
            "on an iframe there",
            &[(
                "Zl(v: String)",
                r#"{#if v == "x"}<iframe title="a" accesskey="s"></iframe>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button>"Go"<Zl v={me} /></button></form></section>"#,
        ),
        (
            "on a link there, in a form that hears it",
            &[(
                "Zl(v: String)",
                r##"{#if v == "x"}<a href="#e" accesskey="s">"S"</a>{/if}"##,
            )],
            r#"<form on:press=«LOG><button hidden={other == "z"}>"Save"<Zl v={me} /></button></form>"#,
        ),
        (
            "for all, beside a name",
            &[("Zl(v: String)", r#"<b>{v}</b><kbd accesskey="s">"S"</kbd>"#)],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "for all, in a view of a view",
            &[
                ("Zl(v: String)", "<b>{v}</b><Zk />"),
                ("Zk()", r#"<kbd accesskey="s">"S"</kbd>"#),
            ],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "none, beside a name",
            &[("Zl(v: String)", "<b>{v}</b>")],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><Zl v={me} /></button></form></section>"#,
        ),
        (
            "in a link there",
            &[(
                "Zl(v: String)",
                r#"<a href="/P">{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"a"</a>"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><Zl v={me} />"b"</button></form></section>"#,
        ),
        (
            "in a link here",
            &[(
                "Zl(v: String)",
                r#"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><a href="/P"><Zl v={me} />"a"</a>"b"</button></form></section>"#,
        ),
    ]);
}

/// One letter, on what is there. A `<label>` in a button passes a press of it on, and
/// what a key presses is heard by all that is around it.
#[test]
fn a_key_is_what_a_browser_takes_for_one() {
    heard(&[
        (
            "two letters",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><i accesskey="t 1">"t"</i>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "a word",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><i accesskey="save">"t"</i>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "a space",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><i accesskey=" ">"t"</i>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "one in a template",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button><template><kbd accesskey="s">"S"</kbd></template>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "on a part, by who sees it",
            &[],
            r#"<form on:submit|prevent=LOG><section accesskey={me} hidden={other == "z"}><button>"Save"</button></section></form>"#,
        ),
        (
            "one letter",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><i accesskey="t">"t"</i>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "on a hidden input",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button>"Go"<input type="hidden" name="q" value="1" accesskey="p" />{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form></section>"#,
        ),
        (
            "on a hidden input for all, in a panel",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><input type="hidden" name="q" value="1" accesskey="n" /><h2>"N"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</h2></form></section>"#,
        ),
        (
            "on a link for all, in a panel",
            &[],
            r##"<section hidden={other == "z"}><form on:press=LOG><a href="#e" accesskey="n">"N"</a><h2>"T"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</h2></form></section>"##,
        ),
        (
            "on what is no link, in a button",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button>"Go"{#if me == "x"}<a accesskey="s">"S"</a>{/if}</button></form></section>"#,
        ),
        (
            "on a button for some, beside a box in its label",
            &[],
            r#"<section hidden={other == "z"}><form on:change=LOG><label>"t"<input type="checkbox" />{#if me == "x"}<button type="button" accesskey="p">"h"</button>{/if}</label></form></section>"#,
        ),
        (
            "on a text for all, in a panel",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><textarea aria-label="n" accesskey="n"></textarea><h2>"N"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</h2></form></section>"#,
        ),
        (
            "on a label of something else for all, in a panel",
            &[],
            r#"<input type="checkbox" id="q" aria-label="q" /><section hidden={other == "z"}><form on:press=«LOG><label for="q" accesskey="n">"N"</label><p>"t"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</p></form></section>"#,
        ),
        (
            "on a button for all that is off, in a panel",
            &[],
            r#"<fieldset disabled={other == "z"}><section hidden={other == "z"}><form on:press=«LOG><button accesskey="g">"Go"</button><h2>"T"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</h2></form></section></fieldset>"#,
        ),
        (
            "of its own, on a button that is off and hidden",
            &[],
            r#"<form on:press=«LOG><button hidden={other == "z"} disabled={other == "z"} accesskey="g">"Go"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></form>"#,
        ),
        (
            "on what is empty, in what hears it",
            &[],
            r#"<div role="group" tabindex="0" on:press=«LOG>{#if me == "x"}<i accesskey="s"></i>{/if}</div>"#,
        ),
        (
            "on what is empty and hidden, in what hears it",
            &[],
            r#"<form on:press=«LOG><p hidden={other == "z"}>"Saved"{#if me == "x"}<i accesskey="s"></i>{/if}</p></form>"#,
        ),
        (
            "for all, beside a name, in what hears it",
            &[],
            r#"<div role="group" tabindex="0" on:press=LOG>{me}<kbd accesskey="s">"S"</kbd></div>"#,
        ),
        (
            "on what is empty, in a label of a box that is not seen",
            &[],
            r#"<form on:change=«LOG><label>{#if me == "x"}<i accesskey="s"></i>{/if}<input type="checkbox" aria-label="n" hidden={other == "z"} /></label></form>"#,
        ),
        (
            "on what is empty for all, there",
            &[],
            r#"<form on:change=LOG><label><i accesskey="s"></i>{me}<input type="checkbox" aria-label="n" hidden={other == "z"} /></label></form>"#,
        ),
        (
            "of its own, on a button that all see",
            &[],
            r#"<form on:submit|prevent=LOG><button accesskey="s">"Save"</button>{#if me == "x"}<button>"b"</button>{/if}</form>"#,
        ),
        (
            "on a label in a button",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=«LOG><button>{#if me == "x"}<label accesskey="s">"S"</label>{/if}"b"</button></form></section>"#,
        ),
        (
            "on a label of something else for all, and one for some",
            &[],
            r#"<input id="q" aria-label="q" /><section hidden={other == "z"}><form on:submit|prevent=«LOG><button><label for="q" accesskey="t">"S"</label>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"b"</button></form></section>"#,
        ),
        (
            "on a link in a button",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button>{#if me == "x"}<a href="/P" accesskey="s">"a"</a>{/if}"b"</button></form></section>"#,
        ),
        (
            "on a link in a button that has its own at times",
            &[],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button>{#if other == "z"}<kbd accesskey="s">"S"</kbd>{/if}{#if me == "x"}<a href="/P" accesskey="t">"a"</a>{/if}"b"</button></form></section>"#,
        ),
        (
            "on a link in a card",
            &[],
            r#"<section hidden={other == "z"}><div role="button" tabindex="0" aria-label="g" on:press=«LOG>"t"{#if me == "x"}<a href="/P" accesskey="s">"a"</a>{/if}</div></section>"#,
        ),
        (
            "on a button in a card",
            &[],
            r#"<section hidden={other == "z"}><div role="button" tabindex="0" aria-label="g" on:press=«LOG>"t"{#if me == "x"}<button type="button" accesskey="s">"a"</button>{/if}</div></section>"#,
        ),
        (
            "on a link in a card, beside a button",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><button type="button">"b"</button>{#if me == "x"}<a href="/P" accesskey="s">"a"</a>{/if}</form></section>"#,
        ),
        (
            "beside a text, in a form that is pressed",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG>"t"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form></section>"#,
        ),
        (
            "beside a button, in a form that is pressed",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><button type="button">"b"</button>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form></section>"#,
        ),
        (
            "beside a text, in a view that is not seen",
            &[(
                "Zl(v: String)",
                r#"<form on:press=«LOG>"t"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form>"#,
            )],
            r#"<section hidden={other == "z"}><Zl v={me} /></section>"#,
        ),
        (
            "beside a text, in a form that is seen",
            &[],
            r#"<form on:press=LOG>"t"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form>"#,
        ),
        (
            "for some, in a button that has its own",
            &[],
            r#"<section hidden={other == "z"}><button type="button" accesskey="t" on:press=LOG>"t"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></section>"#,
        ),
        (
            "for all and for some, in a card",
            &[],
            r#"<section hidden={other == "z"}><form on:press=LOG>"t"<kbd accesskey="s">"S"</kbd>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form></section>"#,
        ),
        (
            "two letters for all and one for some, in a card",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG>"t"<i accesskey="t 1">"t"</i>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</form></section>"#,
        ),
        (
            "on an option, in a card",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><select aria-label="n"><option>"a"</option>{#if me == "x"}<option accesskey="s">"b"</option>{/if}</select></form></section>"#,
        ),
        (
            "on an option, in a card, beside a button",
            &[],
            r#"<section hidden={other == "z"}><form on:press=«LOG><button type="button">"b"</button><select aria-label="n"><option>"a"</option>{#if me == "x"}<option accesskey="s">"b"</option>{/if}</select></form></section>"#,
        ),
        (
            "a view told of one",
            &[("Zl(accesskey: String)", "<b>{accesskey}</b>")],
            r#"<section hidden={other == "z"}><form on:submit|prevent=LOG><button><Zl accesskey={me} />"b"</button></form></section>"#,
        ),
    ]);
}

/// And so whoever has it uses what that holds.
#[test]
fn a_key_opens_a_details_by_a_summary_that_nobody_sees() {
    heard(&[
        (
            "for some",
            &[],
            r#"<details><summary hidden>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"s"</summary><input type="checkbox" aria-label="n" on:change=«LOG /></details>"#,
        ),
        (
            "for some, in a view that is one",
            &[(
                "Zs(v: String)",
                r#"<summary hidden>{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"s"</summary>"#,
            )],
            r#"<details><Zs v={me} /><input type="checkbox" aria-label="n" on:change=«LOG /></details>"#,
        ),
        (
            "for some, in one that a block may show",
            &[],
            r#"<details>{#if other == "b"}<summary hidden>"More"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</summary>{/if}<button type="button" on:press=«LOG>"Go"</button></details>"#,
        ),
        (
            "for some, in a view in one",
            &[(
                "Zl(v: String)",
                r#"<span>"s"</span>{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<details><summary hidden><Zl v={me} /></summary><input type="checkbox" aria-label="n" on:change=«LOG /></details>"#,
        ),
        (
            "for all",
            &[],
            r#"<details><summary hidden><kbd accesskey="s">"S"</kbd>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"s"</summary><input type="checkbox" aria-label="n" on:change=LOG /></details>"#,
        ),
        (
            "for some, in one that is seen",
            &[],
            r#"<details><summary>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"s"</summary><input type="checkbox" aria-label="n" on:change=LOG /></details>"#,
        ),
        (
            "for some, in what it holds",
            &[],
            r#"<details><summary hidden>"s"</summary><p>{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"t"</p><input type="checkbox" aria-label="n" on:change=LOG /></details>"#,
        ),
        (
            "of its own, for some",
            &[],
            r#"<details><summary hidden={other == "z"} accesskey={if me == "x" { "p" } else { "" }}>"More"</summary><button type="button" on:press=«LOG>"Go"</button></details>"#,
        ),
        (
            "of its own, for some, where it is always hidden",
            &[],
            r#"<details><summary hidden accesskey={if me == "x" { "p" } else { "" }}>"More"</summary><input type="checkbox" aria-label="n" on:change=«LOG /></details>"#,
        ),
        (
            "of its own, for some, in a view",
            &[(
                "Zd(v: String)",
                r#"<details><summary hidden={other == "z"} accesskey={if v == "x" { "p" } else { "" }}>"More"</summary><button type="button" on:press=«LOG>"Go"</button></details>"#,
            )],
            "<Zd v={me} />",
        ),
        (
            "of its own, for some, in a form",
            &[],
            r#"<form on:submit|prevent=«LOG><details><summary hidden={other == "z"} accesskey={if me == "x" { "p" } else { "" }}>"More"</summary><input aria-label="n" /><button>"Go"</button></details></form>"#,
        ),
        (
            "of its own, for some, where all see it",
            &[],
            r#"<details><summary accesskey={if me == "x" { "p" } else { "" }}>"More"</summary><button type="button" on:press=LOG>"Go"</button></details>"#,
        ),
        (
            "of its own, for all",
            &[],
            r#"<details><summary hidden={other == "z"} accesskey="p">"More"</summary><button type="button" on:press=LOG>"Go"</button></details>"#,
        ),
        (
            "of its own, for all, beside one in it for some",
            &[],
            r#"<details><summary hidden={other == "z"} accesskey="p">"More"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</summary><button type="button" on:press=LOG>"Go"</button></details>"#,
        ),
    ]);
}

/// A key works on what is hidden, so what has one can be used where another cannot.
#[test]
fn nothing_stands_for_another_where_there_is_a_key() {
    heard(&[
        (
            "in a view in a button, beside a public one",
            &[("Zk()", r#"<kbd accesskey="s">"S"</kbd>"#)],
            r#"<form on:submit|prevent=«LOG><textarea aria-label="n"></textarea><section hidden={other == "z"}><button>"Save"</button>{#if me == "x"}<button><Zk />"end"</button>{/if}</section></form>"#,
        ),
        (
            "on the button of a view, beside two boxes",
            &[("Zk()", r#"<button><u accesskey="s">"S"</u>"ave"</button>"#)],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</fieldset><Zk /></form>"#,
        ),
        (
            "on a help button of a view, beside a form in a panel",
            &[(
                "Zk()",
                r#"<p><button type="button"><u accesskey="h">"H"</u>"elp"</button></p>"#,
            )],
            r#"<form on:submit|prevent=LOG><Zk /><section hidden={other == "z"}><input aria-label="n" value={me} />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<button>"Save"</button></section></form>"#,
        ),
        (
            "on a heading of another form",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form><form><h2><u accesskey="m">"M"</u>"ore"</h2></form>"#,
        ),
        (
            "on the public box",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" accesskey="o" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "on the private box",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="o" />{/if}</section></form>"#,
        ),
        (
            "on both",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" accesskey="p" />{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="o" />{/if}</section></form>"#,
        ),
        (
            "on the private one, and at times on the public one",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label>{#if other == "b"}<u accesskey="p">"p"</u>{/if}"t"<input type="checkbox" /></label>{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="o" />{/if}</section></form>"#,
        ),
        (
            "on the private one, and at times on the public one itself",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" accesskey={if other == "b" { "p" } else { "" }} />{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="o" />{/if}</section></form>"#,
        ),
        (
            "on the private one, beside one with what is no key",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" accesskey="t 1" />{#if me == "x"}<input type="checkbox" aria-label="n" accesskey="o" />{/if}</section></form>"#,
        ),
        (
            "on both buttons",
            &[],
            r#"<form on:submit|prevent=LOG><section hidden={other == "z"}><button accesskey="p">"t"</button>{#if me == "x"}<button accesskey="o">"o"</button>{/if}</section></form>"#,
        ),
        (
            "on the word of the private one",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<label><u accesskey="p">"p"</u><input type="checkbox" /></label>{/if}</section></form>"#,
        ),
        (
            "on the word of the private one, in a view",
            &[(
                "Zb(v: String)",
                r#"{#if v == "x"}<label><u accesskey="p">"p"</u><input type="checkbox" /></label>{/if}"#,
            )],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><Zb v={me} /></section></form>"#,
        ),
        (
            "on an option that some have",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" /><select aria-label="n"><option>"a"</option><option>"b"</option>{#if me == "x"}<option accesskey="c">"c"</option>{/if}</select></section></form>"#,
        ),
        (
            "on an option that some have, in a set that waits",
            &[],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" /><select aria-label="n"><option>"a"</option><option>"b"</option>{#if me == "x"}<option accesskey="c">"c"</option>{/if}</select></fieldset></form>"#,
        ),
        (
            "on an option of a view, in a list that some have, in a set that waits",
            &[("Zo()", r#"<option accesskey="c">"c"</option>"#)],
            r#"<form on:change=«LOG><fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<select aria-label="n"><option>"a"</option><option>"b"</option><Zo /></select>{/if}</fieldset></form>"#,
        ),
        (
            "in a view of a view in a button, beside a public one",
            &[
                ("Zk()", r#"<kbd accesskey="s">"S"</kbd>"#),
                ("Zl()", "<b><Zk /></b>"),
            ],
            r#"<form on:submit|prevent=«LOG><textarea aria-label="n"></textarea><section hidden={other == "z"}><button>"Save"</button>{#if me == "x"}<button><Zl />"end"</button>{/if}</section></form>"#,
        ),
        (
            "in a button outside the form",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><button>"a"</button></section></form><section hidden={other == "z"}><button form="f">{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"ave"</button></section>"#,
        ),
        (
            "in a view in a button outside the form",
            &[(
                "Zk(v: String)",
                r#"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><button>"a"</button></section></form><section hidden={other == "z"}><button form="f"><Zk v={me} />"ave"</button></section>"#,
        ),
        (
            "in a label outside the form",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><section hidden={other == "z"}><button id="b">"a"</button></section></form><section hidden={other == "z"}><label for="b">{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}"ave"</label></section>"#,
        ),
        (
            "on a field in a label elsewhere",
            &[],
            r#"<label>"Find"<input accesskey="f" /></label><form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "on an option elsewhere that names a form",
            &[],
            r#"<form id="g"></form><select aria-label="n" form="g"><option accesskey="a">"a"</option></select><form on:change=LOG><section hidden={other == "z"}><input type="checkbox" aria-label="n" />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</section></form>"#,
        ),
        (
            "none, in a view in a button",
            &[("Zk()", r#"<kbd>"S"</kbd>"#)],
            r#"<form on:submit|prevent=LOG><textarea aria-label="n"></textarea><section hidden={other == "z"}><button>"Save"</button>{#if me == "x"}<button><Zk />"end"</button>{/if}</section></form>"#,
        ),
    ]);
}

/// One that is `checked` changes nothing, and another stands for it only with a key too.
#[test]
fn a_key_chooses_a_radio_button_that_nobody_sees() {
    heard(&[
        (
            "on the one",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><input type="radio" name="g" aria-label="n" accesskey="a" checked={me == "x"} /><input type="radio" name="g" aria-label="n" /></section></form>"#,
        ),
        (
            "on its word",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label><u accesskey="m">"M"</u>"onthly"<input type="radio" name="g" checked={me == "x"} /></label><label>"Yearly"<input type="radio" name="g" /></label></section></form>"#,
        ),
        (
            "on a word elsewhere",
            &[],
            r#"<label for="r" accesskey="r">"r"</label><form on:change=«LOG><section hidden={other == "z"}><input type="radio" name="g" aria-label="n" id="r" checked={me == "x"} /><input type="radio" name="g" aria-label="n" /></section></form>"#,
        ),
        (
            "on the one, in a view",
            &[(
                "Zr(v: String)",
                r#"<form on:change=«LOG><input type="radio" name="g" aria-label="n" accesskey="a" checked={v == "x"} /><input type="radio" name="g" aria-label="n" /></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zr v={me} /></section>"#,
        ),
        (
            "on its word, in a view",
            &[(
                "Zr(v: String)",
                r#"<form on:change=«LOG><label><u accesskey="m">"M"</u>"onthly"<input type="radio" name="g" checked={v == "x"} /></label><label>"Yearly"<input type="radio" name="g" /></label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zr v={me} /></section>"#,
        ),
        (
            "on both",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="radio" name="g" aria-label="n" accesskey="a" checked={me == "x"} /><input type="radio" name="g" aria-label="n" accesskey="b" /></section></form>"#,
        ),
        (
            "on both, in a view",
            &[(
                "Zr(v: String)",
                r#"<form on:change=LOG><input type="radio" name="g" aria-label="n" accesskey="a" checked={v == "x"} /><input type="radio" name="g" aria-label="n" accesskey="b" /></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zr v={me} /></section>"#,
        ),
        (
            "on the one, where all see them",
            &[],
            r#"<form on:change=LOG><input type="radio" name="g" aria-label="n" accesskey="a" checked={me == "x"} /><input type="radio" name="g" aria-label="n" /></form>"#,
        ),
        (
            "on the one of two that either has chosen, where all see them",
            &[],
            r#"<form on:change=LOG><input type="radio" name="g" aria-label="n" accesskey="a" checked={me == "x"} /><input type="radio" name="g" aria-label="n" checked={me == "y"} /></form>"#,
        ),
        (
            "on the word of both",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label><u accesskey="y">"y"</u>"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></section></form>"#,
        ),
        (
            "on the word of both, in a view",
            &[(
                "Zp(v: String)",
                r#"<form on:change=LOG><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={v == "x"} /></label><label><u accesskey="y">"y"</u>"x"<input type="radio" name="plan" value="y" checked={v == "y"} /></label></form>"#,
            )],
            r#"<section hidden={other == "z"}><Zp v={me} /></section>"#,
        ),
        (
            "on the word of both, in a popover",
            &[],
            r#"<button type="button" popovertarget="d">"Plan"</button><div popover id="d"><form on:change=LOG><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label><u accesskey="y">"y"</u>"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></form></div>"#,
        ),
        (
            "on a label beside each",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><label for="a" accesskey="m">"Monthly"</label><input type="radio" id="a" name="plan" checked={me == "x"} /><label for="b" accesskey="y">"Yearly"</label><input type="radio" id="b" name="plan" checked={me == "y"} /></section></form>"#,
        ),
        (
            "on the one, and on the word of the other",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><input type="radio" name="plan" aria-label="n" accesskey="m" checked={me == "x"} /><label><u accesskey="y">"y"</u>"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></section></form>"#,
        ),
        (
            "on the word of the one",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label>"y"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></section></form>"#,
        ),
        (
            "on the word of both, where some have the second",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label>{#if me == "y"}<u accesskey="y">"y"</u>{/if}"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></section></form>"#,
        ),
        (
            "on the word of both, where the second is there at times",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label>{#if shared == "b"}<u accesskey="y">"y"</u>{/if}"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></section></form>"#,
        ),
        (
            "on the word of a box for all, and of one for some",
            &[],
            r#"<form on:change=LOG><section hidden={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="checkbox" /></label>{#if me == "x"}<label><u accesskey="y">"y"</u>"x"<input type="checkbox" /></label>{/if}</section></form>"#,
        ),
        (
            "on the word of a box for some",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label>"m"<input type="checkbox" /></label>{#if me == "x"}<label><u accesskey="y">"y"</u>"x"<input type="checkbox" /></label>{/if}</section></form>"#,
        ),
        (
            "on the word of the one, in a popover that nothing opens",
            &[],
            r#"<div popover id="d"><form on:change=«LOG><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label>"y"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></form></div>"#,
        ),
        (
            "on the word of both, in a popover that nothing opens",
            &[],
            r#"<div popover id="d"><form on:change=LOG><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label><u accesskey="y">"y"</u>"x"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></form></div>"#,
        ),
        (
            "on the word of the one, in a set that waits",
            &[],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><label><u accesskey="m">"m"</u>"x"<input type="radio" name="plan" value="m" checked={me == "x"} /></label><label>"y"<input type="radio" name="plan" value="y" checked={me == "y"} /></label></fieldset></form>"#,
        ),
        (
            "on a label beside each, one there at times",
            &[],
            r#"<form on:change=«LOG><section hidden={other == "z"}><label for="a" accesskey="m">"Monthly"</label><input type="radio" id="a" name="plan" checked={me == "x"} />{#if shared == "b"}<label for="b" accesskey="y">"Yearly"</label>{/if}<input type="radio" id="b" name="plan" checked={me == "y"} /></section></form>"#,
        ),
        (
            "on a label beside each, one of them off at times",
            &[],
            r#"<form on:change=«LOG><label for="a" accesskey="m">"Monthly"</label><input type="radio" id="a" name="plan" checked={me == "x"} /><label for="b" accesskey="y">"Yearly"</label><input type="radio" id="b" name="plan" checked={me == "y"} disabled={other == "z"} /></form>"#,
        ),
    ]);
}

/// Where a `<fieldset>` shuts both, whichever view each is in.
#[test]
fn radio_buttons_are_shut_together_wherever_each_is_written() {
    heard(&[
        (
            "one in a view, with another label for some",
            &[(
                "Zr(v: String)",
                r#"<input type="radio" name="p" value="a" aria-label="n" required id="a" />{#if v == "x"}<label for="a">"new"</label>{/if}"#,
            )],
            r#"<form on:submit|prevent=LOG><fieldset disabled={other == "z"}><Zr v={me} /><input type="radio" name="p" value="b" aria-label="n" required /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one here that is checked for some, and one in a view",
            &[(
                "Zr()",
                r#"<input type="radio" name="p" value="b" aria-label="n" required />"#,
            )],
            r#"<form on:submit|prevent=LOG><fieldset disabled={other == "z"}><input type="radio" name="p" value="a" aria-label="n" required checked={me != "x"} /><Zr /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one here in a set of its own",
            &[(
                "Zr()",
                r#"<input type="radio" name="p" value="b" aria-label="n" hidden />"#,
            )],
            r#"<form on:submit|prevent=«LOG><fieldset disabled={other == "z"}><fieldset disabled={other == "z"}><input type="radio" name="p" value="a" aria-label="n" required checked={me != "x"} /></fieldset></fieldset><fieldset disabled={other != "z"}><Zr /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one in the legend that its view is",
            &[
                (
                    "Zr(v: String)",
                    r#"<legend>"l"<input type="radio" name="p" value="b" aria-label="n" hidden checked={v == "x"} /></legend>"#,
                ),
                (
                    "Za()",
                    r#"<input type="radio" name="p" value="a" aria-label="n" required />"#,
                ),
            ],
            r#"<form on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Zr v={me} /><Za /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "one that is off itself",
            &[(
                "Zr()",
                r#"<input type="radio" name="p" value="b" aria-label="n" hidden />"#,
            )],
            r#"<form on:submit|prevent=«LOG><fieldset disabled={other == "z"}><input type="radio" name="p" value="a" aria-label="n" required checked={me != "x"} disabled /><Zr /></fieldset><button>"go"</button></form>"#,
        ),
        (
            "two in a view, one of them in its legend",
            &[(
                "Zr()",
                r#"<legend>"l"<input type="radio" name="p" value="c" aria-label="n" hidden /></legend><input type="radio" name="p" value="b" aria-label="n" />"#,
            )],
            r#"<form on:submit|prevent=«LOG><fieldset disabled={other == "z"}><Zr /><input type="radio" name="p" value="a" aria-label="n" required checked={me != "x"} /></fieldset><button>"go"</button></form>"#,
        ),
    ]);
}

/// A `<details>`, a `<label>` or its `<summary>` does what it does itself.
#[test]
fn a_key_in_what_is_pressed_itself_is_not_enough_around_it() {
    heard(&[
        (
            "in a details in a label, beside a text",
            &[],
            r#"<form on:change=«LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><details><summary>"Why"</summary><p>"d"<u accesskey="q">"q"</u></p></details>{#if me == "x"}"mine"{/if}</label></form>"#,
        ),
        (
            "in a details in a label, beside a key",
            &[],
            r#"<form on:change=«LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><details><summary>"Why"</summary><p>"d"<u accesskey="q">"q"</u></p></details>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</label></form>"#,
        ),
        (
            "in a details in a label, in a view",
            &[(
                "Zw()",
                r#"<details><summary>"Why"</summary><p>"d"<u accesskey="q">"q"</u></p></details>"#,
            )],
            r#"<form on:change=«LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><Zw />{#if me == "x"}"mine"{/if}</label></form>"#,
        ),
        (
            "in a details in a label of a field that is asked for",
            &[],
            r#"<form on:submit|prevent=«LOG><section hidden={other == "z"}><label for="c">"Agree"<details><summary>"Why"</summary><p>"d"<u accesskey="q">"q"</u></p></details>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</label><input id="c" type="checkbox" required /></section><button>"Go"</button></form>"#,
        ),
        (
            "in a label in a label",
            &[],
            r#"<input type="checkbox" id="z" aria-label="z" /><form on:change=«LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><label for="z"><u accesskey="q">"q"</u></label>{#if me == "x"}"mine"{/if}</label></form>"#,
        ),
        (
            "in a label in a button",
            &[],
            r#"<form on:submit|prevent=«LOG><section hidden={other == "z"}><button>"Go"<label for="z"><u accesskey="q">"q"</u></label>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button></section></form><input type="checkbox" id="z" aria-label="z" />"#,
        ),
        (
            "in a summary in a button",
            &[],
            r#"<form on:submit|prevent=«LOG><section hidden={other == "z"}><button><details><summary><u accesskey="q">"q"</u></summary><p>"d"</p></details>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button></section></form>"#,
        ),
        (
            "in a label in a button that opens a popover",
            &[],
            r#"<button type="button" popovertarget="m" hidden={other == "z"}>"o"<label for="z"><u accesskey="q">"q"</u></label>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button><div popover id="m"><button type="button" on:press=«LOG>"Go"</button></div><input type="checkbox" id="z" aria-label="z" />"#,
        ),
        (
            "on a label that is pressed",
            &[],
            r#"<section hidden={other == "z"}><label for="z" accesskey="q" on:press=«LOG>"t"{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</label></section><input type="checkbox" id="z" aria-label="z" />"#,
        ),
        (
            "on a label that is pressed, in a view",
            &[(
                "Zv(v: String)",
                r#"<section hidden={other == "z"}><label for="z" accesskey="q" on:press=«LOG>"t"{#if v == "x"}<kbd accesskey="p">"P"</kbd>{/if}</label></section><input type="checkbox" id="z" aria-label="z" />"#,
            )],
            "<Zv v={me} />",
        ),
        (
            "on a formula in a button",
            &[],
            r#"<button type="button" hidden={other == "z"} on:press=«LOG>"b"<math accesskey="q"></math>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button>"#,
        ),
        (
            "in a label",
            &[],
            r#"<form on:change=LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><u accesskey="q">"q"</u>{#if me == "x"}"mine"{/if}</label></form>"#,
        ),
        (
            "in a label, beside a key",
            &[],
            r#"<form on:change=LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><u accesskey="q">"q"</u>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</label></form>"#,
        ),
        (
            "in a button",
            &[],
            r#"<form on:submit|prevent=LOG><section hidden={other == "z"}><button><u accesskey="q">"q"</u>{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button></section></form>"#,
        ),
        (
            "on what is pressed",
            &[],
            r#"<section hidden={other == "z"}><div role="button" tabindex="0" aria-label="n" accesskey="q" on:press=LOG>"t"{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</div></section>"#,
        ),
        (
            "in a view in a details in a label, in a view",
            &[
                ("Zy()", r#"<u accesskey="q">"q"</u>"#),
                (
                    "Zw()",
                    r#"<details><summary>"Why"</summary><p>"d"<Zy /></p></details>"#,
                ),
            ],
            r#"<form on:change=«LOG><input type="checkbox" id="c" aria-label="n" hidden={other == "z"} /><label for="c"><Zw />{#if me == "x"}"mine"{/if}</label></form>"#,
        ),
    ]);
}

/// Whoever has the key sees the button too.
#[test]
fn a_key_says_no_more_than_the_button_it_is_in() {
    heard(&[
        (
            "in a button that is there at times",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG>{#if menu == "a"}<button type="button">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button>{/if}</div>"#,
        ),
        (
            "in a link that is there at times",
            &[],
            r##"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG>{#if menu == "a"}<a href="#e">"Open"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</a>{/if}</div>"##,
        ),
        (
            "in a button that is hidden at times",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" hidden={other == "z"}>"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div>"#,
        ),
        (
            "in a button in what is hidden at times",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><section hidden={other == "z"}><button type="button">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></section></div>"#,
        ),
        (
            "in a button in a view that is hidden at times",
            &[(
                "Zt(v: String)",
                r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button">"Undo"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div>"#,
            )],
            r#"<section hidden={other == "z"}><Zt v={me} /></section>"#,
        ),
        (
            "beside a button that is there at times",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG>{#if menu == "a"}<button type="button">"Undo"</button>{/if}{#if me == "x"}<i accesskey="s"></i>{/if}</div>"#,
        ),
        (
            "in a button that is off, beside a key for all",
            &[],
            r#"<button type="button" disabled={other == "z"} on:press=LOG><u accesskey="q">"q"</u>"o"{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button>"#,
        ),
        (
            "in a button that is hidden and has a key for all",
            &[],
            r#"<button type="button" hidden={other == "z"} accesskey="g" on:press=LOG>"Go"{#if me == "x"}<kbd accesskey="p">"P"</kbd>{/if}</button>"#,
        ),
        (
            "in a view in a button that is there at times",
            &[(
                "Zk(v: String)",
                r#"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG>{#if menu == "a"}<button type="button">"Undo"<Zk v={me} /></button>{/if}</div>"#,
        ),
        (
            "beside a text for some and a key for all",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG>{#if me == "x"}"t"{/if}<i accesskey="q"></i></div>"#,
        ),
        (
            "in the only button, which is off at times",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%" disabled={other == "z"}>"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div>"#,
        ),
        (
            "in the only button of a view that is off at times",
            &[(
                "Zt(v: String)",
                r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%">"Undo"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div>"#,
            )],
            r#"<fieldset disabled={other == "z"}><Zt v={me} /></fieldset>"#,
        ),
        (
            "in the only button of what is off at times",
            &[],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div></fieldset>"#,
        ),
        (
            "beside the only button of what is off at times",
            &[],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%">"Undo"</button>{#if me == "x"}<i accesskey="s"></i>{/if}</div></fieldset>"#,
        ),
        (
            "on a link in the only button of what is off at times",
            &[],
            r##"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%">"Undo"{#if me == "x"}<a href="#e" accesskey="s">"S"</a>{/if}</button></div></fieldset>"##,
        ),
        (
            "in a view in the only button of what is off at times",
            &[(
                "Zk(v: String)",
                r#"{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}"#,
            )],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><button type="button" style="width:100%">"Undo"<Zk v={me} /></button></div></fieldset>"#,
        ),
        (
            "beside a text of what is off at times",
            &[],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=LOG>"t"<button type="button" style="width:100%">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div></fieldset>"#,
        ),
        (
            "beside a link of what is off at times",
            &[],
            r##"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=LOG><a href="#e">"l"</a><button type="button" style="width:100%">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></div></fieldset>"##,
        ),
        (
            "beside a key for all, in what is off at times",
            &[],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=LOG><button type="button" style="width:100%">"Undo"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button><i accesskey="q"></i></div></fieldset>"#,
        ),
        (
            "beside a button that nothing disables",
            &[],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG><button type="button" style="width:100%">"Undo"</button>{#if me == "x"}<i accesskey="s"></i>{/if}</div>"#,
        ),
        (
            "beside a button of a view, that nothing disables",
            &[(
                "Zb()",
                r#"<p><button type="button" style="width:100%">"Undo"</button></p>"#,
            )],
            r#"<div role="toolbar" tabindex="0" aria-label="n" on:press=LOG><Zb />{#if me == "x"}<i accesskey="s"></i>{/if}</div>"#,
        ),
        (
            "beside a button of a view, in what is off at times",
            &[(
                "Zb()",
                r#"<p><button type="button" style="width:100%">"Undo"</button></p>"#,
            )],
            r#"<fieldset disabled={other == "z"}><div role="toolbar" tabindex="0" aria-label="n" on:press=«LOG><Zb />{#if me == "x"}<i accesskey="s"></i>{/if}</div></fieldset>"#,
        ),
        (
            "a link for some, in a button of a view that is off at times",
            &[(
                "Zl(v: String)",
                r##"<button type="button" style="width:100%" on:press=«LOG>"Undo"{#if v == "x"}<a href="#e">"l"</a>{/if}</button>"##,
            )],
            r#"<fieldset disabled={other == "z"}><Zl v={me} /></fieldset>"#,
        ),
        (
            "a link for all and a key for some, in a button of a view that is off at times",
            &[(
                "Zl(v: String)",
                r##"<button type="button" style="width:100%" on:press=LOG>"Undo"<a href="#e">"l"</a>{#if v == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button>"##,
            )],
            r#"<fieldset disabled={other == "z"}><Zl v={me} /></fieldset>"#,
        ),
    ]);
}

/// A double press is two of the mouse.
#[test]
fn no_key_presses_twice() {
    heard(&[
        (
            "for all, beside a text for some",
            &[],
            r#"<div role="group" tabindex="0" aria-label="n" on:dblclick=«LOG>{#if me == "x"}"t"{/if}<i accesskey="q"></i></div>"#,
        ),
        (
            "for some, where nobody sees what it is in",
            &[],
            r#"<section hidden={other == "z"}><button type="button" on:dblclick=LOG>"b"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button></section>"#,
        ),
        (
            "for some, in a button that is off",
            &[],
            r#"<button type="button" disabled={other == "z"} on:dblclick=LOG>"b"{#if me == "x"}<kbd accesskey="s">"S"</kbd>{/if}</button>"#,
        ),
        (
            "on a button that is off for some",
            &[],
            r#"<button type="button" disabled={me == "x"} on:dblclick=«LOG>"b"</button>"#,
        ),
    ]);
}

/// A box that is checked is changed by a press of it, and a radio button once
/// another of its group is chosen.
#[test]
fn what_is_checked_can_still_be_changed() {
    heard(&[
        (
            "a box that is checked in a view, beside one for some",
            &[(
                "Tick()",
                r#"<input type="checkbox" aria-label="n" checked />"#,
            )],
            r#"<form on:change=LOG><Tick />{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}</form>"#,
        ),
        (
            "one that is checked for some, which hears it itself",
            &[],
            r#"<label for="i1">{#if me == "x"}"t"{/if}</label><input type="radio" id="i1" name="p" checked={me == "x"} aria-label="n" on:change=LOG /><input type="radio" name="p" aria-label="n" />"#,
        ),
        (
            "one that is checked, in what is off at times",
            &[(
                "Tick()",
                r#"<input type="checkbox" aria-label="n" checked />"#,
            )],
            r#"<form on:change=LOG><fieldset disabled={other == "z"}><Tick /></fieldset>{#if me == "x"}<fieldset disabled={other == "z"}><input type="checkbox" aria-label="n" /></fieldset>{/if}</form>"#,
        ),
    ]);
}

/// Where one button that sends a form is always there, who has another tells nothing.
#[test]
fn a_button_beside_its_form_sends_that_wherever_it_is() {
    heard(&[
        (
            "a button beside its form, in a view that nobody may see",
            &[(
                "Send(x: String)",
                r#"<form id="f" on:submit|prevent=LOG><input aria-label="n" />{#if x == "x"}<button>"p"</button>{/if}</form><button form="f">"o"</button>"#,
            )],
            "<canvas><Send x={me} /></canvas>",
        ),
        (
            "one in a view beside a form that has its own, for some",
            &[("Go(i: String)", r#"<p><button form={i}>"o"</button></p>"#)],
            r#"<form id={shared} on:submit|prevent=LOG><button>"b"</button></form>{#if me == "x"}<Go i={shared} />{/if}"#,
        ),
    ]);
}

/// What is `required` and can be chosen is given, whichever others there are.
#[test]
fn a_group_is_asked_for_one_only_of_a_radio_button_that_is_off() {
    heard(&[
        (
            "a radio button that is on, and another that is hidden at times",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" required checked={me == "x"} /><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
        (
            "one of a view that is on, and another for some that is off at times",
            &[(
                "Pick()",
                r#"<input type="radio" name="p" aria-label="n" required checked />"#,
            )],
            r#"<form id="f" on:submit|prevent=LOG><Pick /><fieldset disabled={other == "z"}>{#if me == "x"}<label>"r"<input type="radio" name="p" /></label>{/if}</fieldset><button>"b"</button></form>"#,
        ),
        (
            "one that some have and that is on, and another that is hidden at times",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input type="radio" name="p" aria-label="n" required />{/if}<section hidden={other == "z"}><input type="radio" name="p" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
        (
            "a box that is off at times, by the name of a radio button that is hidden then",
            &[],
            r#"<form id="f" on:submit|prevent=LOG><fieldset disabled={other == "z"}><input type="checkbox" name="p" aria-label="n" required checked={me == "x"} /></fieldset><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
        (
            "a radio button that is off at times, and another that is hidden then",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><fieldset disabled={other == "z"}><input type="radio" name="p" aria-label="n" required checked={me == "x"} /></fieldset><section hidden={other == "z"}><input type="radio" name="p" aria-label="n" /></section><button>"b"</button></form>"#,
        ),
    ]);
}

/// Another page may show one of the two elsewhere, or both.
#[test]
fn what_shuts_a_radio_button_is_asked_of_each_page_that_has_both() {
    let one = view(
        "Ra()",
        r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
    );
    let other = view(
        "Rb(v: String)",
        r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
    );
    let sends = |mark: &str, held: &str| {
        format!(
            r#"<form on:submit|prevent={{() => {{ {mark}ship("k"); other = "c" }}}}>{held}<button>"go"</button></form>"#
        )
    };
    let set = r#"<fieldset disabled={other == "z"}><Ra /><Rb v={me} /></fieldset>"#;
    let apart = r#"<fieldset disabled={other == "z"}><Ra /></fieldset><section hidden={other == "z"}><Rb v={me} /></section>"#;
    let hidden = r#"<section hidden={other == "z"}><Rb v={shared} /></section>"#;
    let site = |p: &str, q: &str| format!("{one}{other}{}{}", page("P", p), page("Q", q));
    judge(&[
        (
            "another page that has one of them",
            site(&sends("", set), hidden),
        ),
        (
            "another page that has the other",
            site(
                &sends("", set),
                r#"<section hidden={other == "z"}><Ra /></section>"#,
            ),
        ),
        (
            "another page that has both, apart",
            site(&sends("«", apart), &sends("«", apart)),
        ),
        (
            "one that has them apart, and one in the one set",
            site(&sends("«", set), &sends("«", apart)),
        ),
    ]);
}

/// So it is of a page and the layout around it, which are one page to who sees them.
#[test]
fn a_radio_button_in_a_page_and_in_its_layout_is_in_two_places() {
    let views = view(
        "Ra()",
        r#"<input type="radio" name="p" value="a" required aria-label="a" />"#,
    ) + &view(
        "Rb(v: String)",
        r#"<input type="radio" name="p" value="b" checked={v == "x"} aria-label="b" />"#,
    );
    let form = |mark: &str, v: &str| {
        format!(
            r#"<form on:submit|prevent={{() => {{ {mark}ship("k"); mine = "c" }}}}><fieldset disabled={{mine == "z"}}><Ra /><Rb v={{{v}}} /></fieldset><slot /><button>"go"</button></form>"#
        )
    };
    let section = r#"<section hidden={other == "z"}><Rb v={me} /></section>"#;
    judge(&[
        (
            "in a section of the page",
            views.clone() + &laid(&form("«", "mine"), &[section]),
        ),
        (
            "in the layout alone",
            views.clone() + &laid(&form("", "me"), &["<p>\"n\"</p>"]),
        ),
    ]);
}

/// Enter presses the first button of a form, whether anybody sees it.
#[test]
fn enter_presses_the_first_button_there_is() {
    let first = [(
        "First(x: String)",
        r#"<p>{#if x == "x"}<button>"a"</button>{/if}</p>"#,
    )];
    let always = [("First()", r#"<p><button>"a"</button></p>"#)];
    let hidden = [(
        "Go()",
        r#"<p><button hidden on:press=«LOG>"go"</button></p>"#,
    )];
    let form = [(
        "Form(x: String)",
        r#"<form>{#if x == "x"}<button>"a"</button>{/if}<button hidden on:press=«LOG>"go"</button><input aria-label="n" /></form>"#,
    )];
    heard(&[
        (
            "one that some readers have before it",
            &[],
            r#"<form>{#if me == "x"}<button>"a"</button>{/if}<button hidden on:press=«LOG>"go"</button><input aria-label="n" /></form>"#,
        ),
        (
            "one that a view has for some",
            &first,
            r#"<form><First x={me} /><button hidden on:press=«LOG>"go"</button><input aria-label="n" /></form>"#,
        ),
        ("all of it in a view", &form, "<Form x={me} />"),
        (
            "a view's button after one that some have",
            &hidden,
            r#"<form>{#if me == "x"}<button>"a"</button>{/if}<Go /><input aria-label="n" /></form>"#,
        ),
        (
            "one that some readers have outside the form",
            &[],
            r#"{#if me == "x"}<button form="f">"a"</button>{/if}<form id="f"><button hidden on:press=«LOG>"go"</button><input aria-label="n" /></form>"#,
        ),
        (
            "one that is disabled for some before it",
            &[],
            r#"<form><button disabled={me == "x"}>"a"</button><button hidden on:press=«LOG>"go"</button><input type="checkbox" aria-label="n" /></form>"#,
        ),
        (
            "a view's that is disabled for some before it",
            &[(
                "Off(x: String)",
                r#"<button disabled={x == "x"}>"a"</button>"#,
            )],
            r#"<form><Off x={me} /><button hidden on:press=«LOG>"go"</button><input type="checkbox" aria-label="n" /></form>"#,
        ),
        (
            "one that is always before it",
            &[],
            r#"<form><button>"a"</button>{#if me == "x"}<button>"b"</button>{/if}<button hidden on:press=LOG>"go"</button>{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
        ),
        (
            "one that some readers have after it",
            &[],
            r#"<form><button hidden on:press=LOG>"go"</button>{#if me == "x"}<button>"a"</button>{/if}<input aria-label="n" /></form>"#,
        ),
        (
            "a view's that is always before it",
            &always,
            r#"<form><First /><button on:press=LOG>"go"</button><input aria-label="n" />{#if me == "x"}<input aria-label="m" />{/if}</form>"#,
        ),
    ]);
    let go = r#"<form><button hidden on:press={() => { MARKship("k"); mine = "c" }}>"go"</button><slot /></form>"#;
    let field = r#"<input aria-label="n" />"#;
    let own = format!("{{#if me == \"x\"}}{field}{{/if}}");
    judge(&[
        (
            "a layout's button, and a page's field",
            laid(&go.replace("MARK", "«"), &[&own]),
        ),
        (
            "a layout's button, and each page's field",
            laid(&go.replace("MARK", ""), &[field, field]),
        ),
    ]);
}

/// A field in what is hidden is asked for all the same, and nobody can fill it
/// in. One in a set that is disabled is not asked for.
#[test]
fn a_form_that_is_shown_by_a_signal_is_sent_as_it_is() {
    heard(&[
        (
            "a form that is hidden",
            &[],
            r#"<form hidden={other == "z"} on:submit|prevent=LOG><input aria-label="n" value={me} required minlength="2" /><button>"go"</button></form>"#,
        ),
        (
            "a field that takes some names, and shows one",
            &[],
            r#"<form on:submit|prevent=LOG><input aria-label="n" value={me} required pattern="[a-z]+" /><button>"go"</button></form>"#,
        ),
        (
            "a button that a signal shows, and a field that some readers have",
            &[],
            r#"<form on:submit|prevent=«LOG>{#if other == "z"}<button>"go"</button>{/if}{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
        ),
        (
            "a form that is inert",
            &[],
            r#"<form inert={other == "z"} on:submit|prevent=LOG>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<button>"go"</button></form>"#,
        ),
        (
            "a card that is hidden",
            &[],
            r#"<div role="button" tabindex="0" hidden={other == "z"} on:press=LOG>"Hello " {me}</div>"#,
        ),
        (
            "a set round the fields",
            &[],
            r#"<form on:submit|prevent=LOG><fieldset disabled={other == "z"}>{#if me == "x"}<input aria-label="n" required />{/if}</fieldset><button>"go"</button></form>"#,
        ),
        (
            "a set round all of it",
            &[],
            r#"<form on:submit|prevent=LOG><fieldset disabled={other == "z"}>{#if me == "x"}<input aria-label="n" />{/if}<input aria-label="m" /><button>"go"</button></fieldset></form>"#,
        ),
        (
            "a set round the button",
            &[("Go()", "<button>\"go\"</button>")],
            r#"<form on:submit|prevent=LOG>{#if me == "x"}<input aria-label="n" />{/if}<fieldset disabled={other == "z"}><Go /></fieldset></form>"#,
        ),
        (
            "a set that is hidden round the button",
            &[],
            r#"<form on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}<fieldset disabled={other == "z"} hidden={other == "y"}><button>"go"</button></fieldset></form>"#,
        ),
        (
            "a set for some round the button",
            &[],
            r#"<form on:submit|prevent=«LOG>{#if me == "x"}<fieldset disabled={other == "z"}><button>"go"</button></fieldset>{/if}<input aria-label="n" /></form>"#,
        ),
        (
            "a section in it that is hidden",
            &[],
            r#"<form on:submit|prevent=«LOG><section hidden={other == "z"}>{#if me == "x"}<input aria-label="n" required />{/if}</section><button>"go"</button></form>"#,
        ),
        (
            "a section round it, and a button that is not in it",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" required />{/if}<button>"go"</button></form></section><button form="f">"b"</button>"#,
        ),
        (
            "a form that is hidden, and a button that is not in it",
            &[],
            r#"<form id="f" hidden={other == "z"} on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" required />{/if}<button>"go"</button></form><button form="f">"b"</button>"#,
        ),
        (
            "a section round it, and all its buttons in it",
            &[],
            r#"<section hidden={other == "z"}><form id="f" on:submit|prevent=LOG>{#if me == "x"}<input aria-label="n" required />{/if}<button>"go"</button></form></section>"#,
        ),
        (
            "a button that is not in it",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<input aria-label="m" /></form><button form="f">"b"</button>"#,
        ),
        (
            "a button that is not in it, and waits",
            &[],
            r#"<form id="f" on:submit|prevent=LOG>{#if me == "x"}<input type="checkbox" aria-label="n" />{/if}<input aria-label="m" /></form><button form="f" disabled={other == "z"}>"b"</button>"#,
        ),
        (
            "a button that is not in it, and some readers have",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG><p>"a"</p></form>{#if me == "x"}<button form="f">"b"</button>{/if}"#,
        ),
        (
            "a button that is not in it, and sends nothing",
            &[],
            r#"<form id="f" on:submit|prevent=«LOG>{#if me == "x"}<input aria-label="n" />{/if}</form><button form="f" on:press|prevent={() => { other = "d" }}>"b"</button>"#,
        ),
    ]);
}

/// A form asks of a field what it holds where nobody can give it another, and of
/// a checkbox or a radio button that it is checked.
#[test]
fn a_field_that_nobody_can_reach_tells_what_it_holds() {
    let form = |a: &str, held: &str| {
        format!(r#"<form id="f" {a} on:submit|prevent=LOG>{held}<button>"go"</button></form>"#)
    };
    let hidden = |held: &str| format!(r#"<section hidden={{other == "z"}}>{held}</section>"#);
    let set = |held: &str| format!(r#"<fieldset disabled={{other == "z"}}>{held}</fieldset>"#);
    let mut cases: Vec<(String, String, String)> = Vec::new();
    for (name, field) in [
        ("a text", r#"<input required aria-label="n" value={x} />"#),
        (
            "a checkbox",
            r#"<input type="checkbox" required aria-label="n" checked={x == "x"} />"#,
        ),
        (
            "a radio button",
            r#"<input type="radio" name="p" required aria-label="n" checked={x == "x"} />"#,
        ),
        (
            "a choice",
            r#"<select required aria-label="n"><option value="">"a"</option><option value="b" selected={x == "x"}>"b"</option></select>"#,
        ),
    ] {
        let own = field.replace("{x", "{me");
        let named = own
            .replace("<input", "<input form=\"f\"")
            .replace("<select", "<select form=\"f\"");
        let (p, field_view) = (r#"<p>"a"</p>"#, "<Field x={me} />");
        let outside = r#"<button form="f">"b"</button>"#;
        let waits = r#"hidden={other == "z"}"#;
        let mut add = |of: &str, tells: bool, field: &str, markup: String| {
            let markup = match tells {
                true => markup.replace("LOG", "«LOG"),
                false => markup,
            };
            cases.push((format!("{name} {of}"), field.to_string(), markup));
        };
        for (of, field, shown) in [("", field, own.as_str()), (" of a view", field, field_view)] {
            add(
                &format!("that is hidden{of}"),
                true,
                field,
                form("", &hidden(shown)),
            );
            add(
                &format!("of a form that is hidden, sent from outside{of}"),
                true,
                field,
                form(waits, shown) + outside,
            );
            add(&format!("in a form{of}"), false, field, form("", shown));
            add(
                &format!("of a form that is hidden{of}"),
                false,
                field,
                form(waits, shown),
            );
            add(
                &format!("in a set{of}"),
                false,
                field,
                form("", &set(shown)),
            );
        }
        add(
            "hidden in a view",
            true,
            &hidden(field),
            form("", field_view),
        );
        add("of a form elsewhere", false, field, form("", p) + &named);
        add(
            "of a form elsewhere, hidden",
            true,
            field,
            form("", p) + &hidden(&named),
        );
    }
    let views: Vec<_> = cases
        .iter()
        .map(|(name, field, markup)| (name, [("Field(x: String)", field.as_str())], markup))
        .collect();
    let mut all: Vec<Heard<'_>> = views
        .iter()
        .map(|(name, view, markup)| (name.as_str(), &view[..], markup.as_str()))
        .collect();
    all.push((
        "a radio button of a group that is hidden",
        &[],
        r#"<form on:submit|prevent=«LOG><section hidden={other == "z"}><input type="radio" name="p" required aria-label="n" /><input type="radio" name="p" aria-label="m" checked={me == "x"} /></section><button>"go"</button></form>"#,
    ));
    heard(&all);
}

/// A form, the button in it and a field that names it may each be written in a
/// view of its own.
#[test]
fn enter_presses_a_button_of_a_form_that_is_written_elsewhere() {
    let pressed = |log: &str, held: &str| {
        format!(r#"<div role="button" tabindex="0" on:press={log}>{held}</div>"#)
    };
    let field = |id: &str, says: &str| format!(r#"<input aria-label="n" form={id} {says} />"#);
    let own = r#"disabled={me == "x"}"#;
    let some = r#"{#if x == "x"}<input aria-label="n" />{/if}"#;
    let form = (
        "Form(id: String)",
        r#"<form id={id}><button hidden>"b"</button></form>"#,
    );
    let shown = r#"<form id={id}><button>"b"</button></form>"#;
    let given = field("{id}", r#"disabled={x == "x"}"#);
    let given = ("Field(id: String, x: String)", given.as_str());
    let filled = format!("<form id={{id}}>{some}</form>");
    let filled = ("Filled(id: String, x: String)", filled.as_str());
    let (go, waits) = (
        r#"<button hidden form={id}>"b"</button>"#,
        r#"<button hidden>"b"</button>"#,
    );
    let (names, in_one) = (pressed("«LOG", go), pressed("«LOG", waits));
    let quiet = pressed("LOG", waits);
    let names = ("Go(id: String)", names.as_str());
    let (in_one, quiet) = (("Go()", in_one.as_str()), ("Go()", quiet.as_str()));
    let held = |log: &str| pressed(log, "<Form id={other} />");
    let here = r#"{#if me == "x"}<input aria-label="n" />{/if}"#;
    let each = r#"{#if me == "x"}<input aria-label="n" form="a" />{/if}"#;
    let anyone = r#"<input aria-label="n" form="a" />"#;
    heard(&[
        (
            "a form in a view, and a field here",
            &[form],
            &(held("«LOG") + &field("{other}", own)),
        ),
        (
            "a form in a view, and a field for all",
            &[form],
            &(held("LOG") + &field("{other}", "")),
        ),
        (
            "a form in a view that is hidden, and a field here",
            &[("Form(id: String)", shown)],
            &(held("«LOG").replace("<div", r#"<div hidden={other == "z"}"#)
                + &field("{other}", own)),
        ),
        (
            "a form in a view, and a field in another",
            &[form, given],
            &(held("«LOG") + "<Field id={other} x={me} />"),
        ),
        (
            "a form here, and a field in a view",
            &[given],
            &(pressed("«LOG", &format!(r#"<form id="a">{waits}</form>"#))
                + "<Field id={other} x={me} />"),
        ),
        (
            "a button in a view, and its form in another",
            &[names, filled],
            "<Go id={other} /><Filled id={other} x={me} />",
        ),
        (
            "a button in a view, and its form here",
            &[names],
            &format!(r#"<Go id={{other}} /><form id="a">{here}</form>"#),
        ),
        (
            "a button here, and its form in a view",
            &[filled],
            &(pressed("«LOG", &go.replace("{id}", "{other}")) + "<Filled id={other} x={me} />"),
        ),
        (
            "a button in a view, and a field in another",
            &[names, given],
            r#"<Go id={other} /><form id="a"></form><Field id={other} x={me} />"#,
        ),
        (
            "a button in a view in its form, and a field that names it",
            &[in_one],
            &format!(r#"<form id="a"><Go /></form>{each}"#),
        ),
        (
            "a button in a view in its form, and a field for all that names it",
            &[quiet],
            &format!(r#"<form id="a"><Go /></form>{anyone}"#),
        ),
    ]);
}

/// What a view says is pressed as what is around it is, and a dialog that
/// another button opens is told whose that is.
#[test]
fn what_is_around_a_view_is_what_is_pressed() {
    let says = [("Says(x: String)", "{#if x == \"x\"}<b>{x}</b>{/if}")];
    let text = [("Text()", "<b>\"t\"</b>")];
    let own = r#"{#if me == "x"}<label for="c">"m"</label>{/if}"#;
    let labelled = |label: &str| {
        format!(
            r#"<input type="checkbox" id="c" aria-label="n" hidden on:change=«LOG /><label for="c">{label}</label>{own}"#
        )
    };
    let link = labelled(r#"<a href="/P"><Text /></a>"#);
    let summary = labelled("<details><summary><Text /></summary></details>");
    let plain = labelled("<i><Text /></i>").replace('«', "");
    // The line that a button stands in is more than the button.
    let one = |label: &str| labelled(label).replace(own, "");
    let button = [(
        "Go(x: String)",
        r#"<b>{#if x == "x"}<button type="button">"b"</button>{/if}</b>"#,
    )];
    let both = [(
        "Go(x: String)",
        r#"<b>{#if x == "x"}<button type="button">"b"</button>{/if}"t"</b>"#,
    )];
    let beside = one(r#"{#if me == "x"}<button type="button">"b"</button>{/if}"#);
    let views = one("<Go x={me} />");
    let word = one(r#"{#if me == "x"}<button type="button">"b"</button>{/if}"t""#).replace('«', "");
    let says_both = views.replace('«', "");
    let dialog = |other: &str| {
        format!(
            r#"<dialog id="d" aria-label="d" open={{other == "z"}}><button type="button" on:press=«LOG>"go"</button></dialog>{other}"#
        )
    };
    let opens = |to: &str| {
        dialog(&format!(
            r#"{{#if me == "x"}}<button type="button" {to}>"o"</button>{{/if}}"#
        ))
    };
    let shown = opens(r#"commandfor="d" command="show-modal""#);
    let none = opens(r#"commandfor="e" command="show-modal""#).replace('«', "")
        + r#"<dialog id="e" aria-label="e" open={other == "y"}><p>"a"</p></dialog>"#;
    heard(&[
        (
            "a button that waits, and a view that may say nothing",
            &says,
            r#"<button type="button" disabled={other == "z"} on:press=LOG>"Inbox " <Says x={me} /></button>"#,
        ),
        (
            "a button that waits, and a view alone",
            &says,
            r#"<button type="button" disabled={other == "z"} on:press=LOG><Says x={me} /></button>"#,
        ),
        (
            "a group that is pressed, and a view alone",
            &says,
            r#"<div role="button" tabindex="0" on:press=«LOG><Says x={me} /></div>"#,
        ),
        ("a view's text in a link in a label", &text, &link),
        ("a view's text in a summary in a label", &text, &summary),
        ("a view's text in a label", &text, &plain),
        ("a button that some readers have in a label", &[], &beside),
        ("a view's button that some have in a label", &button, &views),
        (
            "a label with a word, and a button that some have",
            &[],
            &word,
        ),
        (
            "a label with a view's word, beside a button that some have",
            &both,
            &says_both,
        ),
        (
            "keys in a frame",
            &[],
            r#"<form on:keydown=«LOG><iframe title="t" src="/P" tabindex="0"></iframe>{#if me == "x"}<input aria-label="n" />{/if}</form>"#,
        ),
        ("a dialog that some readers can open", &[], &shown),
        ("a dialog that is not the one they open", &[], &none),
    ]);
}

/// A handler that sets what its own button waits on is told so by that too, once
/// anything else tells it: the message names what did.
#[test]
fn a_message_names_what_decides_and_not_what_the_handler_sets() {
    let src = page(
        "P",
        r#"<form on:submit|prevent={() => { ship("k"); other = "c" }}><button type="submit" disabled={other == "z"}>"go"</button>{#if me == "x"}<div hidden><input required aria-label="n" /></div>{/if}</form>"#,
    );
    // The same of one whose form waits on it.
    let waits = src
        .replace("<form ", "<form inert={other == \"y\"} ")
        .replace("<div hidden>", "<div>");
    let waits = waits.replace(
        "type=\"submit\" disabled={other == \"z\"}",
        "type=\"button\"",
    );
    for src in [src, waits] {
        let all = format!("{HEAD}{src}");
        let said: Vec<_> = told(&src)
            .into_iter()
            .flat_map(|d| d.related)
            .map(|r| all[r.span].to_string())
            .collect();
        assert_eq!(said.first().map(String::as_str), Some(r#"me == "x""#));
    }
}

/// A view may show itself in what may shut it, and a page with one is checked as
/// any other, whichever of the two is written first. Until 2027-01-02 one written below
/// its page was followed for ever.
#[test]
fn a_view_that_shows_itself_is_followed_to_an_end() {
    let log = |markup: &str| {
        markup
            .replace("«LOG", "{() => { «ship(\"k\"); other = \"c\" }}")
            .replace("LOG", "{() => { ship(\"k\"); other = \"c\" }}")
    };
    let radio = r#"<input type="radio" name="p" aria-label="n" />"#;
    let itself = r#"{#if v == "q"}<Rec v={v} />{/if}"#;
    let hides = format!(r#"<div hidden={{other == "z"}}>{itself}{radio}</div>"#);
    let disables = format!(r#"<fieldset disabled={{other == "z"}}>{itself}{radio}</fieldset>"#);
    // By way of another, and with the button that it is asked of in that one.
    let by_another = r#"<div hidden={other == "z"}><Mid v={v} /></div>"#;
    let mid = format!("<p>{itself}{radio}</p>");
    let form = |own: &str| {
        format!(
            r#"<form id="f" on:submit|prevent=LOG><input type="radio" name="p" aria-label="n" {own} /><Rec v={{shared}} /><button>"b"</button></form>"#
        )
    };
    let public = form(r#"required disabled={other == "z"}"#);
    let private = form(r#"required checked={me == "x"} disabled={other == "z"}"#);
    let private = private.replace("LOG", "«LOG");
    let mut cases = Vec::new();
    for (name, rec) in [
        ("in what hides", hides.as_str()),
        ("in what disables", &disables),
        ("by another", by_another),
    ] {
        let views = view("Rec(v: String)", rec) + &view("Mid(v: String)", &mid);
        for (told, markup) in [("public", &public), ("private", &private)] {
            let page = page("P", &log(markup));
            let name = format!("{name}, {told}");
            cases.push((format!("{name}, the page first"), format!("{page}{views}")));
            cases.push((format!("{name}, the page last"), format!("{views}{page}")));
        }
    }
    let cases: Vec<_> = cases.iter().map(|(n, s)| (n.as_str(), s.clone())).collect();
    judge(&cases);
}
