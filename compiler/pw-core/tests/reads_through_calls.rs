//! **What a declaration reads, it reads through what it calls** (ADR-0118).
//!
//! The privacy rules read what a body reads one call deep. Until 2026-09-26 a
//! public query that read the session, whether itself, through a helper or
//! through another query, made one reader's value that each rule took for a
//! public one: a shared fragment of it (PW5101), a shared cache of it
//! (PW5004), a shared page reading it (PW5001) and the page's contract each
//! passed. Each test states the defect in each shape, with controls.
//!
//! **And through the views it uses** (ADR-0474). Until 2026-12-28 a page that
//! showed a reader's query inside `<Panel />` was public to every one of
//! these rules, and refused with the same markup written in it.

use pw_core::check::check_sources;
use pw_core::contract::contracts;
use pw_core::hir::Hir;
use pw_core::lower::lower_file;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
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

fn reported(src: &str) -> Vec<String> {
    check_sources(&sources(src))
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
        .collect()
}

/// Where `component`'s contract lets it run.
fn allowed(src: &str, component: &str) -> Vec<String> {
    let program = sources(src);
    let hirs: Vec<Hir> = program
        .iter()
        .map(|(_, s)| lower_file(s, &pw_syntax::parse_tree(s).green))
        .collect();
    let refs: Vec<&Hir> = hirs.iter().collect();
    let ws = Workspace::build(&refs);
    let sigs = Signatures::build(&ws, &refs);
    contracts(&refs, &sigs, &ws)
        .into_iter()
        .find(|c| c.component_id == component)
        .expect("the component's contract")
        .allowed_placements
}

const IMPORTS: &str = "module t\n\nimport Carts\nimport Resources\n\
     import context.{ current_session, current_user }\n\
     import domain.{ Cart, CartError, StoreId, MenuItem, StoreError }\n\
     import capability.{ Session, SessionId, User, UserId }\n\n";

/// A public, uncached query `name` returning `ty`, whose body is `body`.
fn query(name: &str, params: &str, ty: &str, body: &str) -> String {
    format!(
        "public query {name}({params}) -> {ty}\n    freshness      0.seconds\n    \
         consistency    snapshot\n{{\n    {body}\n}}\n\n"
    )
}

/// A fragment at the edge in `partition`, depending on `on`.
fn fragment(name: &str, params: &str, partition: &str, on: &str) -> String {
    format!(
        "materialize {name}({params}) {{\n    placement      edge\n    \
         partition      {partition}\n    depends_on     {on}\n    \
         regenerate     on_invalidation\n    stampede       single_flight\n    \
         fallback       last_known_good\n}}\n"
    )
}

const CART: &str = "Result<Cart, CartError>";

/// The helper a query reads the session through.
const HELPER: &str = "fn mine() -> Result<Cart, CartError> !{ session.read, database.read<Carts> } \
                      {\n    Carts.current(current_session())\n}\n\n";

