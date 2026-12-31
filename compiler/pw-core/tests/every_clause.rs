//! **Every clause of a declaration is read** (ADR-0473): before the brace, first
//! in it, or after any line of it, and by the rules that judge it at the head.
//!
//! A clause in the braces was read by nothing where another stood before the
//! brace, and one written after a line of a page was read only where a reader of
//! its own put its words together again. `not_found_on` after a `signal` was told
//! nothing, and the page answered 200 where it means 404. Each test states one
//! place, with a control.

use pw_core::check::check_sources;
use pw_core::lower::lower_file;
use pw_core::page_values::PageValues;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;
use pw_syntax::parse_tree;

/// What the checker says: each code, and the text it underlines.
fn told(src: &str) -> Vec<[String; 2]> {
    check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, found)| found)
        .map(|d| [d.code.to_string(), src[d.primary_span].to_string()])
        .collect()
}

/// The codes alone.
fn codes(src: &str) -> Vec<String> {
    told(src).into_iter().map(|[code, _]| code).collect()
}

fn right(src: &str) {
    assert_eq!(told(src), Vec::<[String; 2]>::new(), "{src}");
}

/// The clauses of the declaration `name`, in the order the compiler has them.
fn clauses(src: &str, name: &str) -> Vec<String> {
    let hir = lower_file(src, &parse_tree(src).green);
    (hir.all_decls())
        .filter(|(_, d)| d.name == name)
        .flat_map(|(_, d)| &d.policies)
        .map(|p| format!("{} {}", p.name, p.value).trim().to_string())
        .collect()
}

/// What a host is told of the page `t.P`.
fn plan(src: &str) -> PageValues {
    let hir = lower_file(src, &parse_tree(src).green);
    let hirs = vec![&hir];
    let workspace = Workspace::build(&hirs);
    let signatures = Signatures::build(&workspace, &hirs);
    let pages = pw_core::page_values::pages(&hirs, &workspace, &signatures);
    let page = pages.into_iter().find(|p| p.page == "t.P~ui");
    let plan = page.map(|p| p.plan);
    assert!(matches!(plan, Some(Ok(_))), "{plan:?}\n{src}");
    plan.unwrap().unwrap()
}

const SHOWN: &str = "view {\n        <title>a</title>\n        <p>a</p>\n    }";

const SHELL: &str = "layout Shell {\n    view {\n        <main><slot /></main>\n    }\n}\n\n";

/// What a page reads that may name nothing, or another address of it.
const ORDERS: &str = "opaque type OrderId = String\n\ntype Order = Order { name: String }\n\n\
     type Orders =\n    | Missing\n    | Moved(OrderId)\n\n\
     public query Read(id: OrderId) -> Result<Order, Orders>\n    freshness 30.seconds\n    \
     consistency snapshot\n    cache shared\n    key id\n    concurrency one_per_key\n    \
     on_key_change cancel\n    timeout 2.seconds\n{\n    todo\n}\n\n";

/// A page of an order, with `head` first in it and `after` after its first line.
fn page_of_an_order(head: &str, after: &str) -> String {
    format!(
        "module t\n\n{ORDERS}page P(id: OrderId) {{\n    route \"/orders/{{id}}\"\n    {head}\n    \
         let order = query Read(id)\n    {after}\n    view {{\n        \
         <title>{{order.name}}</title>\n        <p>{{order.name}}</p>\n    }}\n}}\n"
    )
}

/// **A clause in the braces is read beside one before them.** Two pages with
/// `cache private` above the `{` could both be served at `route "/d"`.
#[test]
fn a_clause_in_the_braces_is_read_beside_one_before_them() {
    let page = |name: &str, above: &str, within: &str| {
        format!("page {name}()\n    {above}\n{{\n    {within}\n    {SHOWN}\n}}\n")
    };
    let two = |a: &str, b: &str| {
        let route = |at: &str| format!("route \"{at}\"");
        let a = page("A", "cache private", &route(a));
        format!("module t\n\n{a}\n{}", page("B", "cache private", &route(b)))
    };
    assert_eq!(codes(&two("/d", "/d")), ["PW0341"]);
    right(&two("/d", "/e"));
    let banana = format!("module t\n\n{}", page("A", "route \"/d\"", "cache banana"));
    assert_eq!(told(&banana), [["PW0335", "cache banana"]]);
    right(&banana.replace("banana", "private"));
    // In the order they are written, each once.
    let both =
        "cache private\n    partition private\n    signal n: Int = 0\n    revision content_hash";
    let both = format!("module t\n\n{}", page("A", "route \"/d\"", both));
    assert_eq!(
        clauses(&both, "A"),
        [
            "route \"/d\"",
            "cache private",
            "partition private",
            "revision content_hash"
        ]
    );
    // A query's, whose block is code after its clauses.
    let query = "module t\n\nquery Q(id: Int) -> Int\n    key id\n{\n    cache banana\n    id\n}\n";
    assert_eq!(told(query), [["PW0335", "cache banana"]]);
    right(&query.replace("banana", "private"));
}

/// **What a clause holds that is code is read too**, wherever the clause is: a
/// resource with `placement` above the `{` released nothing, and was not told.
#[test]
fn a_clause_that_holds_code_is_read_in_every_place() {
    let g = "fn g() -> () !{} {\n    todo\n}\n";
    for (above, within) in [
        (
            "",
            "placement browser\n    affine\n    acquire { nowhere(1) }\n    release(h) { g() }",
        ),
        (
            "\n    placement browser",
            "affine\n    acquire { nowhere(1) }\n    release(h) { g() }",
        ),
        (
            "\n    affine",
            "let x = 1\n    acquire { nowhere(1) }\n    release(h) { g() }",
        ),
        (
            "\n    affine\n    release(h) { g() }",
            "acquire { nowhere(1) }",
        ),
        (
            "\n    affine\n    release(h) { nowhere(1) }",
            "acquire { 1 }",
        ),
        (
            "",
            "affine\n    let x = 1\n    acquire { 1 }\n    release(h) { nowhere(1) }",
        ),
        ("", "affine\n    acquire\n    { nowhere(1) }"),
        (
            "",
            "let x = 1\n    affine\n    acquire { 1 }\n    release(h)\n    { nowhere(1) }",
        ),
    ] {
        let src = format!("module t\n\n{g}\nresource R() -> Int{above}\n{{\n    {within}\n}}\n");
        // Once: the name of a call in a clause was told as a name and as a call.
        assert_eq!(told(&src), [["PW0021", "nowhere(1)"]], "{src}");
        right(&src.replace("nowhere(1)", "1"));
        assert!(clauses(&src, "R").iter().any(|c| c == "affine"), "{src}");
    }
    // So is one of an interface, a declaration with no braces.
    let interface = "module t\n\nresource R() -> Int\n    affine\n    release(h) { nowhere(1) }\n";
    assert_eq!(told(interface), [["PW0021", "nowhere(1)"]]);
    let into = interface.replace("nowhere", "Nowhere.at");
    assert_eq!(told(&into), [["PW0021", "Nowhere.at(1)"]]);
    // What a `release` is given has its name there and nowhere else.
    let named = "acquire { 1 }\n    release(h) { g(h) }";
    let named = format!(
        "module t\n\nfn g(n: Int) -> () !{{}} {{\n    todo\n}}\n\nresource R() -> Int\n    affine\n\
         {{\n    {named}\n}}\n"
    );
    right(&named);
    assert_eq!(told(&named.replace("g(h)", "g(i)")), [["PW0021", "i"]]);
}

/// **A page's clause after a line is read as before the first**: the page
/// answers 404 and 308, is shown in its layout, and is its audience's.
#[test]
fn a_pages_clause_after_a_line_is_read() {
    let clauses = "not_found_on Orders.Missing\n    redirect_on Orders.Moved permanent";
    for src in [page_of_an_order(clauses, ""), page_of_an_order("", clauses)] {
        right(&src);
        let bindings = plan(&src).bindings;
        assert_eq!(bindings.len(), 1, "{src}");
        let order = &bindings[0];
        assert_eq!(order.not_found, ["missing"], "{src}");
        assert!(
            order.redirect.as_ref().is_some_and(|r| r.permanent),
            "{src}"
        );
    }
    // Each is held there to what it is held to at the head.
    for (clause, code) in [
        ("not_found_on Orders.Nothing", "PW0342"),
        ("redirect_on Orders.Missing permanent", "PW0350"),
        ("cache banana", "PW0335"),
        ("freshness 1.seconds", "PW5105"),
        ("layout Order", "PW0352"),
    ] {
        let after = told(&page_of_an_order("", clause));
        assert_eq!(after, told(&page_of_an_order(clause, "")), "{clause}");
        assert_eq!(codes(&page_of_an_order("", clause)), [code], "{clause}");
    }
    let shell = "layout Shell {\n    view {\n        <main><slot /></main>\n    }\n}";
    let of =
        |lines: &str| format!("module t\n\n{shell}\n\npage P() {{\n    {lines}\n    {SHOWN}\n}}\n");
    let shown = of("signal n: Int = 0\n    route \"/\"\n    layout Shell\n    privacy Public");
    right(&shown);
    assert!(plan(&shown).layout.is_some());
    assert!(
        plan(&shown.replace("    layout Shell\n", ""))
            .layout
            .is_none()
    );
}

