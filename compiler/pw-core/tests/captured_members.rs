//! **A handler is given what a member computes, as the page is** (ADR-0217, amended 2026-12-31).
//!
//! `{shop.open}` in a page is computed by the host, which gives it to the page. The same words
//! in a handler, `on:press={() => n = shop.open}`, named a path that nothing gave unless the page
//! happened to show it as well: the page was built, and then could not be rendered. Each place a
//! handler stands is asked here, and what it is given is the plan's own: computed once, with what
//! the page shows, and sent alone.

use pw_core::build::build;
use pw_core::check::{Unit, check_program_sources};
use pw_core::lower::lower_file;
use pw_core::page_values::{PageValues, Step};
use pw_syntax::parse_tree;

const DECLARED: &str = "module t\n\n\
    opaque type InteractionId = String\n\
    type Shop = Shop { name: String, count: Int, note: Option<String> }\n\
    type Town = Town { name: String, shop: Shop, all: List<Shop> }\n\n\
    fn open(s: Shop) -> Int !{} { s.count + 5 }\n\
    fn front(t: Town) -> Shop !{} { t.shop }\n\
    fn held(s: Shop) -> Option<Int> !{} { if s.count > 1 { Some(s.count) } else { None } }\n\
    fn twice(q: Int) -> Int !{} { q * 2 }\n\
    fn loud(q: String) -> String !{} { \"{q}!\" }\n\
    fn stored(s: Shop) -> Int !{ database.read<Shop> }\n    host \"shop:data/items#stored\"\n\n\
    command wipe(s: Shop) -> Int\n    requires Anyone\n    idempotent_by InteractionId\n\
    { s.count }\n\n\
    command add(q: Int) -> Int\n    requires Anyone\n    idempotent_by InteractionId\n{ q }\n\n\
    command say(q: String) -> Int\n    requires Anyone\n    idempotent_by InteractionId\n{ 1 }\n\n\
    query main() -> Town !{}\n    freshness 5.minutes\n{\n    \
    let s = Shop { name: \"a\", count: 2, note: Some(\"x\") }\n    \
    Town { name: \"b\", shop: s, all: [s] }\n}\n\n\
    view Pressed(k: Int) !{} {\n    <b>PRESSED</b>\n}\n\n\
    view Sold(s: Shop) !{} {\n    <b>SOLD</b>\n}\n\n\
    view Counted(s: Shop) !{} {\n    <b>COUNTED</b>\n}\n\n";

/// A button whose handler does `work`.
fn press(work: &str) -> String {
    format!("<button type=\"button\" on:press={{() => {{ {work} }}}}>a</button>")
}

/// A page of a town that shows `markup`.
fn page(markup: &str) -> String {
    let declared = DECLARED
        .replace("PRESSED", &press("add(k)"))
        .replace("SOLD", &press("add(s.open)"))
        .replace("COUNTED", &press("add(s.count)"));
    format!(
        "{declared}page P(id: String) {{\n    route \"/p/{{id}}\"\n    cache private\n    \
         placement origin\n    signal n: Int = 0\n    signal kept: List<Int> = [1]\n    signal name: String = \"\"\n    \
         let town = query main()\n    view {{\n        <title>t</title>\n        \
         <main>{markup}</main>\n    }}\n}}\n"
    )
}

/// The program beside the platform's packages.
fn beside(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let mut sources = Vec::new();
    for package in ["pw-std", "pw-platform-web"] {
        for file in std::fs::read_dir(root.join(package)).expect("a package") {
            let path = file.expect("a file").path();
            if path.extension().is_some_and(|x| x == "pw") {
                let text = std::fs::read_to_string(&path).expect("a library file");
                sources.push((path.display().to_string(), text));
            }
        }
    }
    sources.sort();
    sources.push(("t.pw".to_string(), src.to_string()));
    sources
}