#[test]
fn a_shared_fragment_is_as_private_as_what_its_dependency_reads() {
    let shared = "materialized into a shared entry and depends on";
    for (shape, program, expected) in [
        (
            "reading the session",
            format!(
                "{IMPORTS}{}{}",
                query("Mine", "", CART, "Carts.current(current_session())"),
                fragment("Strip", "", "public", "Mine()")
            ),
            format!("PW5101 `Strip` is {shared} `Mine`, which reads Session<SessionId>"),
        ),
        (
            "through a helper",
            format!(
                "{IMPORTS}{HELPER}{}{}",
                query("Mine", "", CART, "mine()"),
                fragment("Strip", "", "public", "Mine()")
            ),
            format!("PW5101 `Strip` is {shared} `Mine`, which reads Session<SessionId>"),
        ),
        (
            "through another query",
            format!(
                "{IMPORTS}{}{}{}",
                query("Mine", "", CART, "Carts.current(current_session())"),
                query("Relay", "", CART, "Mine()"),
                fragment("Strip", "", "public", "Relay()")
            ),
            format!("PW5101 `Strip` is {shared} `Relay`, which reads Session<SessionId>"),
        ),
        (
            "relaying a session query",
            format!(
                "{IMPORTS}{}{}",
                query(
                    "Relay",
                    "session: Session<SessionId>",
                    CART,
                    "Resources.Cart(session)"
                ),
                fragment(
                    "Strip",
                    "session: Session<SessionId>",
                    "public",
                    "Relay(session)"
                )
            ),
            format!("PW5101 `Strip` is {shared} `Relay`, which reads Session<SessionId>"),
        ),
        (
            "reading the user",
            format!(
                "{IMPORTS}{}{}",
                query("Me", "", "User<UserId>", "current_user()"),
                fragment("Strip", "", "public", "Me()")
            ),
            format!("PW5101 `Strip` is {shared} `Me`, which reads User<UserId>"),
        ),
    ] {
        assert_eq!(reported(&program), [expected], "{shape}");
    }

    // The controls: the same fragment kept private, and a public query
    // relaying the public menu.
    let found = reported(&format!(
        "{IMPORTS}{HELPER}{}{}",
        query("Mine", "", CART, "mine()"),
        fragment("Strip", "", "private", "Mine()")
    ));
    assert!(found.is_empty(), "{found:#?}");
    let found = reported(&format!(
        "{IMPORTS}{}{}",
        query(
            "Relay",
            "id: StoreId",
            "Result<List<MenuItem>, StoreError>",
            "Resources.Menu(id)"
        ),
        fragment("Strip", "id: StoreId", "public", "Relay(id)")
    ));
    assert!(found.is_empty(), "{found:#?}");
    // And a query that signs with a key and returns what it fetched: a public
    // value (ADR-0085), which a shared fragment may hold. A secret in a
    // fragment is not this rule's question.
    let found = reported(
        "module t\n\nimport secrets\nimport capability.{ Secret, Payments }\n\n\
         fn rates(key: Secret<Payments>) -> Int !{} { todo }\n\n\
         public query Rates() -> Int\n    freshness      0.seconds\n    \
         consistency    snapshot\n{\n    rates(secrets.payments())\n}\n\n\
         materialize Strip() {\n    placement      edge\n    partition      public\n    \
         depends_on     Rates()\n    regenerate     on_invalidation\n    \
         stampede       single_flight\n    fallback       last_known_good\n}\n",
    );
    assert!(found.is_empty(), "{found:#?}");
}

/// `query`, with a shared cache keyed by nothing.
fn shared_query(body: &str) -> String {
    format!(
        "public query Mine() -> {CART}\n    freshness      0.seconds\n    \
         consistency    snapshot\n    cache          shared\n{{\n    {body}\n}}\n"
    )
}

#[test]
fn a_shared_cache_reads_through_a_helper() {
    // PW5001's since ADR-0128: a session's value is refused a shared cache
    // whatever its key, where PW5004 asked for the session in the key.
    let expected = ["PW5001 `Mine` is Session<SessionId> and declares a shared cache"];
    assert_eq!(
        reported(&format!(
            "{IMPORTS}{}",
            shared_query("Carts.current(current_session())")
        )),
        expected,
        "reading the session"
    );
    assert_eq!(
        reported(&format!("{IMPORTS}{HELPER}{}", shared_query("mine()"))),
        expected,
        "through a helper"
    );
    // The control: the helper's cart, cached per reader.
    let found = reported(&format!(
        "{IMPORTS}{HELPER}{}",
        shared_query("mine()").replace("cache          shared", "cache          private")
    ));
    assert!(found.is_empty(), "{found:#?}");
}

/// A page cached `cache`, reading `query Relay()`.
fn page(cache: &str) -> String {
    format!(
        "page ShopPage(id: StoreId) {{\n    cache {cache}\n\n    \
         let basket = query Relay()\n\n    view {{ <main /> }}\n}}\n"
    )
}