/// A page's `fragment` names the signal it binds, which stands before it here.
#[test]
fn a_fragment_after_its_signal_binds_it() {
    let page = |lines: &str| {
        format!(
            "module t\n\npage P() {{\n    route \"/\"\n    {lines}\n    view {{\n        \
             <title>a</title>\n        <p>{{which}}</p>\n    }}\n}}\n"
        )
    };
    let signal = "signal which: String = \"all\"";
    let clause = "fragment which \"/\" => \"all\",\n        \"/active\" => \"active\"";
    for lines in [
        format!("{clause}\n    {signal}"),
        format!("{signal}\n    {clause}"),
    ] {
        let src = page(&lines);
        right(&src);
        assert!(plan(&src).fragment.is_some(), "{src}");
        let other = src.replace("fragment which", "fragment other");
        assert_eq!(codes(&other), ["PW6101"], "{other}");
    }
}

/// **What was right after a line is right**, and is what it was: a route, a
/// world and a cache, each on a line or after a `;`.
#[test]
fn a_clause_that_was_read_after_a_line_still_is() {
    for lines in [
        "signal n: Int = 0\n    route \"/x\"\n    cache private\n    placement origin",
        "signal n: Int = 0\n    route \"/x\"; cache private; placement origin; signal m: Int = 1",
        "signal n: Int = 0; route \"/x\"; cache private\n    placement origin",
        "signal n: Int = 0\n    // Where it is.\n    route \"/x\" // Here.\n    cache private\n    \
         placement origin",
        "route \"/x\"; cache private;\n    placement origin;\n    signal n: Int = 0",
    ] {
        let src = format!("module t\n\npage P() {{\n    {lines}\n    {SHOWN}\n}}\n");
        right(&src);
        assert_eq!(plan(&src).route.as_deref(), Some("/x"), "{src}");
        assert_eq!(
            clauses(&src, "P"),
            ["route \"/x\"", "cache private", "placement origin"]
        );
    }
    // After the page's `view { .. }` too, and on a line with it.
    right(&format!(
        "module t\n\npage P() {{\n    {SHOWN}\n    route \"/x\"\n}}\n"
    ));
    let one = "module t\n\npage P() { route \"/x\"; view { <title>a</title><p>a</p> } }\n";
    right(one);
    assert_eq!(plan(one).route.as_deref(), Some("/x"));
    // Two on one line with nothing between are two statements, as they were.
    let one = one.replace("route \"/x\";", "signal n: Int = 0 route \"/x\";");
    let beside = ["PW0030", "route"].map(String::from);
    assert!(told(&one).contains(&beside), "{one}");
}

/// **A clause with no value and one that is a block end at a `;` too**, first in
/// the braces and after a line.
#[test]
fn a_clause_with_no_value_ends_at_a_separator() {
    for lines in [
        "affine; acquire { 1 }; release(h) { h }",
        "let x = 1; affine; acquire { 1 }; release(h) { h }",
        "let x = 1\n    affine\n    acquire { 1 }\n    release(h) { h }",
    ] {
        let src = format!("module t\n\nresource R() -> Int {{\n    {lines}\n}}\n");
        right(&src);
        let said = clauses(&src, "R").len();
        assert_eq!(said, 3, "{src}");
    }
    right("module t\n\nresource R() -> Int { acquire { 1 }; release(h) { h }; affine }\n");
}

/// **A `{` after a value's name is a text's hole**: `key {n}`, written with no
/// element round it, is no `key` clause where `key` is a value.
#[test]
fn a_brace_after_a_word_of_a_view_is_a_value() {
    for word in ["key", "scope", "route", "load"] {
        let src = format!(
            "module t\n\nview V(n: Int) !{{}} {{\n    let {word} = n\n    {word} {{n}}\n    <p>a</p>\n}}\n"
        );
        assert_eq!(told(&src), [["PW5056", word]], "{src}");
    }
    // Nor is a word that would name a table's field a clause there: it is the text it
    // looks like, and is told so once, in each place.
    for text in ["order {n}", "row, n", "bounded {n}", "route {n}"] {
        for first in ["", "let a = n\n    "] {
            let src = format!(
                "module t\n\nview V(n: Int) !{{}} {{\n    {first}{text}\n    <p>a</p>\n}}\n"
            );
            assert_eq!(told(&src), [["PW5056", text]], "{src}");
        }
    }
}

/// **Before the brace a clause's word is enough**, as nothing else can be there: with a
/// wrong value or with none, it is told what it takes. `order "added"` was told "expected
/// a declaration", as was all that followed it.
#[test]
fn before_the_brace_a_clauses_word_is_enough() {
    // What the library declares is not what is asked here.
    let of_a_table = |table: String| {
        let row = "type R =\n    R {\n        id: Int,\n    }";
        let found = told(&format!("module T\n\n{row}\n\ntable T{table}\n"));
        let found = found.into_iter().filter(|[code, _]| code != "PW5201");
        found.collect::<Vec<_>>()
    };
    let table = |clause: &str| of_a_table(format!("\n    row R\n    key id\n    {clause}\n{{\n}}"));
    let kinds = [
        "order", "index", "unique", "refers", "window", "asset", "migrate", "owned", "shares",
        "written", "private",
    ];
    for word in kinds {
        for value in ["", " 3", " \"x\"", " .a", " + a"] {
            let line = format!("{word}{value}");
            assert_eq!(table(&line), [["PW0361", &line]], "{line}");
        }
    }
    for word in ["bounded", "sequence"] {
        for value in ["", " a", " \"x\""] {
            let line = format!("{word}{value}");
            assert_eq!(table(&line), [["PW0335", &line]], "{line}");
        }
    }
    // One that a table must have is told of its value alone, and not as missing too.
    for word in ["row", "key"] {
        for value in ["", " 3", " \"x\""] {
            let line = format!("{word}{value}");
            let other = if word == "row" { "key id" } else { "row R" };
            let found = of_a_table(format!("\n    {line}\n    {other}\n{{\n}}"));
            assert_eq!(found, [["PW0361", &line]], "{line}");
        }
    }
    // `private` too, whatever is below it: a clause, or the brace.
    for below in ["order id", "bounded 5"] {
        let found = table(&format!("private\n    {below}"));
        assert_eq!(found, [["PW0361", "private"]], "{below}");
    }
    // And of a declaration that takes no such clause, as whose it is.
    for word in kinds
        .into_iter()
        .chain(["bounded", "sequence", "row", "version", "layout", "set"])
    {
        for value in ["", " 3", " a"] {
            let line = format!("{word}{value}");
            let src =
                format!("module t\n\nquery Q(a: Int) -> Int !{{}}\n    {line}\n{{\n    a\n}}\n");
            assert_eq!(told(&src), [["PW5105", &line]], "{line}");
        }
    }
    // A function's `set` with no value names nothing, and is told so once.
    let set = "module t\n\nfn f(a: Int) -> Int !{}\n    set\n{\n    a\n}\n";
    assert_eq!(told(set), [["PW0335", "set"]]);
    // In its block a word alone is no clause, so the table does not read it, and it is
    // told what it lacks.
    let block = " {\n    order\n    row R\n    key id\n}";
    assert_eq!(of_a_table(block.to_string()), [["PW0335", "order"]]);
    let src = format!("module T\n\ntype R = R {{ id: Int }}\n\ntable T{block}\n");
    let found = check_sources(&[("t.pw".to_string(), src)]);
    let mut said = found.iter().flat_map(|(_, ds)| ds).map(|d| &d.message);
    assert!(said.any(|m| m == "`order`: it is given no value"));
}

/// Two of those words begin a declaration too, which may follow one with no brace.
#[test]
fn a_layout_and_a_private_function_follow_a_declaration_with_no_brace() {
    let layout = "layout Shell() {\n    view {\n        <main><slot /></main>\n    }\n}\n";
    let predicate = "predicate P(a: Int)\n    says \"No.\"";
    for bare in ["event E(a: Int)", "signal s: Bool", predicate] {
        right(&format!("module t\n\n{bare}\n\n{layout}"));
        let below = layout.replace("layout ", "layout // the frame\n");
        right(&format!("module t\n\n{bare}\n\n{below}"));
        for private in [
            "private fn g() -> Int !{} { 1 }",
            "private\nfn g() -> Int !{} { 1 }",
        ] {
            right(&format!("module t\n\n{bare}\n\n{private}\n"));
        }
    }
    // And a page is shown in one, which its clause names.
    let page = "page P()\n    layout Shell\n{\n    view {\n        <p>a</p>\n    }\n}\n";
    right(&format!("module t\n\n{layout}\n{page}"));
}

