//! **A rule that follows what is called follows a member** (ADR-0048, amended 2026-12-31).
//!
//! `f(v)`, `v.f` and `v.f()` run one declaration. The rules that ask which one a body calls
//! resolved the callee as a written path, and `v.f` names none: a page that showed
//! `{shop.wipe}` ran the command `wipe` each time it was asked for, with nobody asked what it
//! `requires`, where `{wipe(shop)}` was refused. So did a query that requires a predicate.
//!
//! Each rule here is asked all three ways, and tells one thing of each; and a field that has
//! the name of what is refused is told nothing.

use pw_core::check::{Unit, check_program_sources, check_sources};
use pw_core::contract::contracts;
use pw_core::hir::Hir;
use pw_core::lower::lower_file;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;
use pw_syntax::parse_tree;

const DECLARED: &str = "module t\n\n\
    import capability.{ User, UserId }\nimport style\nimport browser.{ ElementRef }\n\n\
    opaque type InteractionId = String\n\
    type Shop = Shop { name: String, count: Int }\n\
    type Named = Named { wipe: Int, staff: Int, owned: Int, shop: Shop }\n\n\
    predicate Staff()\n    says \"Staff.\"\n\n\
    command wipe(s: Shop) -> Int\n    requires Staff\n    idempotent_by InteractionId\n\
    { s.count + 41 }\n\n\
    command clears(s: Shop) -> Bool\n    requires Staff\n    idempotent_by InteractionId\n\
    { s.count > 41 }\n\n\
    user query staff(s: Shop) -> Int\n    freshness 5.minutes\n    requires Staff\n\
    { s.count + 77 }\n\n\
    query grown(s: Shop) -> Int !{}\n    freshness 5.minutes\n{ s.count + 7 }\n\n\
    user fn owned(s: Shop) -> Int !{} { s.count }\n\
    fn open(s: Shop) -> Int !{} { s.count }\n\
    fn called(s: Shop) -> String !{} { s.name }\n\
    fn shrink(on: ElementRef) -> () !{ style.mutate<LayoutAffect> } {\n    \
    on.style.set_height(1.px)\n}\n\n\
    query Main() -> Shop !{}\n    freshness 5.minutes\n{ Shop { name: \"a\", count: 2 } }\n\n\
    query Fields() -> Named !{}\n    freshness 5.minutes\n\
    { Named { wipe: 1, staff: 2, owned: 3, shop: Shop { name: \"a\", count: 2 } } }\n\n";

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