/// What `pw check` tells of a program, the backend's refusals among it: one that
/// names no declaration is told of the program's first file.
fn told(src: &str) -> Vec<String> {
    let all = check_program_sources(&beside(src)).into_iter();
    all.flat_map(|(_, found)| found)
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// The page's plan.
fn plan(src: &str) -> PageValues {
    assert_eq!(told(src), Vec::<String>::new(), "{src}");
    let units: Vec<Unit> = (beside(src).into_iter())
        .map(|(path, src)| Unit {
            path,
            hir: lower_file(&src, &parse_tree(&src).green),
            src,
        })
        .collect();
    let built = build(&units).expect("it builds");
    let page = built.pages.into_iter().find(|p| p.page == "t.P~ui");
    page.expect("the page").plan.expect("its plan")
}

/// What the host gives the page beside its queries' own values, each by its path, with the member
/// functions it runs for it.
fn given(src: &str) -> Vec<(String, Vec<String>)> {
    let plan = plan(src);
    let members = |steps: &[Step]| -> Vec<String> {
        let run = steps.iter().filter_map(|s| match s {
            Step::Member(id) => Some(id.trim_start_matches("t.").to_string()),
            _ => None,
        });
        run.collect()
    };
    let parts = plan.parts.iter().chain(&plan.derived);
    let parts = parts.map(|p| (p.path.clone(), members(&p.steps)));
    let rows = plan
        .rows
        .iter()
        .map(|r| (r.path.clone(), members(&r.steps)));
    let mut all: Vec<_> = parts
        .chain(rows)
        .filter(|(_, run)| !run.is_empty())
        .collect();
    all.sort();
    all
}

fn one(path: &str, run: &[&str]) -> Vec<(String, Vec<String>)> {
    vec![(path.into(), run.iter().map(|m| m.to_string()).collect())]
}

#[test]
fn what_a_handler_reads_through_a_member_is_given_to_the_page() {
    let each = |row: String| format!("{{#each town.all as it (it.name)}}<p>{row}</p>{{/each}}");
    let listed = |c: &str| {
        format!(
            "<button type=\"button\" on:press={{resumable(captures = {{ {c} }}) => \
             {{ n = {c} }}}}>a</button>"
        )
    };
    for (markup, path, run) in [
        (press("n = town.shop.open"), "town.shop.open", &["open"][..]),
        (press("n = 1 + town.shop.open"), "town.shop.open", &["open"]),
        (listed("town.shop.open"), "town.shop.open", &["open"]),
        // A field of what a member gives, and a member of it.
        (
            press("n = town.front.count"),
            "town.front.count",
            &["front"],
        ),
        (
            press("n = town.front.open"),
            "town.front.open",
            &["front", "open"],
        ),
        // In a row, in a block, and in both.
        (each(press("n = it.open")), "it.open", &["open"]),
        (
            format!("{{#if town.name}}{}{{/if}}", press("n = town.shop.open")),
            "town.shop.open",
            &["open"],
        ),
        (
            each(format!(
                "{{#if it.count > 1}}{}{{/if}}",
                press("n = it.open")
            )),
            "it.open",
            &["open"],
        ),
        // In a view: a member of what it is given, and one it is given the value of.
        ("<Sold s={town.shop} />".into(), "town.shop.open", &["open"]),
        (
            "<Sold s={town.front} />".into(),
            "town.front.open",
            &["front", "open"],
        ),
        (
            "<Pressed k={town.shop.open} />".into(),
            "town.shop.open",
            &["open"],
        ),
        // A field, of what its view was given through one.
        (
            "<Counted s={town.front} />".into(),
            "town.front.count",
            &["front"],
        ),
        (each("<Sold s={it} />".into()), "it.open", &["open"]),
        (each("<Pressed k={it.open} />".into()), "it.open", &["open"]),
    ] {
        let alone = given(&page(&markup));
        assert_eq!(alone, one(path, run), "{markup}");
    }
    // It is one value, whatever reads it: shown by the page too, it is computed once.
    for shown in [
        "<p>{town.shop.open}</p>".to_string() + &press("n = town.shop.open"),
        press("n = town.shop.open") + &press("n = town.shop.open + 1"),
        "<p data-k={town.shop.open}>a</p>".to_string() + &press("n = town.shop.open"),
        press("n = town.shop.open") + "<p data-k={town.shop.open}>a</p>",
        press("n = town.shop.open") + "<p>{town.shop.open}</p>",
        press("n = town.shop.open") + "{#if town.shop.open > 1}<p>a</p>{/if}",
        "<p data-k={town.shop.open}>a</p><p data-j={town.shop.open}>a</p>".into(),
    ] {
        assert_eq!(
            given(&page(&shown)),
            one("town.shop.open", &["open"]),
            "{shown}"
        );
    }
    let shown = each("{it.open}".to_string() + &press("n = it.open"));
    assert_eq!(given(&page(&shown)), one("it.open", &["open"]));
}

/// A name that the handler binds again is read from around it first, and what the host computes is
/// of that one: `open` of a shop, and not the field `open` of a door that has its name.
#[test]
fn a_handler_that_binds_a_name_again_is_given_what_it_read_before() {
    let door = "type Door = Door { open: Int }\n";
    let each = |work: &str| format!("{{#each town.all as it (it.name)}}{}{{/each}}", press(work));
    for (markup, path) in [
        (
            press("let town = town.shop.open\n n = town"),
            "town.shop.open",
        ),
        (each("let it = it.open\n n = it"), "it.open"),
        (
            each("if n > 9 { let it = Door { open: 3 }\n n = it.open } else { n = it.open }"),
            "it.open",
        ),
    ] {
        assert_eq!(
            given(&(page(&markup) + door)),
            one(path, &["open"]),
            "{markup}"
        );
    }
    // Control: the door's alone is computed by nothing.
    let own = press("let town = Door { open: 3 }\n n = town.open");
    assert_eq!(given(&(page(&own) + door)), []);
}

/// What a match binds, where a block binds it.
#[test]
fn a_match_arms_handler_is_given_what_a_member_computes_of_its_binding() {
    let arm = |does: &str| {
        format!("{{#match town.front.note}}{{:Some(q)}}{does}{{:None}}<p>none</p>{{/match}}",)
    };
    let shops = "{#match town.found}{:Some(q)}PRESS{:None}<p>none</p>{/match}";
    let found = "fn found(t: Town) -> Option<Shop> !{} { Some(t.shop) }\n";
    let src = page(&shops.replace("PRESS", &press("n = q.open"))) + found;
    let of_binding = given(&src)
        .into_iter()
        .filter(|(path, _)| path.starts_with("q."));
    assert_eq!(
        of_binding.collect::<Vec<_>>(),
        [(
            "q.open".to_string(),
            vec!["found".to_string(), "open".to_string()]
        )]
    );
    // Control: a field of the binding, and the binding, are in the block's own value.
    for reads in [
        page(&arm(&press("say(q)"))),
        page(&shops.replace("PRESS", &press("n = q.count"))) + found,
    ] {
        assert!(
            !given(&reads).iter().any(|(path, _)| path.starts_with("q.")),
            "{reads}"
        );
    }
}

/// Views that are given a value, and each read it in a place of its own: text, an attribute, a
/// handler, another view, and a view that contains itself, which is rendered from what it is given.
const VIEWS: &str = "type Nest = Nest { o: Option<Shop>, oo: Option<Nested>, xs: List<Nested> }\n\
    type Nested = Nested { name: String, o: Option<Shop>, ys: List<Shop> }\n\
    query nested() -> Nest !{}\n    freshness 5.minutes\n{ Nest { o: None, oo: None, xs: [] } }\n\
    query lit() -> Bool !{}\n    freshness 5.minutes\n{ false }\n\
    view Text(k: K) !{} {\n    <b>{k}</b>\n}\n\
    view Title(k: K) !{} {\n    <b data-k={k}>a</b>\n}\n\
    view Within(k: K) !{} {\n    <Text k={k} />\n}\n\
    view Again(k: K, on: Bool) !{} {\n    <b>{k}{#if on}<Again k={k} on={on} />{/if}</b>\n}\n\
    view Sent(k: K) !{} {\n    <b>SENT</b>\n}\n";

/// **What a member computes is the value a view is given, wherever the view reads it**: the plan
/// computes it, or refuses the page where no host does. A view's own template reads `k`, and says
/// nothing of a member; each place that forgot built a page that could not be rendered.
#[test]
fn a_view_given_what_a_member_computes_has_it_wherever_it_is_bound() {
    let shown = |markup: &str, text: bool| {
        let (kind, work) = if text {
            ("String", "say(k)")
        } else {
            ("Int", "add(k)")
        };
        let views = VIEWS.replace("k: K", &format!("k: {kind}"));
        page(markup).replace(
            "let town = query main()\n",
            "let town = query main()\n    let nq = query nested()\n    \
                 let on = query lit()\n    \
                 signal sg: Shop = Shop { name: \"f\", count: 90, note: None }\n    \
                 signal sgs: List<Shop> = [Shop { name: \"f\", count: 90, note: None }]\n",
        ) + &views.replace("SENT", &press(work))
    };
    let some = |of: &str, name: &str, then: &str| {
        format!("{{#match {of}}}{{:Some({name})}}{then}{{:None}}<i>none</i>{{/match}}")
    };
    let each = |of: &str, name: &str, then: &str| {
        format!("{{#each {of} as {name} ({name}.name)}}<p>{then}</p>{{/each}}")
    };
    let of_query = "town.shop.open";
    // Where the value is bound, what reads the member of it, and whether a host computes it there.
    for (place, read, computed) in [
        ("VIEW".to_string(), of_query, true),
        (some("nq.o", "q", "VIEW"), "q.open", true),
        (each("town.all", "it", "VIEW"), "it.open", true),
        (
            some("nq.oo", "r", &some("r.o", "q", "VIEW")),
            "q.open",
            false,
        ),
        (
            each("nq.xs", "it", &some("it.o", "q", "VIEW")),
            "q.open",
            false,
        ),
        (
            some("nq.oo", "r", &each("r.ys", "q", "VIEW")),
            "q.open",
            false,
        ),
        ("VIEW".to_string(), "sg.open", false),
        (each("sgs", "it", "VIEW"), "it.open", false),
        ("VIEW".to_string(), "id.loud", false),
    ] {
        let signals = read == "sg.open" || place.contains("sgs");
        for view in ["Text", "Title", "Within", "Sent", "Again"] {
            // Refused for what it is given and not how: a handler its view gives a signal's value
            // (PW5301), and an instance given a signal and a query's value both (ADR-0203).
            if ["Again", "Sent"].contains(&view) && signals {
                continue;
            }
            let on = if view == "Again" { " on={on}" } else { "" };
            let markup = place.replace("VIEW", &format!("<{view} k={{{read}}}{on} />"));
            let src = shown(&markup, read == "id.loud");
            if computed {
                assert_eq!(given(&src), one(read, &["open"]), "{markup}");
                continue;
            }
            let told = told(&src);
            assert!(
                told.len() == 1 && told[0].starts_with("PW6601"),
                "{markup}: {told:#?}"
            );
            assert!(
                told[0].contains(&format!("reads `{read}` through a member function")),
                "{markup}: {told:#?}"
            );
        }
    }
    // Control: a field is no member, and each view shows it in each place.
    for (place, read) in [
        (some("nq.oo", "r", &some("r.o", "q", "VIEW")), "q.count"),
        ("VIEW".to_string(), "sg.count"),
        (each("sgs", "it", "VIEW"), "it.count"),
    ] {
        for view in ["Text", "Title", "Within"] {
            let markup = place.replace("VIEW", &format!("<{view} k={{{read}}} />"));
            assert_eq!(given(&shown(&markup, false)), [], "{markup}");
        }
    }
}

/// **And where the view computes with it.** The host computes from a query's value what a member
/// gives; the browser holds a signal's value, and nothing of what a member computes from it, so
/// what a view computes from that is refused, where the page was built and answered 503.
#[test]
fn a_view_that_computes_with_what_a_member_computes_has_it_or_is_refused() {
    let views = "view Sum(k: Int) !{} {\n    <b>{k + 1}</b>\n}\n\
        view Titled(k: Int) !{} {\n    <b title={k + 1}>a</b>\n}\n\
        view Asked(k: Int) !{} {\n    <b>{#if k > 1}a{/if}</b>\n}\n\
        view Inner(k: Int) !{} {\n    <i><Sum k={k} /></i>\n}\n\
        view Two(k: Int) !{} {\n    <b>{#if k > 1}<i>{k + 2}</i>{/if}</b>\n}\n\
        view Both(k: Int, j: Int) !{} {\n    <b>{k + j}</b>\n}\n";
    let src = |place: &str, view: &str, read: &str| {
        let markup = place.replace("VIEW", &format!("<{view} k={{{read}}} />"));
        page(&markup).replace(
            "let town = query main()\n",
            "let town = query main()\n    \
                 signal sg: Shop = Shop { name: \"f\", count: 90, note: None }\n    \
                 signal sgs: List<Shop> = [Shop { name: \"f\", count: 90, note: None }]\n",
        ) + views
    };
    let row = |list: &str| format!("{{#each {list} as it (it.name)}}<p>VIEW</p>{{/each}}");
    for view in ["Sum", "Titled", "Asked", "Inner", "Two"] {
        for (place, read) in [
            ("VIEW".to_string(), "sg.open"),
            (row("sgs"), "it.open"),
            ("{#if n == 0}<i>VIEW</i>{/if}".to_string(), "sg.open"),
        ] {
            let told = told(&src(&place, view, read));
            let says = "from `k`, which its view is given through a member function";
            assert!(
                told.len() == 1 && told[0].starts_with("PW6601") && told[0].contains(says),
                "{view} {place} {read}: {told:#?}"
            );
        }
        // Controls: a field of the same signal, and the function called by its name in the view
        // that is given the value, which the browser computes; and a query's, which a host does.
        for (place, read) in [
            ("VIEW".to_string(), "sg.count"),
            (row("sgs"), "it.count"),
            ("VIEW".to_string(), "town.shop.open"),
            (row("town.all"), "it.open"),
        ] {
            assert_eq!(
                told(&src(&place, view, read)),
                Vec::<String>::new(),
                "{view} {place} {read}"
            );
        }
    }
    let both = src("<Both k={sg.count} j={sg.open} />", "", "");
    let told = told(&both);
    let says = "from `k` and `j`, one of which its view is given through a member function";
    assert!(told.len() == 1 && told[0].contains(says), "{told:#?}");
    // A query's value is not the browser's to give: a row that needs one says so.
    let beside = src(
        &row("sgs").replace("VIEW", "<Both k={it.count} j={town.shop.open} />"),
        "",
        "",
    );
    let told = self::told(&beside);
    let says = "the browser computes a row's value from its item and the signals";
    assert!(told.len() == 1 && told[0].contains(says), "{told:#?}");
}

/// What holds one field is told from what computes one: a field is in the value the page has.
#[test]
fn a_field_a_handler_reads_is_computed_by_nothing() {
    for markup in [
        press("n = town.shop.count"),
        press("n = open(town.shop)"),
        "<Pressed k={town.shop.count} />".into(),
        "<Counted s={town.shop} />".into(),
        "{#each town.all as it (it.name)}<Pressed k={it.count} />{/each}".into(),
        "{#each town.all as it (it.name)}<p>PRESS</p>{/each}"
            .replace("PRESS", &press("n = open(it)")),
    ] {
        assert_eq!(given(&page(&markup)), [], "{markup}");
    }
}

/// A host computes with the page what performs nothing, of a value it has. The rest is told where
/// it is written, and not by a page that cannot be rendered.
#[test]
fn what_no_host_computes_for_a_handler_is_refused() {
    let each = |list: &str, row: &str| format!("{{#each {list} as it (it)}}<p>{row}</p>{{/each}}");
    for (markup, tells) in [
        (
            press("n = town.shop.wipe"),
            "`.wipe` is a command, which a handler sends by its name",
        ),
        (
            "<Pressed k={town.shop.wipe} />".into(),
            "`wipe` is a command",
        ),
        (
            press("add(town.shop.stored)"),
            "is given `town.shop.stored`, which performs `database.read<Shop>`",
        ),
        (
            "<Pressed k={town.shop.stored} />".into(),
            "performs `database.read<Shop>`",
        ),
        // A value no program declares the members of: what to write instead is said.
        (
            press("n = town.shop.count.twice"),
            "a function of one is called by its name, `twice(..)`",
        ),
        // Not a query's value: the handler has it, and runs the function itself.
        (
            press("name = id.loud"),
            "call the function there by its name, `f(v)`",
        ),
        (
            each("kept", &press("n = it.twice")),
            "call the function there by its name, `f(v)`",
        ),
    ] {
        let told = told(&page(&markup));
        assert!(
            told.len() == 1 && told[0].contains(tells),
            "{markup}: {told:#?}"
        );
    }
    for right in [
        press("name = loud(id)"),
        each("kept", &press("n = twice(it)")),
    ] {
        assert_eq!(told(&page(&right)), Vec::<String>::new(), "{right}");
    }
}

/// What an element holds of a value is held to the page's privacy, as what the page shows is,
/// and not only the value it is read from. Nothing but the compiler's "did not lower" stood in
/// the way until 2027-01-01, where a function says that what it makes of a public text is secret.
#[test]
fn what_a_member_gives_a_handler_is_held_to_the_pages_privacy() {
    let keys = "import capability.{ Secret, Payments }\n\n\
        fn key(s: Shop) -> Secret<Payments> !{} { Secret(s.name) }\n\
        fn keyed(k: Secret<Payments>) -> Int !{} { 1 }\n\n";
    let page = |markup: &str, sold: &str| {
        let declared = "view Sold(s: Shop) !{} {\n    <b>";
        page(markup)
            .replace("module t\n\n", &format!("module t\n\n{keys}"))
            // A page for everyone: one that is cached for a reader says for whom (PW5018).
            .replace("    cache private\n", "")
            .replace(
                &format!("{declared}{}", press("add(s.open)")),
                &format!("{declared}{}", press(sold)),
            )
    };
    let listed = |captures: &str| {
        format!(
            "<button type=\"button\" on:press={{resumable(captures = {{ {captures} }}) => \
             add(keyed(town.shop.key))}}>a</button>"
        )
    };
    for (markup, sold) in [
        (press("add(keyed(town.shop.key))"), "add(s.open)"),
        (listed("town"), "add(s.open)"),
        (listed("town.shop.key"), "add(s.open)"),
        (
            "{#each town.all as it (it.name)}<p>HERE</p>{/each}"
                .replace("HERE", &press("add(keyed(it.key))")),
            "add(s.open)",
        ),
        // In a view, where the value is a prop: its own button is asked, and so is the page that
        // gives it.
        ("<Sold s={town.shop} />".into(), "add(keyed(s.key))"),
    ] {
        let told = told(&page(&markup, sold));
        let private = told.iter().filter(|t| t.starts_with("PW5007"));
        let places = 1 + usize::from(markup.starts_with("<Sold"));
        assert_eq!(private.count(), places, "{markup} {sold}: {told:#?}");
    }
    // A handler that holds the secret itself is told once, and not again of what it reads of it.
    let held = format!(
        "fn peek(k: Secret<Payments>) -> Int !{{}} {{ 1 }}\n\n\
         view Kept(k: Secret<Payments>) !{{}} {{\n    {}\n}}\n\nview Sold",
        press("add(k.peek)")
    );
    let held = page("<p>a</p>", "add(s.open)").replacen("view Sold", &held, 1);
    let private = told(&held).into_iter().filter(|t| t.starts_with("PW5007"));
    assert_eq!(private.count(), 1, "{held}");
    for right in ["add(town.shop.open)", "add(town.shop.count)"] {
        let told = told(&page(&press(right), "add(s.open)"));
        assert!(
            !told.iter().any(|t| t.starts_with("PW5007")),
            "{right}: {told:#?}"
        );
    }
}