/// **Each kind of declaration reads its clauses on every line of its block**, but
/// for a query and a command, whose block is code after its clauses (ADR-0216).
#[test]
fn each_kind_reads_its_clauses_after_a_line() {
    for (decl, name) in [
        (
            "view V() {\n    LINE\n    placement edge\n    <p>a</p>\n}",
            "V",
        ),
        (
            "component V() {\n    LINE\n    placement edge\n    view { <p>a</p> }\n}",
            "V",
        ),
        (
            "page V() {\n    LINE\n    placement edge\n    view { <title>a</title><p>a</p> }\n}",
            "V",
        ),
        (
            "subscription V() -> Int {\n    LINE\n    placement edge\n    1\n}",
            "V",
        ),
        (
            "resource V() -> Int {\n    LINE\n    placement edge\n    affine\n    acquire { 1 }\n}",
            "V",
        ),
        (
            "materialize V() -> Int {\n    LINE\n    placement edge\n    x\n}",
            "V",
        ),
        (
            "replicated V() -> Int {\n    LINE\n    placement edge\n}",
            "V",
        ),
        (
            "paint V() {\n    LINE\n    placement edge\n    draw(c) { () }\n}",
            "V",
        ),
        ("effect V {\n    LINE\n    placement edge\n}", "V"),
        ("source V {\n    LINE\n    placement edge\n}", "V"),
        ("table V {\n    LINE\n    placement edge\n}", "V"),
        ("upload V {\n    LINE\n    placement edge\n}", "V"),
        (
            "predicate V() {\n    LINE\n    placement edge\n    true\n}",
            "V",
        ),
        ("event V() {\n    LINE\n    placement edge\n}", "V"),
        (
            "layout V {\n    LINE\n    placement edge\n    view { <slot /> }\n}",
            "V",
        ),
        (
            "handler_policy {\n    LINE\n    placement edge\n}",
            "handler_policy",
        ),
    ] {
        let decl = format!("module t\n\n{decl}\n");
        let after = clauses(&decl.replace("LINE", "let x = 1"), name);
        assert_eq!(
            after,
            clauses(&decl.replace("    LINE\n", ""), name),
            "{decl}"
        );
        assert!(after.starts_with(&["placement edge".into()]), "{decl}");
    }
    let affine =
        "module t\n\nresource R() -> Int {\n    let x = 1\n    affine\n    acquire { 1 }\n}\n";
    assert_eq!(clauses(affine, "R"), ["affine", "acquire { 1 }"]);
    for head in ["query", "command"] {
        let decl = |lines: &str| {
            format!("module t\n\n{head} V(id: Int) -> Int {{\n    {lines}\n    id\n}}\n")
        };
        assert_eq!(
            clauses(&decl("placement edge\n    let x = 1"), "V"),
            ["placement edge"]
        );
        let after = decl("let x = 1\n    placement edge");
        assert_eq!(clauses(&after, "V"), Vec::<String>::new());
        assert!(told(&after).contains(&["PW0021".to_string(), "placement".to_string()]));
    }
    // A word that is no clause's is no unknown one after a line, beside a clause or
    // not.
    let word = "module t\n\npage P() {\n    let x = 1\n    cache private\n    nosuch word\n    \
                view { <title>a</title><p>a</p> }\n}\n";
    assert_eq!(told(word), [["PW0030", "word"]]);
    assert_eq!(
        told(&word.replace("    cache private\n", "")),
        [["PW0030", "word"]]
    );
    // A function's body has none.
    let f = "module t\n\nfn f() -> Int !{} {\n    placement edge\n    1\n}\n";
    assert_eq!(clauses(f, "f"), Vec::<String>::new());
}

/// **What the clause of each other kind says is judged after a line** as it is
/// before the first.
#[test]
fn a_clause_of_another_kind_is_judged_after_a_line() {
    let first = |of: &str, line: &str| of.replace("LINE\n    ", "").replace("CLAUSE", line);
    let after = |of: &str, line: &str| of.replace("LINE", "let x = 1").replace("CLAUSE", line);
    let event = "event E(id: Int)\n\nquery Q(id: Int) -> Int {\n    id\n}\n\n";
    let made = format!(
        "module t\n\n{event}materialize M(id: Int) {{\n    placement origin\n    partition private\n    \
         depends_on Q(id)\n    LINE\n    CLAUSE\n    regenerate on_invalidation\n}}\n"
    );
    let effect = "module t\n\neffect E {\n    capability c.d\n    LINE\n    CLAUSE\n}\n";
    for (of, clause, code) in [
        (&made[..], "invalidates_on Nowhere(id)", "PW5100"),
        (&made[..], "invalidates_on E(nothing)", "PW5104"),
        (&made[..], "cache private", "PW5105"),
        (effect, "cache private", "PW5105"),
        (effect, "impact banana", "PW0335"),
    ] {
        let found = told(&after(of, clause));
        assert_eq!(found, told(&first(of, clause)), "{of}\n{clause}");
        assert_eq!(codes(&after(of, clause)), [code], "{clause}");
    }
    // Its value was told beside it, as a name.
    let view = "module t\n\nview V(n: Int) !{} {\n    LINE\n    CLAUSE\n    <p>{n}</p>\n}\n";
    for clause in ["emits Nowhere", "capability a.b", "cache private"] {
        let found = told(&after(view, clause));
        assert_eq!(found, [["PW5105", clause]]);
        assert_eq!(found, told(&first(view, clause)));
    }
    right(&after(&made, "invalidates_on E(id)"));
    let said = "module t\n\npredicate P(n: Int) {\n    let m = n\n    says \"No.\"\n    m == 1\n}\n\n\
                command C(n: Int) -> Int\n    requires P(n)\n{\n    n\n}\n";
    right(said);
    let word = said.replace("says \"No.\"", "says No");
    assert_eq!(codes(&word), ["PW0351"]);
}

/// **A clause written twice is told, once**, wherever the two are written, and at
/// the second (PW0028, ADR-0098): the first is what every reader reads.
#[test]
fn a_clause_written_twice_is_told() {
    let page = |above: &str, lines: &str| {
        format!("module t\n\npage P(){above}\n{{\n    route \"/x\"\n    {lines}\n    {SHOWN}\n}}\n")
    };
    let line = "signal n: Int = 0";
    for src in [
        page("", "cache private\n    cache shared"),
        page("\n    cache private", "cache shared"),
        page("\n    cache private", &format!("{line}\n    cache shared")),
        page("", &format!("cache private\n    {line}\n    cache shared")),
        page("", &format!("{line}\n    cache private\n    cache shared")),
        page("", &format!("{line}\n    cache private; cache shared")),
    ] {
        assert_eq!(told(&src), [["PW0028", "cache shared"]], "{src}");
        right(
            &src.replacen("cache shared", "", 1)
                .replace("private; ", "private"),
        );
    }
    // The same word twice is told too: one of the two says nothing.
    let same = page("\n    cache private", "cache private");
    assert_eq!(told(&same), [["PW0028", "cache private"]]);
    let handlers =
        "module t\n\nhandler_policy {\n    load eager\n    load on_first_interaction\n}\n";
    assert_eq!(told(handlers), [["PW0028", "load on_first_interaction"]]);
    // A page's `layout` had a rule of its own beside this one, and was told twice.
    let shell = "module t\n\nlayout Shell {\n    view {\n        <main><slot /></main>\n    }\n}\n";
    for (first, second) in [("", "layout Shell\n    "), ("layout Shell\n    ", "")] {
        let page = format!(
            "{shell}\npage P() {{\n    layout Shell\n    {first}{line}\n    {second}{SHOWN}\n}}\n"
        );
        assert_eq!(told(&page), [["PW0028", "layout Shell"]], "{page}");
    }
    // An effect has as many impacts as it states, in both places.
    let effect = "module t\n\neffect E {\n    capability c.d\n    impact dom_write\n    let x = 1\n    \
                  impact paint_write\n}\n";
    right(effect);
    assert_eq!(clauses(effect, "E").len(), 3);
}

/// **A clause's word is a value's name where what follows says so**: an
/// operator, a `.`, a call's `(`, a `=`, or nothing. On the first line of a block
/// it was a clause, and `load.nosuch` was one that nothing read.
#[test]
fn a_clauses_word_that_names_a_value_is_a_value() {
    let made = |line: &str| {
        format!(
            "module t\n\nmaterialize M(of: Int) -> Int {{\n    partition private\n    {line}\n}}\n"
        )
    };
    for word in [
        "key", "load", "cache", "scope", "revision", "affine", "order", "window",
    ] {
        for line in [
            "let W = of\n    W",
            "let W = of\n    W + 1",
            "let W = of\n    W - 1",
            "let W = of\n    W * 2",
            "let W = of\n    W as Int",
            "let mut W = of\n    W = 2\n    W",
            "let W = (n: Int) => n + 1\n    W(of)",
            "let W = of; W",
        ] {
            let src = made(&line.replace('W', word));
            assert_eq!(parse_tree(&src).errors, [], "{src}");
            assert_eq!(clauses(&src, "M"), ["partition private"], "{src}");
            let of_a_name = told(&made(&line.replace('W', "named")));
            assert_eq!(told(&src).len(), of_a_name.len(), "{:?}\n{src}", told(&src));
        }
    }
    // First in a query's block too, where the word is a parameter.
    let q = |ty: &str, line: &str| {
        format!(
            "module t\n\ntype Who = Who {{ email: Int }}\n\nquery Q(key: {ty}) -> Int {{\n    {line}\n}}\n"
        )
    };
    right(&q("Int", "key"));
    right(&q("Int", "key + 1"));
    right(&q("Int", "key; key"));
    right(&q("Who", "key.email"));
    right(&q("fn(Int) -> Int", "key(1)"));
    assert_eq!(codes(&q("Who", "key.nosuch\n    1")), ["PW0610"]);
    // And the control: with its value after it, it is the clause.
    assert_eq!(clauses(&q("Int", "key key\n    1"), "Q"), ["key key"]);
    // A call of one is a call, whatever is below it: here, a block with the answer.
    for word in ["row", "key", "layout", "set", "cache"] {
        for line in ["W(a) {\n        1\n    }", "W(a)\n    { 1 }", "W(a)\n    1"] {
            let src = format!(
                "module t\n\nfn W(a: Int) -> Int !{{}} {{ a }}\n\nquery Q(a: Int) -> Int !{{}} {{\n    {line}\n}}\n"
            );
            right(&src.replace('W', word));
        }
    }
}