/// What `pw check` tells of a program, the backend's refusals among it.
fn told(src: &str) -> Vec<String> {
    let all = check_program_sources(&beside(src)).into_iter();
    all.filter(|(name, _)| name == "t.pw")
        .flat_map(|(_, found)| found)
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// A page that shows `markup`, and reads a shop and a record with fields of the same names.
fn page(markup: &str) -> String {
    format!(
        "{DECLARED}view Shown(s: Shop) !{{}} {{\n    <i>{{s.count}}</i>\n}}\n\n\
         page P() {{\n    route \"/p\"\n    cache private\n    placement origin\n    \
         signal n: Int = 0\n    let shop = query Main()\n    let fields = query Fields()\n    \
         view {{\n        <title>t</title>\n        <main>{markup}</main>\n    }}\n}}\n"
    )
}

/// `f(shop)`, `shop.f` and `shop.f()`.
fn ways(f: &str) -> [String; 3] {
    [
        format!("{f}(shop)"),
        format!("shop.{f}"),
        format!("shop.{f}()"),
    ]
}

#[test]
fn a_command_is_no_part_of_a_page_or_of_a_function() {
    let told_of = |src: &str, command: &str, by: &str| {
        let mut told = told(src);
        // Called by its name it gives no value, and what wants one is told so as well.
        told.retain(|t| !t.contains("`Unit`"));
        let of_it = format!("PW0339 `{command}` is a command, and `{by}` calls it");
        assert_eq!(told.len(), 1, "{src}{told:#?}");
        assert!(told[0].starts_with(&of_it), "{told:#?}");
    };
    for wipe in ways("wipe") {
        for markup in [
            format!("<p>{{{wipe}}}</p>"),
            format!("<p>{{1 + {wipe}}}</p>"),
            format!("<p title={{{wipe}}}>a</p>"),
        ] {
            told_of(&page(&markup), "wipe", "P");
        }
        let held = format!("fn held(shop: Shop) -> Int !{{}} {{ {wipe} }}\n");
        told_of(&(page("a") + &held), "wipe", "held");
    }
    for clears in ways("clears") {
        told_of(&page(&format!("{{#if {clears}}}a{{/if}}")), "clears", "P");
    }
    for shown in ["{s.wipe}", "{s.wipe()}", "{wipe(s)}"] {
        let shown = page("<Shown s={shop} />").replace("{s.count}</i>", &format!("{shown}</i>"));
        told_of(&shown, "wipe", "Shown");
    }
    // What a handler sends it calls by its name; read as a member there, its body would run.
    for (work, tells) in [
        ("n = shop.wipe", "call it by its name, `wipe(..)`"),
        (
            "let r = shop.wipe\n n = 1",
            "call it by its name, `wipe(..)`",
        ),
        (
            "let r = shop.wipe()\n n = 1",
            "a local member used as a callable",
        ),
        (
            "n = shop.wipe()",
            "PW0607 `n` holds `Int` and is assigned `Unit`",
        ),
    ] {
        let press = format!("<button type=\"button\" on:press={{() => {{ {work} }}}}>a</button>");
        let told = told(&page(&press));
        assert!(
            told.len() == 1 && told[0].contains(tells),
            "{work}: {told:#?}"
        );
    }
    let right = page("<p>{fields.wipe}</p><p>{shop.open}</p><p>{1 + fields.shop.open}</p>");
    assert_eq!(told(&right), Vec::<String>::new());
}

/// A document holds data. Where a handler or a loop's key named a function of a value, the page
/// was built to look for a field of its name, which nothing gives.
#[test]
fn a_handler_and_a_key_are_given_fields_alone() {
    let press = |does: &str| {
        let button = format!("<button type=\"button\" on:press={{{does}}}>a</button>");
        told(&page(&button))
    };
    for does in [
        "() => n = open(shop)",
        "() => n = shop.open",
        "() => n = shop.open + shop.count",
        "() => n = fields.shop.open",
        "resumable(captures = { shop }) => { n = shop.open }",
        "resumable(captures = { fields.shop }) => { n = fields.shop.open }",
    ] {
        assert_eq!(press(does), Vec::<String>::new(), "{does}");
    }
    let listed = "resumable(captures = { fields.shop.called }) => \
                  { if fields.shop.called == \"a\" { n = 1 } }";
    let public = page(&format!(
        "<button type=\"button\" on:press={{{listed}}}>a</button>"
    ))
    .replace("    cache private\n    placement origin\n", "");
    let told_of_it = told(&public);
    assert!(
        told_of_it.len() == 1 && told_of_it[0].contains("list the value it is run on, `fields`"),
        "{told_of_it:#?}"
    );
    for (key, right) in [("s.count", true), ("s.open", false)] {
        let each = format!("{{#each fields.all as s ({key})}}<p>{{s.count}}</p>{{/each}}");
        let src = page(&each)
            .replace(
                "owned: Int, shop: Shop }",
                "owned: Int, shop: Shop, all: List<Shop> }",
            )
            .replace("count: 2 } } }", "count: 2 }, all: [] } }");
        let told = told(&src);
        assert_eq!(told.is_empty(), right, "{key}: {told:#?}");
        let of_it = "`s.open` runs a function: key it on a field";
        assert!(
            told.iter()
                .all(|t| t.starts_with("PW6601") && t.contains(of_it)),
            "{told:#?}"
        );
    }
}

/// A materialization is run by the materializer alone.
#[test]
fn a_materialization_is_no_part_of_a_page() {
    let kept = "materialize Kept(s: Shop) -> Int {\n    partition public\n    \
                regenerate on_invalidation\n    stampede single_flight\n    \
                fallback last_known_good\n\n    s.count + 9\n}\n";
    for (markup, tells) in [
        ("{Kept(shop)}", "PW0027 `Kept` is a materialization"),
        ("{shop.Kept}", "which the materializer alone runs"),
        (
            "{1 + shop.Kept}",
            "the materializer decides when `Kept` runs",
        ),
    ] {
        let told = told(&(page(&format!("<p>{markup}</p>")) + kept));
        assert!(told.len() == 1 && told[0].contains(tells), "{told:#?}");
    }
}

#[test]
fn a_query_that_requires_a_predicate_is_read_by_a_binding_alone() {
    let told_of = |src: &str, by: &str| {
        let told = told(src);
        assert_eq!(told.len(), 1, "{src}{told:#?}");
        let (code, rest) = told[0].split_once(' ').expect("a code");
        assert_eq!(code, "PW6926", "{told:#?}");
        assert!(rest.starts_with(&format!("`{by}` ")), "{told:#?}");
        assert!(rest.contains(" `staff`, which requires Staff"), "{told:#?}");
    };
    for staff in ways("staff") {
        told_of(&page(&format!("<p>{{{staff}}}</p>")), "P");
        told_of(&page(&format!("<p>{{1 + {staff}}}</p>")), "P");
        let held = format!("fn held(shop: Shop) -> Int !{{}} {{ {staff} }}\n");
        told_of(&(page("a") + &held), "held");
    }
    let bound = page("<p>{asked}</p>").replace(
        "    view {\n",
        "    let asked = query staff(Shop { name: \"a\", count: 1 })\n    view {\n",
    );
    let told_of_it = told(&bound);
    assert!(
        !told_of_it.iter().any(|t| t.starts_with("PW6926")),
        "{told_of_it:#?}"
    );
    assert_eq!(told(&page("<p>{fields.staff}</p>")), Vec::<String>::new());
}

/// A shared cache, and an element that is measured and changed by what measuring it says.
#[test]
fn a_shared_cache_and_a_frame_follow_a_member() {
    for (read, tells) in [("owned", true), ("open", false)] {
        // No backend compiles `v.f()` of a function that a program declares.
        for way in ways(read)
            .into_iter()
            .filter(|w| tells || !w.ends_with("()"))
        {
            let shared = format!(
                "{DECLARED}public query Kept() -> Int !{{}}\n    cache shared\n    \
                 freshness 5.minutes\n{{\n    let shop = Shop {{ name: \"a\", count: 1 }}\n    \
                 {way}\n}}\n"
            );
            let told = told(&shared);
            assert_eq!(told.len(), usize::from(tells), "{way}: {told:#?}");
            assert!(told.iter().all(|t| t.starts_with("PW5001")), "{told:#?}");
        }
    }
    for change in ["shrink(self)", "self.shrink", "self.shrink()"] {
        let src = format!(
            "{DECLARED}component Panel() {{\n    placement browser\n    \
             let h = observe resize(self) -> Float\n    frame {{\n        \
             mutate {{ {change} }}\n    }}\n}}\n"
        );
        let found = check_sources(&beside(&src)).into_iter();
        let codes: Vec<String> = found
            .filter(|(name, _)| name == "t.pw")
            .flat_map(|(_, ds)| ds)
            .map(|d| d.code.to_string())
            .collect();
        assert_eq!(codes, ["PW0403"], "{change}");
    }
}

/// What a component is given to call is what it calls, by either name.
#[test]
fn a_contract_imports_a_member_that_is_a_component() {
    for (way, imports) in ways("grown").iter().map(|w| (w.as_str(), true)).chain([
        ("shop.count", false),
        ("open(shop)", false),
        ("shop.open", false),
    ]) {
        let src = format!(
            "{DECLARED}query Reads() -> Int !{{}}\n    freshness 5.minutes\n{{\n    \
             let shop = Shop {{ name: \"a\", count: 1 }}\n    {way}\n}}\n"
        );
        let units: Vec<Unit> = (beside(&src).into_iter())
            .map(|(path, src)| Unit {
                path,
                hir: lower_file(&src, &parse_tree(&src).green),
                src,
            })
            .collect();
        let hirs: Vec<&Hir> = units.iter().map(|u| &u.hir).collect();
        let ws = Workspace::build(&hirs);
        let sigs = Signatures::build(&ws, &hirs);
        let all = contracts(&hirs, &sigs, &ws);
        let reads = all.iter().find(|c| c.component_id == "t.Reads");
        let names = &reads.expect("t.Reads").imports;
        let given: Vec<&str> = names.iter().map(|i| i.interface.as_str()).collect();
        let expected: &[&str] = if imports { &["pw:app/t.grown"] } else { &[] };
        assert_eq!(given, expected, "{way}");
    }
}
