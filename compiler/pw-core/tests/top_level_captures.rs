//! **What a handler at the top of the page captures is set again when it
//! changes** (ADR-0217, ADR-0210's urgent defect 2).
//!
//! A row's captures were set again with the row (ADR-0172). A handler at the
//! top of the page was in no plan: a button on the cart's page that captured
//! the cart kept the cart the page was first rendered with, and a press after
//! a commit, or during a speculation, sent that. The plan lists it now, for
//! the server, and the page's speculation renders it again in the browser.

use pw_core::check::Unit;
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;

/// The store, its cart's page given a button that captures the cart.
fn store(keep: bool) -> Vec<Unit> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
        "examples/store",
    ] {
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        files.sort();
        for p in files {
            let mut src = std::fs::read_to_string(&p).expect("read");
            if keep && p.ends_with("examples/store/app.pw") {
                // Track `order-total`: after the code's and the typed tip's.
                let page = "    signal tip_typed: String = \"\"\n\n    view {\n        <title>Your cart</title>\n        <main>\n";
                assert!(src.contains(page), "the cart's page");
                src = src
                    .replacen("import domain.{ ", "import domain.{ CartLine, ", 1)
                    .replacen(
                        page,
                        "    signal tip_typed: String = \"\"\n    signal kept: List<CartLine> = []\n\n    view {\n        <title>Your cart</title>\n        <main>\n            <button type=\"button\" id=\"keep\" on:press={resumable(captures = { cart }) => kept = cart.lines}>Keep</button>\n",
                        1,
                    );
            }
            out.push((p.display().to_string(), src));
        }
    }
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw"),
    ));
    out.into_iter()
        .map(|(path, src)| Unit {
            hir: lower_file(&src, &parse_tree(&src).green),
            path,
            src,
        })
        .collect()
}

/// The cart page's planned captures, and its speculation's regions and module.
fn cart_page(keep: bool) -> (Vec<u32>, Vec<u32>, String) {
    let build = pw_core::program::build(&store(keep)).expect("builds");
    let plan = build
        .pages
        .into_iter()
        .find(|p| p.page == "store.page.CartPage~ui")
        .expect("the cart's page")
        .plan
        .expect("planned");
    let speculation = build
        .speculations
        .into_iter()
        .find(|s| s.page == "store.page.CartPage~ui")
        .expect("the cart's speculation");
    let pw_core::backend::wasm::Encoding::Encoded(module) = speculation.module else {
        panic!("the cart's speculation compiles");
    };
    (plan.captures, module.regions, module.source)
}

#[test]
fn a_handlers_captures_at_the_top_are_planned_and_speculated() {
    let (captures, regions, source) = cart_page(true);
    assert_eq!(captures.len(), 1, "the button's: {captures:?}");
    assert!(regions.contains(&captures[0]), "{regions:?}");
    assert!(
        source.contains(&format!("{{ kind: \"captures\", part: {} }}", captures[0])),
        "{source}"
    );
}

#[test]
fn a_page_whose_handlers_capture_no_query_plans_none() {
    // The store's own cart page: its rows' handlers capture each `line`,
    // which the row sets again (ADR-0172).
    let (captures, _, source) = cart_page(false);
    assert_eq!(captures, Vec::<u32>::new());
    assert!(!source.contains("kind: \"captures\""), "{source}");
}

/// A page of two queries, each speculated on by a command of its own, and `markup`.
fn two_queries(markup: &str) -> Vec<Unit> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let query = |name: &str, command: &str, count: u32| {
        format!(
            "query {name}() -> Bag !{{}}\n    freshness 5.minutes\n\
             {{ Bag {{ name: \"{name}\", count: {count} }} }}\n\n\
             command {command}(q: Int) -> Result<Int, String>\n    requires Anyone\n    \
             idempotent_by InteractionId\n    invalidates {name}()\n    \
             optimistic {name}() as b => more(b, q)\n{{ Ok(q) }}\n\n"
        )
    };
    let press = |command: &str| {
        format!(
            "<button type=\"button\" on:press|refusable={{() => {{ let _a = {command}(1) }}}}>\
             a</button>"
        )
    };
    let page = format!(
        "module t\n\nopaque type InteractionId = String\n\
         type Bag = Bag {{ name: String, count: Int }}\n\n\
         fn more(b: Bag, q: Int) -> Bag !{{}} {{ Bag {{ name: b.name, count: b.count + q }} }}\n\n\
         {}{}page P() {{\n    route \"/p\"\n    signal n: Int = 0\n    \
         let bag = query first()\n    let other = query second()\n    view {{\n        \
         <title>t</title>\n        <main>{}{}{markup}</main>\n    }}\n}}\n",
        query("first", "one", 2),
        query("second", "two", 3),
        press("one"),
        press("two"),
    );
    let mut out = vec![("t.pw".to_string(), page)];
    for package in ["pw-std", "pw-platform-web"] {
        for file in std::fs::read_dir(root.join(package)).expect("a package") {
            let path = file.expect("a file").path();
            if path.extension().is_some_and(|x| x == "pw") {
                let text = std::fs::read_to_string(&path).expect("a library file");
                out.push((path.display().to_string(), text));
            }
        }
    }
    out.sort();
    let unit = |(path, src): (String, String)| Unit {
        hir: lower_file(&src, &parse_tree(&src).green),
        path,
        src,
    };
    out.into_iter().map(unit).collect()
}

/// **What an element's handlers capture is written again for each value they read** that the page
/// speculates on, and what they read beside it the element has (amended 2026-12-31).
#[test]
fn a_handler_of_two_queries_is_written_again_for_each() {
    let markup = "<button type=\"button\" on:press={() => n = bag.count + other.count}>c</button>";
    let build = pw_core::build::build(&two_queries(markup)).expect("builds");
    assert_eq!(build.refusals(), Vec::<String>::new());
    let speculation = build.speculations.into_iter().find(|s| s.page == "t.P~ui");
    let module = speculation.expect("the page's").module;
    let pw_core::backend::wasm::Encoding::Encoded(module) = module else {
        panic!("the page's speculation compiles");
    };
    let [part] = module.regions[..] else {
        panic!("one part: {:?}", module.regions);
    };
    for query in ["bag", "other"] {
        let region = format!("\"{query}\": [{{ kind: \"captures\", part: {part} }}],");
        assert!(
            module.source.contains(&region),
            "{region}\n{}",
            module.source
        );
    }
}

/// **An attribute of two queries is refused**, as a block of two is: it is written whole, and the
/// document holds its text alone. Until 2026-12-31 a press stopped the page's whole speculation.
#[test]
fn an_attribute_of_two_queries_is_refused() {
    let refusals = |markup: &str| {
        let build = pw_core::build::build(&two_queries(markup)).expect("builds");
        build.refusals()
    };
    let refused = refusals("<i title=\"{bag.name}{other.name}\">c</i>");
    let says = "reads `other.name` beside `bag` in an attribute, which the browser writes again";
    assert!(
        refused.len() == 1 && refused[0].contains(says),
        "{refused:#?}"
    );
    // Controls: an attribute of one query, and one of each.
    for held in [
        "<i title=\"{bag.name}{bag.count}\">c</i>",
        "<i title={bag.name} class={other.name}>c</i>",
    ] {
        assert_eq!(refusals(held), Vec::<String>::new(), "{held}");
    }
}