/// **A clause's word that heads none is told**, in each place. The grammar reads no
/// clause there, and the names check took the word for one with no value, which it did
/// not judge: `route; "/x"` was told nothing.
#[test]
fn a_clauses_word_that_heads_none_is_told() {
    let page = |lines: &str| format!("module t\n\npage P() {{\n    {lines}\n    {SHOWN}\n}}\n");
    let effect = |lines: &str| format!("module t\n\neffect E {{\n    {lines}\n}}\n");
    let held = |lines: &str| {
        format!(
            "module t\n\nresource R() -> Int {{\n    {lines}\n    \
             acquire {{ 1 }}\n}}\n"
        )
    };
    for word in ["route", "not_found_on", "redirect_on", "fragment"] {
        for (after, code) in [("; 1", "PW0335"), (", 1", "PW0335"), (" { 1 }", "PW0021")] {
            let line = format!("signal n: Int = 0\n    {word}{after}");
            let said = told(&page(&line));
            assert!(
                said.contains(&[code.to_string(), word.to_string()]),
                "{line}"
            );
        }
        // Nothing takes a `[` after it, so what heads a list is a clause.
        let list = format!("{word} [1]");
        let first = codes(&page(&list));
        assert_eq!(first.len(), 1, "{first:?}");
        assert_ne!(first, ["PW0021"], "{list}");
        assert_eq!(
            codes(&page(&format!("signal n: Int = 0\n    {list}"))),
            first
        );
    }
    for after in ["; 1", ", 1"] {
        let said = codes(&effect(&format!(
            "impact style_write\n    capability{after}"
        )));
        assert!(said.contains(&"PW0335".to_string()), "{after}");
    }
    // `release` is its block. With none it is told so, in each place, and `release.now`
    // is a name's.
    for none in ["release nowhere", "release 3"] {
        assert_eq!(told(&held(none)), [["PW0335", none]]);
        assert_eq!(
            told(&held(&format!("let x = 1\n    {none}"))),
            [["PW0335", none]]
        );
        let above =
            format!("module t\n\nresource R() -> Int\n    {none}\n{{\n    acquire {{ 1 }}\n}}\n");
        assert_eq!(told(&above), [["PW0335", none]]);
    }
    assert_eq!(told(&held("release.now")), [["PW0021", "release"]]);
    // On a page it is told that it is a resource's, and no more.
    let misplaced = "release nowhere";
    assert_eq!(told(&page(misplaced)), [["PW5105", misplaced]]);
    // A clause that takes a name, or a count, is one with a wrong value too.
    for line in ["order \"x\"", "order 3", "index [1]"] {
        assert_eq!(told(&page(line)), [["PW5105", line]]);
        assert_eq!(
            told(&page(&format!("signal n: Int = 0\n    {line}"))),
            [["PW5105", line]]
        );
    }
    let table = |first: &str, after: &str| {
        let row = "type Row = Row { id: String, name: String }";
        let src =
            format!("module T\n\n{row}\n\ntable T {{{first}\n    row Row\n    key id{after}\n}}\n");
        let all = told(&src).into_iter();
        all.filter(|t| t[0] != "PW5201").collect::<Vec<_>>()
    };
    assert_eq!(
        table("", "\n    order name\n    bounded 100"),
        Vec::<[String; 2]>::new()
    );
    for (line, code) in [("bounded lots", "PW0335"), ("order [name]", "PW0361")] {
        let line = format!("\n    {line}");
        assert_eq!(table(&line, ""), [[code, line.trim()]]);
        assert_eq!(table("", &line), [[code, line.trim()]]);
    }
}

/// Each code told, the text it underlines, and what to do.
fn helped(src: &str) -> Vec<[String; 3]> {
    check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, found)| found)
        .map(|d| {
            let help = d.repairs.first().map(|r| r.description.clone());
            [
                d.code.to_string(),
                src[d.primary_span].to_string(),
                help.unwrap_or_default(),
            ]
        })
        .collect()
}

/// **A clause written as another language writes a setting is told so**, once, and
/// what to write. It was a call, or a value, of a name that is nothing's, and nobody
/// was told: a page with `requires(Admin(id))` guarded nothing.
#[test]
fn a_clause_written_another_way_is_told_how_one_is_written() {
    let admin = "predicate Admin(id: String) {\n    says \"No.\"\n    id == \"root\"\n}\n\n";
    let page = |lines: &str| {
        format!("module t\n\n{admin}page P(id: String) {{\n    {lines}\n    {SHOWN}\n}}\n")
    };
    let resource = |lines: &str| {
        format!(
            "module t\n\nresource R(id: String) -> Int {{\n    {lines}\n    \
             acquire {{ 1 }}\n}}\n"
        )
    };
    let view =
        |lines: &str| format!("module t\n\nview W(id: String) {{\n    {lines}\n    <p>a</p>\n}}\n");
    let query = |lines: &str| {
        format!("module t\n\nquery Q(id: String) -> Int {{\n    {lines}\n    1\n}}\n")
    };
    // First in the braces, and after a line.
    let both = |made: &dyn Fn(&str) -> String, line: &str, code: &str, at: &str, help: &str| {
        for before in ["", "let one = 1\n    "] {
            let src = made(&format!("{before}{line}"));
            assert_eq!(helped(&src), [[code, at, help]], "{src}");
        }
    };
    for (line, right) in [
        ("route(\"/x/{id}\")", "route \"/x/{id}\""),
        ("route = \"/x/{id}\"", "route \"/x/{id}\""),
        ("route: \"/x/{id}\"", "route \"/x/{id}\""),
        ("cache(\"private\")", "cache private"),
        ("cache(private)", "cache private"),
        ("cache = private", "cache private"),
        ("cache = \"private\"", "cache private"),
        ("cache: private", "cache private"),
        ("cache => private", "cache private"),
        ("placement(\"edge\")", "placement edge"),
    ] {
        both(&page, line, "PW0335", line, &format!("write `{right}`"));
        // And what it says to write is taken.
        let made = page(right);
        let said = codes(&made);
        assert!(
            said.is_empty() || right == "placement edge",
            "{said:?}\n{made}"
        );
    }
    for (line, right) in [
        ("key(id)", "key id"),
        ("freshness(30.seconds)", "freshness 30.seconds"),
        ("affine()", "affine"),
    ] {
        both(&resource, line, "PW0335", line, &format!("write `{right}`"));
    }
    // One whose value is wrong as well is told of the value.
    let has = "write a value the policy has";
    let line = "freshness -1.seconds";
    both(&resource, line, "PW0335", line, has);
    both(&resource, "key(nowhere)", "PW0335", "key(nowhere)", has);
    let held = "write `release(held) { .. }`";
    both(&resource, "release(1)", "PW0335", "release(1)", held);
    // One with none, of the value it lacks.
    let lacks = "write its value after it, on its line";
    both(&page, "cache", "PW0335", "cache", lacks);
    both(&page, "route;", "PW0335", "route", lacks);
    // One of another declaration, whose it is.
    let guards = "move it to the command or the query it guards";
    let line = "requires(Admin(id))";
    both(&page, line, "PW0335", line, guards);
    let whose = "move `route` to a page or an upload, or remove it";
    for line in ["route: \"/x\"", "route => \"/x\"", "route = \"/x\""] {
        both(&resource, line, "PW5105", line, whose);
    }
    both(&view, "route => \"/x\"", "PW5105", "route => \"/x\"", whose);
    // A call there may be of a name that is missing, and is told so, and so may an
    // assignment in a view, whose lines are its markup's.
    for made in [&view as &dyn Fn(&str) -> String, &resource] {
        let import = "import the module that declares `route`, or declare it here";
        both(made, "route(\"/x\")", "PW0021", "route(\"/x\")", import);
    }
    let bind = "bind `route` before this use, declare it, or import it";
    both(&view, "route = \"/x\"", "PW0021", "route", bind);
    let bind = "bind `order` before this use, declare it, or import it";
    both(&resource, "order", "PW0021", "order", bind);
    // A view's line may be a text: `cache: {id}` is told as one.
    assert_eq!(codes(&view("cache: {id}")), ["PW5056"]);
    // A query reads its clauses before its first line alone. After it a line is code,
    // where the word is a name.
    for line in ["cache(private)", "cache = private", "cache: private"] {
        let help = "write `cache private`";
        assert_eq!(helped(&query(line)), [["PW0335", line, help]]);
    }
    let after = told(&query("let one = 1\n    cache(\"private\")"));
    assert_eq!(after, [["PW0021", "cache(\"private\")"]]);
    let after = told("module t\n\nfn f() -> () !{} {\n    route(\"/x\")\n    ()\n}\n");
    assert_eq!(after, [["PW0021", "route(\"/x\")"]]);
    // Above the brace too.
    let above = |clause: &str| format!("module t\n\npage P()\n    {clause}\n{{\n    {SHOWN}\n}}\n");
    for (line, help) in [
        ("cache: private", "write `cache private`"),
        ("cache = private", "write `cache private`"),
        ("privacy = Public", "write `privacy Public`"),
        ("privacy: \"Public\"", "write `privacy Public`"),
        ("cache", lacks),
        ("route", lacks),
    ] {
        assert_eq!(helped(&above(line)), [["PW0335", line, help]]);
    }
    let route = "write `route \"/x\"`";
    assert_eq!(
        helped(&above("route: \"/x\"")),
        [["PW0335", "route: \"/x\"", route]]
    );
    // One of no page's, or of no such word, is told by the rule it has.
    for line in ["key", "key: 1"] {
        assert_eq!(told(&above(line)), [["PW5105", line]]);
    }
    let none = "module t\n\nresource R() -> Int\n    release\n{\n    acquire { 1 }\n}\n";
    assert_eq!(told(none), [["PW0335", "release"]]);
    // A name that is something's is used as that, in each form.
    let called = |line: &str| {
        format!(
            "module t\n\nfn cache(n: Int) -> () !{{}} {{\n    ()\n}}\n\n{}",
            resource(line).trim_start_matches("module t\n\n")
        )
    };
    right(&called("cache(1)"));
    let other = "module o\n\nfn cache(n: Int) -> () !{} {\n    ()\n}\n".to_string();
    let here = resource("cache(1)").replace("module t\n", "module t\n\nimport o { cache }\n");
    let both = [("o.pw".to_string(), other), ("t.pw".to_string(), here)];
    assert!(check_sources(&both).iter().all(|(_, d)| d.is_empty()));
    right(&called("let one = 1\n    cache(1)"));
    right(&resource("let mut key = 1\n    key = 2"));
    assert_eq!(codes(&resource("let key = 1\n    key -1")).len(), 0);
    // And a block of a statement's own is one: `release(h) { .. }` is no call.
    let own = "resource widget {\n        scope component\n        acquire { 1 }\n        \
               release(h) { () }\n    }";
    let component =
        format!("module t\n\ncomponent C() {{\n    {own}\n    view {{ <p>a</p> }}\n}}\n");
    let said = codes(&component);
    assert!(!said.contains(&"PW0021".to_string()), "{said:?}");
}