#[test]
fn a_shared_page_reads_through_a_public_query() {
    // Relaying a session query: PW5001's, as reading the session query is.
    assert_eq!(
        reported(&format!(
            "{IMPORTS}{}{}",
            query("Relay", "", CART, "Resources.Cart(current_session())"),
            page("shared")
        )),
        ["PW5001 `ShopPage` is Session<SessionId> and declares a shared cache"],
    );
    // Reading the session: PW5001's too since ADR-0128, where it was PW5004
    // asking for the session in the key.
    assert_eq!(
        reported(&format!(
            "{IMPORTS}{}{}",
            query("Relay", "", CART, "Carts.current(current_session())"),
            page("shared")
        )),
        ["PW5001 `ShopPage` is Session<SessionId> and declares a shared cache"],
    );
    // The controls: the same page, cached per reader; and a shared page whose
    // handler calls a command that reads the session. A call to a command is
    // a request, and what the command reads is its own (ADR-0113).
    let found = reported(&format!(
        "{IMPORTS}{}{}",
        query("Relay", "", CART, "Resources.Cart(current_session())"),
        page("private")
    ));
    assert!(found.is_empty(), "{found:#?}");
    let found = reported(
        "module t\n\nimport Carts\nimport Resources.{ Menu }\n\
         import context.{ current_session }\n\
         import domain.{ StoreId, MenuItemId, PositiveInt, InteractionId, Cart, CartError }\n\n\
         command add_to_cart(item: MenuItemId, quantity: PositiveInt) -> Result<Cart, CartError>\n    \
         requires      SignedIn\n    idempotent_by InteractionId\n{\n    \
         Carts.add(current_session(), item, quantity)\n}\n\n\
         page ShopPage(id: StoreId) {\n    placement origin\n    cache shared\n\n    \
         let menu = query Menu(id)\n\n    view {\n        <ul>\n            \
         {#each menu as item (item.id)}\n                <li>\n                    \
         <button type=\"button\" on:press|refusable={resumable(captures = { item }) => \
         { let _added = add_to_cart(item.id, PositiveInt(1)) }}>Add</button>\n                </li>\n            \
         {/each}\n        </ul>\n    }\n}\n",
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_session_its_keyword_alone_declares_is_read_through_a_relay() {
    // ADR-0282: a query whose session is in its keyword and nowhere in its
    // types. Only a read's declared label reaches it: since what a value
    // holds joins its parameters' and results' labels too, a session typed
    // in a parameter would be seen without that join.
    assert_eq!(
        reported(&format!(
            "{IMPORTS}session query Mine() -> Int\n    freshness      0.seconds\n    \
             consistency    snapshot\n{{\n    0\n}}\n\n{}{}",
            query("Relay", "", "Int", "query Mine()"),
            page("shared")
        )),
        ["PW5001 `ShopPage` is Session<SessionId> and declares a shared cache"],
    );
}

#[test]
fn a_contract_is_as_private_as_what_its_component_reads() {
    // The contract's placement reads the label the checker does. A page
    // reading the session's cart through a public query may not be built
    // before a request; its contract allowed `build` until 2026-09-26.
    let placements = |relayed: &str| {
        allowed(
            &format!(
                "{IMPORTS}{}{}",
                query("Relay", "", CART, relayed),
                page("private")
            ),
            "t.ShopPage~ui",
        )
    };
    assert_eq!(
        placements("Resources.Cart(current_session())"),
        ["browser", "edge", "origin"]
    );
    // The control: a public query relaying nothing of a reader's.
    assert_eq!(placements("todo"), ["build", "browser", "edge", "origin"]);
}

/// A query of `kind` that streams, so a view may show it in a `<stream>`.
fn streamed(kind: &str, name: &str, params: &str) -> String {
    format!(
        "{kind} query {name}({params}) -> String\n    freshness   0.seconds\n    \
         consistency snapshot\n    delivery    streamed\n    timeout     2.seconds\n\
         {{\n    \"x\"\n}}\n\n"
    )
}

/// Markup that shows `call`.
fn shows(call: &str) -> String {
    format!(
        "<stream query={{{call}}}><placeholder>w</placeholder>\
         <ready as={{x}}>{{x}}</ready><failed>f</failed></stream>"
    )
}

/// A page with `clauses` over `markup`, after `declared`.
fn showing(declared: &str, clauses: &str, markup: &str) -> String {
    // A public query that reads the session in its body: a reader's value that no
    // keyword and no type of its own says.
    let kept = "fn kept(session: Session<SessionId>) -> String !{} { \"x\" }\n\n";
    let relayed = streamed("public", "Relayed", "").replace("\"x\"", "kept(current_session())");
    format!(
        "{IMPORTS}{kept}{relayed}{}{}{}{declared}page Home() {{\n    route \"/home\"\n    \
         {clauses}\n\n    view {{ <title>Home</title><main>{markup}</main> }}\n}}\n",
        streamed("user", "Mine", ""),
        streamed("session", "Visit", ""),
        streamed("public", "News", ""),
    )
}

/// Each way a page shows `call`'s value: its own markup, a view's, a view's
/// in a view, its layout's, and a view's in its layout; each as what it
/// declares, its clauses and its markup.
fn each_way(call: &str) -> Vec<(&'static str, String, &'static str, String)> {
    ways_to_hold(&shows(call))
}

/// Each way a page's document holds `held`, as [`each_way`] gives them.
fn ways_to_hold(held: &str) -> Vec<(&'static str, String, &'static str, String)> {
    let view = format!("view Panel() {{\n    <section>{held}</section>\n}}\n\n");
    let layout =
        |nav: &str| format!("layout Shell() {{\n    view {{ <nav>{nav}</nav><slot /> }}\n}}\n\n");
    vec![
        ("its own markup", String::new(), "", held.to_string()),
        ("a view", view.clone(), "", "<Panel />".to_string()),
        (
            "a view in a view",
            format!("{view}view Outer() {{\n    <div><Panel /></div>\n}}\n\n"),
            "",
            "<Outer />".to_string(),
        ),
        (
            "its layout",
            layout(held),
            "layout Shell\n    ",
            "<p>a</p>".to_string(),
        ),
        (
            "a view in its layout",
            format!("{view}{}", layout("<Panel />")),
            "layout Shell\n    ",
            "<p>a</p>".to_string(),
        ),
    ]
}

#[test]
fn a_page_holds_what_the_views_it_uses_show() {
    for (call, label) in [
        ("Mine()", "User<UserId>"),
        ("Visit()", "Session<SessionId>"),
        ("Relayed()", "Session<SessionId>"),
    ] {
        for (way, declared, layout, markup) in each_way(call) {
            let told =
                |clause: &str| reported(&showing(&declared, &format!("{layout}{clause}"), &markup));
            assert_eq!(
                told("cache shared"),
                [format!(
                    "PW5001 `Home` is {label} and declares a shared cache"
                )],
                "{call} in {way}"
            );
            assert_eq!(
                told("placement build"),
                [format!(
                    "PW5002 `Home` cannot run in any world: it holds {label}"
                )],
                "{call} in {way}"
            );
            // The controls: kept for its one reader, and rendered per request.
            for clause in ["cache private", "placement origin", ""] {
                assert_eq!(told(clause), [""; 0], "{call} in {way}, `{clause}`");
            }
        }
    }
    // The control: what every reader is shown, each way.
    for (way, declared, layout, markup) in each_way("News()") {
        for clause in ["cache shared", "placement build"] {
            assert_eq!(
                reported(&showing(&declared, &format!("{layout}{clause}"), &markup)),
                [""; 0],
                "{way}, `{clause}`"
            );
        }
    }
}

#[test]
fn a_page_holds_what_a_view_of_another_module_shows() {
    let page = |shown: &str| {
        let mut program = sources(&format!(
            "module t\n\nimport panels.{{ Panel }}\n\npage Home() {{\n    \
             route \"/home\"\n    cache shared\n\n    \
             view {{ <title>Home</title><Panel /> }}\n}}\n"
        ));
        program.push((
            "panels.pw".to_string(),
            format!(
                "module panels\n\n{}{}view Panel() {{\n    <p>{}</p>\n}}\n",
                streamed("user", "Mine", ""),
                streamed("public", "News", ""),
                shows(shown)
            ),
        ));
        check_sources(&program)
            .into_iter()
            .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        page("Mine()"),
        ["PW5001 `Home` is User<UserId> and declares a shared cache"]
    );
    assert_eq!(page("News()"), [""; 0]);
}

#[test]
fn a_page_names_the_view_that_shows_a_readers_value() {
    let explained = |declared: &str, clauses: &str, markup: &str| {
        check_sources(&sources(&showing(declared, clauses, markup)))
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .find(|d| d.code == "PW5001")
            .and_then(|d| d.explanation)
            .expect("PW5001, explained")
    };
    let news = format!("view Latest() {{\n    <p>{}</p>\n}}\n\n", shows("News()"));
    let ways = each_way("Mine()");
    for (way, names) in [
        ("its own markup", "`Home` materializes `Mine`, which is"),
        (
            "a view",
            "`Home` materializes what `<Panel>` shows, which is",
        ),
        (
            "a view in a view",
            "`Home` materializes what `<Outer>` shows, which is",
        ),
        (
            "its layout",
            "`Home` materializes what its layout `Shell` shows, which is",
        ),
        (
            "a view in its layout",
            "`Home` materializes what its layout `Shell` shows, which is",
        ),
    ] {
        let (_, declared, layout, markup) = ways
            .iter()
            .find(|(w, ..)| *w == way)
            .expect("a way to show it");
        // Beside a view showing nothing of a reader's, which is not named.
        let said = explained(
            &format!("{news}{declared}"),
            &format!("{layout}cache shared"),
            &format!("<Latest />{markup}"),
        );
        assert!(said.contains(names), "{way}: {said}");
    }
}

#[test]
fn a_contract_is_as_private_as_what_its_page_shows() {
    // A page's build may not make once what its layout shows one reader: until the
    // review of ADR-0474 its contract read the page and its views, and allowed
    // `build` where the reader's value was the layout's.
    let placements = |call: &str| {
        let ways = each_way(call).into_iter();
        ways.map(|(way, declared, layout, markup)| {
            (
                way,
                allowed(&showing(&declared, layout, &markup), "t.Home~ui"),
            )
        })
        .collect::<Vec<_>>()
    };
    for (way, found) in placements("Mine()").iter().chain(&placements("Relayed()")) {
        assert_eq!(found, &["browser", "edge", "origin"], "{way}");
    }
    // The control: what every reader is shown may be built once.
    for (way, found) in placements("News()") {
        assert_eq!(found, ["build", "browser", "edge", "origin"], "{way}");
    }
}

#[test]
fn a_tag_names_a_view_beside_another_thing_of_its_name() {
    // A view and a type may share a name, and a tag names the view (ADR-0373).
    // These rules looked the tag up among all names, met the type first, and read
    // no view there: the page's cache was shared again.
    let user = ["PW5001 `Home` is User<UserId> and declares a shared cache"];
    for beside in [
        "type Panel = Panel { a: String }\n\n",
        "opaque type Panel = String\n\n",
        "fn Panel() -> String { \"a\" }\n\n",
        "public query Panel() -> String\n    freshness   0.seconds\n    \
         consistency snapshot\n{\n    \"x\"\n}\n\n",
    ] {
        for (way, declared, layout, markup) in each_way("Mine()") {
            let program = showing(
                &format!("{beside}{declared}"),
                &format!("{layout}cache shared"),
                &markup,
            );
            assert_eq!(reported(&program), user, "{way}, beside {beside}");
        }
    }
    // And the other rules that ask which view a tag names: the element a view may
    // be in, the signal that nothing provides it, and the prop its handler keeps.
    for (declared, markup, told) in [
        (
            "view Panel() {\n    <div>a</div>\n}\n\n",
            "<ul><Panel /></ul>",
            "PW5012 `<Panel>` renders `<div>`, which is not permitted as a child of `<ul>`",
        ),
        (
            "signal open: Bool\n\nview Panel() {\n    <p>{open}</p>\n}\n\n",
            "<Panel />",
            "PW5305 nothing provides `t.open` to `Home`, and `<Panel>` needs it",
        ),
    ] {
        for beside in ["", "type Panel = Panel { a: String }\n\n"] {
            let program = showing(&format!("{beside}{declared}"), "", markup);
            assert_eq!(reported(&program), [told], "beside {beside:?}");
        }
    }
    // The last is a reader's value again: what a view's handler keeps is written
    // into the page's document (ADR-0136).
    for beside in ["", "type Summary = Summary { a: String }\n\n"] {
        let program = format!(
            "{IMPORTS}{beside}session view Summary(cart: Cart) !{{}} {{\n    \
             <button on:press={{resumable(captures = {{ cart }}) => cart.line_count}}>go</button>\n\
             }}\n\npage Checkout(cart: Cart) {{\n    cache private\n\n    \
             view {{ <Summary cart={{cart}} /> }}\n}}\n"
        );
        let codes: Vec<_> = reported(&program)
            .into_iter()
            .map(|d| d[..6].to_string())
            .collect();
        assert_eq!(codes, ["PW5018"], "beside {beside:?}");
    }
}

#[test]
fn a_shared_cache_is_keyed_by_a_tenant_whatever_shows_its_value() {
    // PW5004 read the page's own markup and its views', and not its layout's.
    let orgs = "public query Orgs(of: Organization<OrganizationId>) -> String\n    \
                freshness   0.seconds\n    consistency snapshot\n    delivery    streamed\n    \
                timeout     2.seconds\n{\n    \"x\"\n}\n\n";
    for (way, declared, layout, markup) in each_way("Orgs(current_organization())") {
        let program = showing(
            &format!("{orgs}{declared}"),
            &format!("{layout}cache shared"),
            &markup,
        )
        .replace("current_session,", "current_session, current_organization,")
        .replace("{ Session,", "{ Organization, OrganizationId, Session,");
        assert_eq!(
            reported(&program),
            [
                "PW5004 `Home` is Organization<OrganizationId> but its shared cache key omits \
                 organization"
            ],
            "{way}"
        );
    }
}

/// Two commands: one the session's by its keyword, one whose answer is the user.
const COMMANDS: &str = "type Bad =\n    | Gone\n\nopaque type Asked = String\n\n\
     session command note(n: Int) -> Result<Int, Bad>\n    requires      Anyone\n    \
     idempotent_by Asked\n{\n    Ok(n)\n}\n\n\
     command whoami(n: Int) -> Result<User<UserId>, Bad>\n    requires      Anyone\n    \
     idempotent_by Asked\n{\n    Ok(current_user())\n}\n\n";

#[test]
fn a_command_that_a_button_sends_is_no_read_of_its_page() {
    // What a command reads and answers is the request's (ADR-0113, ADR-0118), and
    // no other place than a handler may send one (PW0339). A `session command`'s
    // keyword made the page with its button the session's all the same.
    for command in ["note", "whoami"] {
        let button = format!(
            "<button type=\"button\" on:press|refusable={{() => {{ let _sent = {command}(1) }}}}>\
             Go</button>"
        );
        for (way, declared, layout, markup) in ways_to_hold(&button) {
            // A layout's or a view's button is refused where it stands today; what
            // is asked here is that none of these rules says a word.
            for clause in ["cache shared", "placement build", "placement origin"] {
                let program = showing(
                    &format!("{COMMANDS}{declared}"),
                    &format!("{layout}{clause}"),
                    &markup,
                );
                let told = reported(&program);
                assert_eq!(told, [""; 0], "{command} in {way}, `{clause}`");
            }
        }
    }
}

#[test]
fn a_secret_that_a_query_uses_is_not_shown() {
    // ADR-0282: a key a query signs with is not in what the query gives, so a page
    // that shows it to everyone may be kept for everyone.
    let rates = |answers: &str, body: &str| {
        format!(
            "fn signed(key: Secret<Payments>) -> String !{{}} {{ \"x\" }}\n\n\
             public query Rates() -> {answers}\n    freshness   0.seconds\n    \
             consistency snapshot\n    delivery    streamed\n    timeout     2.seconds\n\
             {{\n    {body}\n}}\n\n"
        )
    };
    let told = |rates: &str, way: (&str, String, &str, String)| {
        let (_, declared, layout, markup) = way;
        let clauses = format!("{layout}cache shared");
        let program = showing(&format!("{rates}{declared}"), &clauses, &markup);
        reported(
            &program
                .replace("import context", "import secrets\nimport context")
                .replace("{ Session,", "{ Payments, Secret, Session,"),
        )
    };
    for way in each_way("Rates()") {
        let name = way.0;
        let found = told(&rates("String", "signed(secrets.payments())"), way);
        assert_eq!(found, [""; 0], "{name}");
    }
    // The control: a query that gives the key itself, wherever it is shown.
    for way in each_way("Rates()") {
        let name = way.0;
        let found = told(&rates("Secret<Payments>", "secrets.payments()"), way);
        let expected = "PW5001 `Home` is Secret<Payments> and declares a shared cache";
        assert!(found.iter().any(|f| f == expected), "{name}: {found:#?}");
    }
}

#[test]
fn a_message_names_what_brings_the_label_it_is_about() {
    // The layout shows the session's, and the view the user's: each is named with
    // what it brings, and not with all that the page holds.
    let layout = |call: &str| {
        format!(
            "layout Shell() {{\n    view {{ <nav>{}</nav><slot /> }}\n}}\n\n",
            shows(call)
        )
    };
    let view = format!("view Panel() {{\n    <p>{}</p>\n}}\n\n", shows("Mine()"));
    let told = |declared: &str, clause: &str| {
        let program = showing(
            declared,
            &format!("layout Shell\n    {clause}"),
            "<Panel />",
        );
        let mut found = check_sources(&sources(&program))
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .collect::<Vec<_>>();
        assert_eq!(found.len(), 1, "{found:#?}");
        found.remove(0)
    };
    let both = format!("{}{view}", layout("Visit()"));
    let one = format!("{}{view}", layout("News()"));
    let why = |d: pw_core::diagnostics::Diagnostic| d.explanation.expect("explained");
    let said = why(told(&both, "cache shared"));
    assert!(
        said.contains(
            "`Home` materializes what its layout `Shell` shows, which is labeled \
             `Session<SessionId>`, and `Session<SessionId>` does not flow"
        ),
        "{said}"
    );
    let said = why(told(&one, "cache shared"));
    assert!(
        said.contains("what `<Panel>` shows, which is labeled `User<UserId>`"),
        "{said}"
    );
    // A query in the markup is itself, and not the `let` above it.
    let program = format!(
        "{IMPORTS}{}{}page Home() {{\n    cache shared\n\n    let menu = query News()\n\n    \
         view {{ <main>{}</main> }}\n}}\n",
        streamed("user", "Mine", ""),
        streamed("public", "News", ""),
        shows("Mine()")
    );
    let found = check_sources(&sources(&program)).into_iter();
    let said = found
        .flat_map(|(_, ds)| ds)
        .find(|d| d.code == "PW5001")
        .and_then(|d| d.explanation)
        .expect("PW5001, explained");
    assert!(said.contains("`Home` materializes `Mine`, which"), "{said}");
    // PW5002 names it too: the page's own markup is where its author looks.
    let from = |d: pw_core::diagnostics::Diagnostic| d.related[0].label.clone();
    assert_eq!(
        from(told(&one, "placement build")),
        "holds User<UserId>, from what `<Panel>` shows"
    );
    assert_eq!(
        from(told(&both, "placement build")),
        "holds Session<SessionId>, User<UserId>, from what its layout `Shell` shows"
    );
}

#[test]
fn a_page_served_to_everyone_asks_nothing_in_what_it_shows() {
    // PW5049 read the page's own markup. The same question in a view or in its
    // layout was asked of whoever came first, and the answer kept for everyone.
    let asks = "{#if SignedIn}<p>in</p>{:else}<p>out</p>{/if}";
    let says = "predicate SignedIn\n    says \"Sign in.\"\n\n";
    for ((way, declared, layout, markup), place) in ways_to_hold(asks).into_iter().zip([
        "",
        " in `<Panel>`",
        " in `<Outer>`",
        " in its layout `Shell`",
        " in its layout `Shell`",
    ]) {
        let told = |clause: &str| {
            reported(&showing(
                &format!("{declared}{says}"),
                &format!("{layout}{clause}"),
                &markup,
            ))
        };
        for clause in ["cache shared", "placement build", "placement origin", ""] {
            assert_eq!(
                told(clause),
                [format!(
                    "PW5049 `Home` asks `SignedIn` of its reader{place}, and is served to everyone"
                )],
                "{way}, `{clause}`"
            );
        }
        // The control: a page kept for its one reader may ask.
        assert_eq!(told("cache private"), [""; 0], "{way}");
    }
}