/// **The whole line is the clause's**, and is told once: a value of more than one word,
/// or with a comma in it, and nothing in it as what it would be in a statement.
#[test]
fn a_line_written_another_way_is_told_once_at_the_whole_of_it() {
    let shell = "layout Shell {\n    view {\n        <main><slot /></main>\n    }\n}\n\n";
    let page = |line: &str| {
        let made = page_of_an_order("signal tab: String = \"a\"", line);
        made.replacen("page P(", &format!("{shell}page P("), 1)
    };
    let of = |line: &str| {
        let row = "type Row = Row { id: String, by: String, at: Int }";
        format!("module T\n\n{row}\n\ntable T {{\n    row Row\n    key id\n    {line}\n}}\n")
    };
    let of_a_table = |line: &str| {
        let all = helped(&of(line)).into_iter();
        // No source here holds the table.
        all.filter(|t| t[0] != "PW5201").collect::<Vec<_>>()
    };
    for (line, right) in [
        ("layout(Shell)", "layout Shell"),
        ("layout(\"Shell\")", "layout Shell"),
        ("layout = Shell", "layout Shell"),
        ("layout: Shell", "layout Shell"),
        ("placement: edge, browser", "placement edge, browser"),
        ("placement = edge, browser", "placement edge, browser"),
        ("placement(edge, browser)", "placement edge, browser"),
        (
            "not_found_on(\"Orders.Missing\")",
            "not_found_on Orders.Missing",
        ),
        (
            "redirect_on = Orders.Moved permanent",
            "redirect_on Orders.Moved permanent",
        ),
        (
            "redirect_on: Orders.Moved permanent",
            "redirect_on Orders.Moved permanent",
        ),
        (
            "fragment = tab \"/\" => \"a\"",
            "fragment tab \"/\" => \"a\"",
        ),
        ("privacy(\"Public\")", "privacy Public"),
        ("privacy = Public", "privacy Public"),
        ("cache =\u{20}\u{20}private", "cache private"),
    ] {
        let src = page(line);
        let help = format!("write `{right}`");
        assert_eq!(helped(&src), [["PW0335", line, &help]], "{src}");
    }
    for (line, right) in [
        ("order: at", "order at"),
        ("index = at", "index at"),
        ("private = by, at", "private by, at"),
        ("private: page", "private page"),
        ("refers: by to T", "refers by to T"),
    ] {
        let help = format!("write `{right}`");
        assert_eq!(of_a_table(line), [["PW0335", line, &help]], "{line}");
    }
    // It is read as the one it means: the table is owned, and its key is told so.
    let key = ["PW0368", "key id", "lead the key with `by`: `key by, id`"];
    let owned = ["PW0335", "owned = by by", "write `owned by by`"];
    assert_eq!(of_a_table("owned = by by"), [key, owned]);
    assert_eq!(of_a_table("owned by by")[0], key);
    // Two on a line are two, each its own.
    let two = "cache(private), placement(edge, browser)";
    assert_eq!(
        helped(&page(two)),
        [
            [
                "PW0335",
                "cache(private)",
                "write `cache private`, and no `,` after it"
            ],
            [
                "PW0335",
                "placement(edge, browser)",
                "write `placement edge, browser`"
            ]
        ]
    );
    let two = "cache: private; placement: edge, browser";
    assert_eq!(helped(&page(two)).len(), 2);
    // And a line ends at a `;`, whatever follows it.
    let one = "cache: private; let _other = 2";
    assert_eq!(
        helped(&page(one)),
        [["PW0335", "cache: private", "write `cache private`"]]
    );
    for (line, clause, write) in [
        (
            "cache(\"private\"); 2",
            "cache(\"private\")",
            "write `cache private`",
        ),
        (
            "cache => private; 2",
            "cache => private",
            "write `cache private`",
        ),
        // And what stands on it with nothing between is the value too.
        (
            "redirect_on => Orders.Moved permanent",
            "redirect_on => Orders.Moved permanent",
            "write `redirect_on Orders.Moved permanent`",
        ),
    ] {
        assert_eq!(helped(&page(line)), [["PW0335", clause, write]], "{line}");
    }
    // A value that is no one thing in parentheses is not what is in them.
    let line = "redirect_on(Orders.Moved), (Orders.Missing)";
    let has = "write a value the policy has";
    assert_eq!(helped(&page(line)), [["PW0335", line, has]]);
    let line = "placement(edge), (browser)";
    let has = "write a value the policy has";
    assert_eq!(helped(&page(line)), [["PW0335", line, has]]);
    let line = "route(\"/a\"), (\"/b\")";
    let src = format!("module t\n\npage P() {{\n    {line}\n    {SHOWN}\n}}\n");
    let text = "write its text after it, `route \"/..\"`";
    assert_eq!(helped(&src), [["PW0335", line, text]]);
    // What is no text where one goes is told what to write there, and no value over
    // lines makes a message over lines.
    for line in [
        "route(x)",
        "route(\"x\")",
        "route: {\n        path: \"/x\" }",
    ] {
        let src = format!("module t\n\npage P() {{\n    {line}\n    {SHOWN}\n}}\n");
        let help = "write its text after it, `route \"/..\"`";
        assert_eq!(helped(&src), [["PW0335", line, help]]);
        let all = check_sources(&[("t.pw".to_string(), src)]);
        assert!(!all[0].1[0].message.contains('\n'), "{:?}", all[0].1[0]);
    }
    // And a word that something has is a value's, whose line is two statements.
    let named = "let order = 1\n    order = 2 3";
    let src = format!("module t\n\ncomponent C() {{\n    {named}\n    view {{ <p>a</p> }}\n}}\n");
    assert!(codes(&src).contains(&"PW0030".to_string()), "{src}");
}

/// **The form a message says is the one that is meant**, in its words.
#[test]
fn what_is_said_of_a_line_written_another_way() {
    let page = |line: &str| format!("module t\n\npage P() {{\n    {line}\n    {SHOWN}\n}}\n");
    let held = |line: &str| {
        format!(
            "module t\n\nresource R(id: Int) -> Int {{\n    let one = 1\n    {line}\n    \
             acquire {{ 1 }}\n}}\n"
        )
    };
    let how = "a clause is its word, a space and its value";
    for (src, message) in [
        (page("cache(private)"), format!("`cache(private)`: {how}")),
        (page("cache = private"), format!("`cache = private`: {how}")),
        (page("cache: private"), format!("`cache: private`: {how}")),
        (
            page("cache: banana"),
            "`cache: banana`: `: banana` is not one of `shared` or `private`".to_string(),
        ),
        (page("cache"), "`cache`: it is given no value".to_string()),
        (
            held("release"),
            "`release`: `release` is a block of code, `release { .. }`".to_string(),
        ),
    ] {
        let all = check_sources(&[("t.pw".to_string(), src)]);
        let said: Vec<&str> = all[0].1.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(said, [message.as_str()]);
    }
}

/// **A label is no use of a name, and every other form is**: `route: "/x"` beside a
/// function `route` was told nothing, and gave the page no route. `load(id)` in a
/// subscription, which has no such clause, is a call of a function that is missing.
#[test]
fn a_label_names_nothing_and_a_call_does() {
    let beside = "module t\n\nfn route(n: Int) -> Int !{} { n }\n\n";
    let page = format!("{beside}page P() {{\n    route: \"/x\"\n    {SHOWN}\n}}\n");
    assert_eq!(told(&page), [["PW0335", "route: \"/x\""]]);
    let made = |line: &str| {
        format!("module t\n\nsubscription S(id: Int) -> Int {{\n    let one = 1\n    {line}\n}}\n")
    };
    assert_eq!(told(&made("load(id)")), [["PW0021", "load(id)"]]);
    assert_eq!(told(&made("order")), [["PW0021", "order"]]);
    assert_eq!(told(&made("order: 2")), [["PW5105", "order: 2"]]);
    assert_eq!(told(&made("cache - 1")), [["PW0021", "cache"]]);
    // One that a function's parameter names is the function's own.
    right(&made("let f = (key: Int) => key\n    f(id)"));
    let returned =
        |line: &str| format!("module t\n\nresource R() -> fn(Int) -> Int {{\n    {line}\n}}\n");
    assert_eq!(codes(&returned("key => key + 1")), Vec::<String>::new());
    assert_eq!(
        told(&returned("cache => private")),
        [["PW0335", "cache => private"]]
    );
    // A query's first line alone is a clause's only where another line follows it: the
    // last is its value.
    let query = |lines: &str| format!("module t\n\nquery Q(id: Int) -> Int {{\n    {lines}\n}}\n");
    for word in ["cache", "freshness"] {
        let lacks = "write its value after it, on its line";
        assert_eq!(
            helped(&query(&format!("{word}\n    id"))),
            [["PW0335", word, lacks]]
        );
        assert_eq!(told(&query(word)), [["PW0021", word]]);
    }
    assert_eq!(told(&query("order\n    id")), [["PW0021", "order"]]);
    // A function takes no clause, so a label in one is told what any code is.
    let labelled = "module t\n\nfn f() -> Int !{} {\n    placement: edge\n    1\n}\n";
    assert_eq!(told(labelled), [["PW0021", "edge"]]);
    // And a view's word alone is a text that is no markup, clause's word or not.
    for word in ["cache", "placement", "freshness"] {
        let src = format!("module t\n\nview V() {{\n    {word}\n    <p>a</p>\n}}\n");
        assert_eq!(told(&src), [["PW5056", word]]);
    }
    // No code takes a clause that is a block, on whichever line its block is, and it is
    // told whose it is (ADR-0480).
    for lines in [
        "release(1)\n    { 1 }",
        "if true { release(1) { 1 } } else { 2 }",
    ] {
        let src = format!("module t\n\nfn f() -> Int !{{}} {{\n    {lines}\n}}\n");
        let found = told(&src);
        assert_eq!(found.len(), 1, "{src}");
        assert_eq!(found[0][0], "PW5105", "{src}");
        assert!(found[0][1].starts_with("release(1)"), "{found:?}");
    }
}

/// **`private page` keeps a field named `page`**: a declaration's word declares
/// something only where a name follows it.
#[test]
fn a_private_field_may_be_named_as_a_declaration_is() {
    let table = |above: &str, within: &str| {
        let row = "type Row = Row { by: String, id: String, W: String, at: Int }";
        format!(
            "module T\n\nimport capability.{{ UserId }}\n\n{row}\n\ntable T{above} {{\n    row Row\n    key id\n    {within}\n}}\n"
        )
    };
    for word in [
        "page", "type", "source", "event", "view", "layout", "query", "user", "fn",
    ] {
        for line in [
            "private W",
            "private W, at",
            "private at, W",
            "private W; order at",
        ] {
            let src = table("", line).replace('W', word);
            let said = clauses(&src, "T");
            let kept = line.split(';').next().unwrap().replace('W', word);
            assert!(said.contains(&kept), "{said:?}\n{src}");
            assert_eq!(parse_tree(&src).errors, [], "{src}");
        }
        let above = format!("module T\n\ntable T\n    row Row\n    private {word}\n");
        for after in [
            "",
            "\nfn f() -> Int !{} { 1 }\n",
            "\nprivate fn f() -> Int !{} { 1 }\n",
        ] {
            let src = format!("{above}{after}");
            assert_eq!(
                clauses(&src, "T"),
                ["row Row".to_string(), format!("private {word}")]
            );
            assert_eq!(parse_tree(&src).errors, [], "{src}");
        }
    }
}

/// **What a clause's code names is told, and a call of nothing once**: `nowhere` of
/// `nowhere(1)` is the call's, and `missing`, in a function that is called where it
/// is written, is its own.
#[test]
fn a_name_in_a_function_called_where_it_is_written_is_told() {
    let resource = |acquired: &str| {
        format!("module t\n\nresource R() -> Int {{\n    acquire {{ {acquired} }}\n}}\n")
    };
    let said = told(&resource("((n: Int) => missing + n)(1)"));
    let missing = ["PW0021".to_string(), "missing".to_string()];
    assert!(said.contains(&missing), "{said:?}");
    assert_eq!(told(&resource("nowhere(1)")), [["PW0021", "nowhere(1)"]]);
}

/// **A clause's code may name what any code may**, on whatever line it stands:
/// `true`, a type's case, `return`, a secret and a task. Its own rule for names knew
/// none of them, so `acquire { if true { 1 } else { 2 } }` was refused before the
/// brace and first in it, and right after a line.
#[test]
fn a_clauses_code_names_what_any_code_may() {
    for code in [
        "true",
        "if false { 1 } else { 2 }",
        "let s = Off\n        1",
        "match On(1) {\n            On(n) => n,\n            Off => 0,\n        }",
        "return 1",
        "secrets.payments\n        1",
        "task.spawn(id) { 1 }\n        1",
        "task.spawn(scope = component) { 1 }\n        1",
    ] {
        for first in ["", "let one = 1\n    "] {
            let src = format!(
                "module t\n\ntype S =\n    | On(Int)\n    | Off\n\n\
                 resource R(id: Int) -> Int {{\n    {first}acquire {{\n        {code}\n    }}\n}}\n"
            );
            let found = codes(&src);
            assert!(!found.contains(&"PW0021".to_string()), "{found:?}\n{src}");
        }
    }
    let nothing = "module t\n\nresource R() -> Int {\n    acquire { Off }\n}\n";
    assert_eq!(told(nothing), [["PW0021", "Off"]]);
}

/// **And is told what any code is**, by its code and by what it underlines, as often
/// as in a function: a block that is a clause's was no part of its declaration's code
/// to a hundred rules, and names had a rule of its own there.
#[test]
fn a_clauses_code_is_told_what_any_code_is() {
    const ALSO: &str = "type M =\n    | Has(Int)\n    | Nope\n\n\
                        fn g(n: Int) -> Int !{} { n }\n\n";
    for (code, expected) in [
        // A name that is not bound yet, or no longer.
        ("let u = y\n let y = 1\n 1", "y"),
        ("if true { let x = 1 }\n x", "x"),
        ("let f = (a: Int) => a\n a", "a"),
        ("for q in [1] { q }\n q", "q"),
        ("nosuch(1)", "nosuch(1)"),
        ("nosuch.field", "nosuch"),
        // What is no value, and what holds no other.
        ("Int", "Int"),
        ("M", "M"),
        ("let z = 1\n z = 2\n z", "z"),
        ("id = 2\n 1", "id"),
        // What is given, and what is missed.
        ("g(1, 2)", "g(1, 2)"),
        (
            "match Has(1) { Has(n) => n }",
            "match Has(1) { Has(n) => n }",
        ),
        ("task.spawn(detached) { 1 }\n 1", "detached"),
        ("nosuch.call()", "nosuch"),
    ] {
        let of = |declared: String| told(&format!("module t\n\n{ALSO}{declared}"));
        let as_a_function = of(format!("fn f(id: Int) -> Int !{{}} {{\n {code}\n}}\n"));
        assert!(
            as_a_function.iter().any(|t| t[1] == expected),
            "{code}: {as_a_function:?}"
        );
        let clause = format!("acquire {{\n {code}\n}}");
        for declared in [
            format!("resource R(id: Int) -> Int {{\n{clause}\n}}\n"),
            format!("resource R(id: Int) -> Int {{\nlet one = 1\n{clause}\n}}\n"),
            format!(
                "resource R(id: Int) -> Int {{\nacquire {{ 1 }}\nrelease(h) {{\n {code}\n}}\n}}\n"
            ),
        ] {
            assert_eq!(of(declared.clone()), as_a_function, "{declared}");
        }
    }
}

/// **It sees what its declaration takes, and what its header binds**, and nothing
/// that the body binds: the body's `let` checked clean there, and named nothing.
#[test]
fn a_clauses_code_sees_no_let_of_the_body() {
    let src = "module t\n\nresource R(id: Int) -> Int {\n    let y = x\n    let x = 1\n    acquire { x }\n    \
               release(h) { h; id; x; k }\n}\n";
    let found: Vec<_> = check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, found)| found)
        .map(|d| {
            (
                src[d.primary_span].to_string(),
                d.repairs[0].description.clone(),
            )
        })
        .collect();
    let within = "bind `x` inside the clause".to_string();
    let before = |name: &str| format!("bind `{name}` before this use, declare it, or import it");
    assert_eq!(
        found,
        [
            // In the body, before its `let`.
            ("x".to_string(), before("x")),
            ("x".to_string(), within.clone()),
            ("x".to_string(), within),
            ("k".to_string(), before("k")),
        ]
    );
}

/// **A line that goes on after a clause's block is two on one line** (PW0030), and
/// one that has an error of its own is told that.
#[test]
fn a_statement_beside_a_clause_is_told_to_be_separated() {
    let resource =
        |line: &str| format!("module t\n\nresource R() -> Int {{\n    let x = 1\n    {line}\n}}\n");
    let said = codes(&resource("acquire { 1 } let y = 2"));
    assert_eq!(said, ["PW0030"]);
    right(&resource("acquire { 1 }; let y = 2"));
    let said = codes(&resource("acquire { x + } let y = 2"));
    assert_eq!(said, ["PW0009"]);
}

/// **`private` before a declaration's word is its visibility**, in a block as above
/// one: `private fn f()` in a component was a table's clause `private fn f() ..`.
#[test]
fn private_before_a_declaration_is_no_clause() {
    let component = |line: &str| {
        format!(
            "module t\n\ncomponent P() {{\n    {line}fn f() -> Int !{{}} {{ 1 }}\n    \
             view {{ <p>{{f()}}</p> }}\n}}\n"
        )
    };
    right(&component(""));
    assert_eq!(told(&component("private ")), [["PW0021", "private"]]);
    let after = component("signal n: Int = 0\n    private ");
    assert_eq!(told(&after), [["PW0021", "private"]]);
}

/// **A clause written twice is told to be written once.** Its name is the
/// language's, so there is no other to give the second.
#[test]
fn a_clause_written_twice_has_no_other_name_to_take() {
    let page = |lines: &str| format!("module t\n\npage P() {{\n    {lines}\n    {SHOWN}\n}}\n");
    let two = page("cache private\n    signal n: Int = 0\n    cache shared");
    assert_eq!(helped(&two), [["PW0028", "cache shared", "write it once"]]);
}

/// **What a block's first line is, where its word is no clause's**: a value that
/// the line goes on with. `n; n` and `n as Int` were an unknown policy `n`.
#[test]
fn a_value_first_in_a_query_is_no_unknown_policy() {
    let query = |line: &str| format!("module t\n\nquery Q(n: Int) -> Int {{\n    {line}\n}}\n");
    right(&query("n; n"));
    right(&query("n as Int"));
    assert_eq!(codes(&query("n private\n    n")), ["PW0005"]);
}

/// **A clause in a block of its own is that block's**, and not the
/// declaration's: a `resource` statement's, in a component.
#[test]
fn a_clause_in_a_block_of_its_own_is_that_blocks() {
    let src = "module t\n\nfn g() -> () !{} {\n    todo\n}\n\ncomponent C() {\n    \
               let x = 1\n    placement browser\n    resource widget {\n        scope component\n        \
               acquire { g() }\n        release(h) { g() }\n    }\n    view { <p>{x}</p> }\n}\n";
    right(src);
    assert_eq!(clauses(src, "C"), ["placement browser"]);
    let banana = src.replace("scope component", "scope banana");
    assert_eq!(told(&banana), [["PW0335", "scope banana"]]);
    // Of its own block, the component's, it is refused as at the head.
    let own = src.replace(
        "placement browser",
        "placement browser\n    scope component",
    );
    assert_eq!(told(&own), [["PW5105", "scope component"]]);
}

/// **A page formatted keeps every clause and comment**, and formatted again is
/// the same.
#[test]
fn a_page_with_clauses_after_lines_is_formatted_once() {
    use pw_syntax::fmt::{format_source, meaning_kept};
    let src = "module t\n\npage P() {\n  route   \"/x\"\n  // Its cache.\n  cache private\n\n  \
               signal n:Int=0\n  // Where a reader who asks for nothing goes.\n  \
               not_found_on   Orders.Missing // 404\n  // And who moved.\n  redirect_on Orders.Moved permanent\n\n  \
               let m=n+1\n  fragment n \"/\"=>\"all\",\n  \"/active\" => \"active\"\n  view { <p>a</p> }\n  \
               placement origin; partition private\n}\n";
    let once = format_source(src);
    assert_eq!(meaning_kept(src, &once), Ok(()), "{once}");
    assert_eq!(format_source(&once), once);
    assert_eq!(clauses(&once, "P").len(), 7, "{once}");
    for comment in ["Its cache.", "goes.", "404", "who moved."] {
        assert_eq!(once.matches(comment).count(), 1, "{once}");
    }
}

/// **A clause's word ends where no name goes on** (the third review's first finding).
/// After a line, `route"/x"` was a clause whose word was `route"/x"`, read by nothing:
/// the page had no route, and nobody was told.
#[test]
fn a_clauses_word_needs_no_space_after_it() {
    let page = |line: &str| {
        format!("module t\n\n{SHELL}page P() {{\n    let one = 1\n    {line}\n    {SHOWN}\n}}\n")
    };
    let wrong = "write a value the policy has";
    right(&page("route\"/x\""));
    assert_eq!(clauses(&page("route\"/x\""), "P"), ["route \"/x\""]);
    for (line, code, help) in [
        ("cache\"private\"", "PW0335", wrong),
        ("cache[private]", "PW0335", wrong),
        (
            "layout[Shell]",
            "PW0352",
            "name a `layout` this module declares or imports",
        ),
        (
            "requires!Admin(1)",
            "PW0335",
            "move it to the command or the query it guards",
        ),
    ] {
        assert_eq!(helped(&page(line)), [[code, line, help]], "{line}");
    }
    let held = "module t\n\nresource R(id: Int) -> Int {\n    let one = 1\n    key[id]\n    acquire { 1 }\n}\n";
    assert_eq!(helped(held), [["PW0335", "key[id]", wrong]]);
}

/// **A line that is written another way is read as the one it means**, so nothing that
/// needs it is told too. `key: id` made a table with no key, and each query of it was
/// told so; `cache = private` a page served to everyone.
#[test]
fn what_needs_a_clause_written_another_way_is_not_told() {
    let predicate = |line: &str| {
        format!("module t\n\npredicate May(id: Int) {{\n    {line}\n    id == 1\n}}\n")
    };
    let command = |line: &str| {
        format!(
            "module t\n\npredicate May(id: Int)\n    says \"No.\"\n\npublic command c(id: Int) -> Int {{\n    {line}\n    idempotent_by Int\n    1\n}}\n"
        )
    };
    let page = |line: &str| {
        format!(
            "module t\n\npredicate In\n    says \"No.\"\n\npage P() {{\n    {line}\n    view {{\n        <title>a</title>\n        {{#if In}}<p>a</p>{{/if}}\n    }}\n}}\n"
        )
    };
    let table = |line: &str| {
        let row = "type Row = Row { id: Int, at: Int }";
        format!("module T\n\n{row}\n\ntable T {{\n    {line}\n    key at, id\n}}\n")
    };
    let key = |line: &str| table("row Row").replace("key at, id", line);
    for (made, right) in [
        (&predicate as &dyn Fn(&str) -> String, "says \"No.\""),
        (&command, "requires May(id)"),
        (&page, "cache private"),
        (&table, "row Row"),
        (&key, "key at, id"),
    ] {
        let as_it_is = codes(&made(right));
        let (word, value) = right.split_once(' ').expect("a value");
        for line in [
            format!("{word}: {value}"),
            format!("{word} = {value}"),
            format!("{word}({value})"),
        ] {
            let src = made(&line);
            let mut all = helped(&src);
            all.retain(|t| !as_it_is.contains(&t[0]));
            let help = format!("write `{right}`");
            assert_eq!(all, [["PW0335", &line, &help]], "{src}");
        }
    }
}

/// **A right clause below one that is written another way is right.** In a query, whose
/// clauses are before its first line, the wrong one was a line, and each clause below it
/// was told as names.
#[test]
fn a_right_clause_below_a_wrong_one_is_not_told() {
    let query = |lines: &str| {
        format!(
            "module t\n\nquery Q(id: Int) -> Int {{\n    {lines}\n    key id\n    freshness 30.seconds\n    id\n}}\n"
        )
    };
    for line in ["cache: private", "cache = private", "cache(private)"] {
        let help = "write `cache private`";
        assert_eq!(helped(&query(line)), [["PW0335", line, help]]);
        // Two wrong ones are two.
        let two = query(&format!("{line}\n    timeout: 1.seconds"));
        let timeout = ["PW0335", "timeout: 1.seconds", "write `timeout 1.seconds`"];
        assert_eq!(helped(&two), [["PW0335", line, help], timeout]);
    }
    // Under a line of its own it is code still.
    let code = told(&query("let one = 1"));
    assert!(
        code.iter().any(|t| t[0] == "PW0021" && t[1] == "freshness"),
        "{code:?}"
    );
}

/// **What is said to write is taken.** A block has no value, a text is one text, and a
/// value that the clause may not have is not said to be written.
#[test]
fn a_help_says_what_the_clause_takes() {
    let page =
        |line: &str| format!("module t\n\n{SHELL}page P() {{\n    {line}\n    {SHOWN}\n}}\n");
    let resource =
        |line: &str| format!("module t\n\nresource R(id: Int) -> Int {{\n    {line}\n}}\n");
    let has = "write a value the policy has";
    let text = "write its text after it, `route \"/..\"`";
    for (line, help) in [
        ("route = \"/a\" + \"/b\"", text),
        ("route: \"a\"", text),
        ("privacy = \"A\", \"B\"", has),
        ("layout(\"main\")", has),
        ("not_found_on(\"x\")", has),
        ("redirect_on: \"/login\"", has),
        ("fragment: \"x\"", has),
    ] {
        assert_eq!(helped(&page(line)), [["PW0335", line, help]], "{line}");
    }
    for line in [
        "acquire: { let a = 1; a + id }",
        "acquire: () => { 1 }",
        "acquire = () => { 1 }",
        "acquire = { 1 }",
    ] {
        assert_eq!(
            helped(&resource(line)),
            [["PW0335", line, "write `acquire { .. }`"]]
        );
    }
    for line in [
        "release: (h) => { h }",
        "release = (h) => h",
        "release: (h) { h }",
    ] {
        let src = resource(&format!("acquire {{ 1 }}\n    {line}"));
        assert_eq!(
            helped(&src),
            [["PW0335", line, "write `release(held) { .. }`"]]
        );
    }
    // A `,` that another language ends a setting with goes too.
    let route = "write `route \"/x\"`";
    let commas = helped(&page("cache: private, route: \"/x\""));
    let cache = "write `cache private`, and no `,` after it";
    assert_eq!(
        commas,
        [
            ["PW0335", "cache: private", cache],
            ["PW0335", "route: \"/x\"", route]
        ]
    );
    let and = format!("{route}, and no `,` after it");
    assert_eq!(
        helped(&page("route: \"/x\",")),
        [["PW0335", "route: \"/x\"", and.as_str()]]
    );
    for line in ["cache: private", "cache(private)"] {
        let bound = helped(&page(&format!("{line}, let x = nowhere")));
        assert_eq!(bound[0], ["PW0335", line, cache]);
        assert_eq!(bound[1][..2], ["PW0021", "nowhere"]);
    }
}

/// **`timeout(3.seconds)` above the body's `{` is no block's header.** Its value was read
/// as a list of parameters and the query's body as its block, and every declaration that
/// named the query was told that nothing has its name.
#[test]
fn a_setting_in_parentheses_above_the_body_takes_no_body() {
    let query = |line: &str| {
        format!(
            "module t\n\nquery Q(id: Int) -> Int\n    cache private\n    {line}\n{{\n    id\n}}\n\nfn f(n: Int) -> Int !{{}} {{ n }}\n"
        )
    };
    for (line, right) in [
        ("timeout(3.seconds)", "timeout 3.seconds"),
        ("key(id)", "key id"),
    ] {
        let help = format!("write `{right}`");
        assert_eq!(helped(&query(line)), [["PW0335", line, &help]], "{line}");
    }
    // A clause that is a block has its own there, as before.
    let held = "module t\n\nresource R() -> Int\n    release(h) { h }\n{\n    acquire { 1 }\n}\n";
    right(held);
}

/// **A block of a statement's own tells its clauses**: `subtree independent {
/// intrinsic_height: 24.px }` was read by nothing, and `resource map { scope = component }`
/// was told that nothing is named `scope`.
#[test]
fn a_statements_own_block_tells_a_clause_written_another_way() {
    let in_a_subtree = |line: &str| {
        format!(
            "module t\n\ncomponent C() {{\n    subtree independent {{\n        {line}\n    }}\n    view {{\n        <p>a</p>\n    }}\n}}\n"
        )
    };
    right(&in_a_subtree("intrinsic_height 24.px"));
    for line in [
        "intrinsic_height: 24.px",
        "intrinsic_height = 24.px",
        "intrinsic_height(24.px)",
    ] {
        let help = "write `intrinsic_height 24.px`";
        assert_eq!(helped(&in_a_subtree(line)), [["PW0335", line, help]]);
    }
    let in_a_resource = |line: &str| {
        format!(
            "module t\n\ncomponent C() {{\n    let one = 1\n    resource made {{\n        {line}\n        acquire {{ 1 }}\n        release(held) {{ held }}\n    }}\n    view {{\n        <p>{{one}}</p>\n    }}\n}}\n"
        )
    };
    // The value of one that is right is a clause's word too, and no clause.
    let kept = told(&in_a_resource("scope component\n        cache private"));
    assert_eq!(kept, [["PW5105", "cache private"]]);
    // Whatever the statement itself is named.
    for name in ["cache", "scope", "private"] {
        let called =
            in_a_resource("scope component").replace("resource made", &format!("resource {name}"));
        assert_eq!(
            codes(&called),
            codes(&in_a_resource("scope component")),
            "{name}"
        );
        if name == "cache" {
            // Which this statement does not read: it is the resource, as below.
            continue;
        }
        let called = called.replace(
            "scope component\n",
            "scope component\n        cache private\n",
        );
        assert_eq!(told(&called), kept, "{name}");
    }
    // A label names nothing, so what has its word changes nothing.
    let label = in_a_resource("scope: component").replace("let one = 1", "let scope = 1");
    let label = helped(&label.replace("{one}", "{scope}"));
    let written = ["PW0335", "scope: component", "write `scope component`"].map(String::from);
    assert!(label.contains(&written), "{label:?}");
    // Below another statement too, whose block is over.
    let below = |name: &str| {
        let line =
            "acquire {\n            frame { 1 }\n            1\n        }\n        scope component";
        let src = in_a_resource(line).replace("        acquire { 1 }\n", "");
        codes(&src.replace("resource made", &format!("resource {name}")))
    };
    assert_eq!(below("scope"), below("made"));
    // A name that is no clause of the statement's is a name: `order 2` is two
    // statements, and may be an `order = 2` that lost its `=`.
    for (block, name) in [
        ("frame", "order"),
        ("frame", "scope"),
        ("measure", "index"),
        ("subtree independent", "scope"),
        ("resource w", "order"),
        ("resource w", "acquire"),
        ("resource w", "release"),
    ] {
        let src = format!(
            "module t\n\ncomponent C() {{\n    let mut {name} = 1\n    {block} {{\n        {name} 2\n    }}\n    view {{\n        <p>a</p>\n    }}\n}}\n"
        );
        assert!(
            codes(&src).contains(&"PW0030".to_string()),
            "{src}{:?}",
            codes(&src)
        );
    }
    // Nor is the word beside it a clause, and it is told as the name it is.
    let beside = in_a_resource("cache private").replace("resource made", "resource cache");
    let mut beside = codes(&beside);
    beside.sort_unstable();
    assert_eq!(beside, ["PW0021", "PW0030"]);
    let ended = told(&in_a_resource("scope component; order: 1"));
    // Which a `resource` does not read, however it is written (ADR-0480).
    let order = ["PW5105", "order: 1"].map(String::from);
    assert!(ended.contains(&order), "{ended:?}");
    let as_it_is = codes(&in_a_resource("scope component"));
    for line in ["scope: component", "scope = component", "scope(component)"] {
        let mut all = helped(&in_a_resource(line));
        all.retain(|t| !as_it_is.contains(&t[0]));
        assert_eq!(all, [["PW0335", line, "write `scope component`"]]);
    }
    // A `let` of the block's own is a name in the lines after it, whatever its word.
    for name in ["key", "order", "load", "version", "scope"] {
        let its_own = |name: &str| {
            let line = format!("acquire {{ 1 }}\n        let {name} = 1\n        {name}");
            let set = format!("let mut {name} = 1\n            {name} = 2\n            {name}");
            let src = in_a_resource(&line)
                .replace("        acquire { 1 }\n        acquire", "        acquire");
            let framed = format!("frame {{\n            {set}\n        }}");
            (codes(&src), codes(&in_a_resource(&framed)))
        };
        assert_eq!(its_own(name), its_own("other"), "{name}");
    }
    // An animation's labels are what it moves, `order` too, which has its own rule.
    let animated = "module t\n\ncomponent C() {\n    animate pulse {\n        order: 1 -> 2\n    }\n    view {\n        <p>a</p>\n    }\n}\n";
    assert_eq!(codes(animated), ["PW0401"]);
}

/// **Code in a clause is read with no braces around the clauses**, as it is with them: the
/// block is what implements the declaration.
#[test]
fn a_block_with_no_braces_around_it_is_read_as_code() {
    let codes_of = |head: &str, block: &str| {
        let types = "type T =\n    | A\n    | B\n";
        let bare = format!("module t\n\n{types}\n{head}\n    {block}\n");
        let braced = format!("module t\n\n{types}\n{head} {{\n    {block}\n}}\n");
        assert_eq!(codes(&bare), codes(&braced), "{bare}");
        codes(&bare)
    };
    for (head, word) in [
        ("paint P(x: T)", "draw(ctx)"),
        ("resource R(x: T) -> Int", "release(h)"),
    ] {
        for (code, told) in [
            ("match x { A => 1 }", "PW0305"),
            ("let z = 1; z = 2", "PW0611"),
            ("nowhere(2)", "PW0021"),
        ] {
            assert_eq!(
                codes_of(head, &format!("{word} {{ {code} }}")),
                [told],
                "{head}"
            );
        }
    }
}

/// **A page is served where its miswritten `route` says**, to what is told of links, and
/// a list goes on over lines as one that is written right does.
#[test]
fn a_clause_written_another_way_is_read_as_the_one_it_means() {
    let pages = |line: &str, head: &str| {
        let link = "view {\n        <title>b</title>\n        <a href=\"/x\">a</a>\n    }";
        format!(
            "module t\n\n{SHELL}page P(){head} {{\n    let one = 1\n    {line}\n    {SHOWN}\n}}\n\n\
             page Q() {{\n    route \"/y\"\n    {link}\n}}\n"
        )
    };
    let missing = codes(&pages("", ""));
    assert!(missing.contains(&"PW5009".to_string()), "{missing:?}");
    for line in ["route: \"/x\"", "route = \"/x\""] {
        let help = "write `route \"/x\"`";
        assert_eq!(helped(&pages(line, "")), [["PW0335", line, help]]);
    }
    // Above the brace too, where nothing but a clause is, and in quotes.
    for line in ["layout: Shell", "layout = \"Shell\"", "layout(Shell)"] {
        let src = pages("route \"/x\"", &format!("\n    {line}\n"));
        assert_eq!(
            helped(&src),
            [["PW0335", line, "write `layout Shell`"]],
            "{src}"
        );
    }
    let asks = |line: &str| {
        format!(
            "module t\n\npredicate In\n    says \"No.\"\n\npage P() {{\n    {line}\n    view {{\n        \
             <title>a</title>\n        {{#if In}}<p>a</p>{{/if}}\n    }}\n}}\n"
        )
    };
    let help = "write `cache private`";
    let quoted = "cache: \"private\"";
    assert_eq!(helped(&asks(quoted)), [["PW0335", quoted, help]]);
    // A list that a `,` goes on over a line is one.
    let events = "opaque type Id = Int\n\nevent Made(id: Id)\n\nevent Gone(id: Id)\n\n";
    let command = |line: &str| {
        format!("module t\n\n{events}private command c(id: Id) -> Int {{\n    {line}\n    1\n}}\n")
    };
    let as_it_is = codes(&command("emits Made(id),\n        Gone(id)"));
    let list = "emits: Made(id),\n        Gone(id)";
    let mut all = helped(&command(list));
    all.retain(|t| !as_it_is.contains(&t[0]));
    assert_eq!(all, [["PW0335", list, "write `emits Made(id), Gone(id)`"]]);
    // An answer is no part of it: `Ok(1)` is the command's last line. To write
    // `emits Made(id), Ok(1)`, as it was told to, is refused (PW5100).
    for answer in ["Ok(1)", "Err(1)", "Some(1)", "None"] {
        let last = format!("emits: Made(id),\n    {answer}\n");
        let mut all = helped(&command(&last));
        all.retain(|t| t[0] == "PW0335");
        let help = "write `emits Made(id)`, and no `,` after it";
        assert_eq!(all, [["PW0335", "emits: Made(id)", help]], "{answer}");
        let mut on_one = helped(&command(&format!("emits: Made(id), {answer}\n")));
        on_one.retain(|t| t[0] == "PW0335");
        assert_eq!(on_one, all, "{answer}");
    }
}
