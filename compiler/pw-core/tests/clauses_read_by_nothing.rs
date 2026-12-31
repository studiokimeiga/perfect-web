//! A clause that nothing reads is told, wherever it is written, and a page's
//! `privacy` is a promise that is kept (ADR-0480).
//!
//! `route "/x"` in a page's `view { .. }`, `cache private` in an `if`, and
//! `privacy Nonsense` on a page each checked clean, and none did a thing.

use pw_core::check::check_sources;

/// Each error: its code, the text it underlines, what it says, and what to do.
fn told(src: &str) -> Vec<[String; 4]> {
    check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, found)| found)
        .map(|d| {
            let help = d.repairs.first().map(|r| r.description.clone());
            [
                d.code.to_string(),
                src[d.primary_span].to_string(),
                d.message,
                help.unwrap_or_default(),
            ]
        })
        .collect()
}

fn right(src: &str) {
    assert_eq!(told(src), Vec::<[String; 4]>::new(), "{src}");
}

const SHOWN: &str = "<title>a</title>\n        <p>b</p>";

fn page(lines: &str) -> String {
    format!("module t\n\npage P(id: String) {{\n    {lines}\n}}\n")
}

/// **A clause in a page's `view` is told, and where it belongs**, on any line of it,
/// and once, whatever it holds.
#[test]
fn a_clause_in_a_view_is_told() {
    let says = |head: &str| format!("`{head}` is written in `P`'s `view`, where no clause is read");
    let outside = "write it on a line of `P`'s own, outside the `view`";
    let of_another = "move `key` to a query, a subscription, a resource or a table, or remove it";
    for (line, head, help) in [
        ("route \"/x\"", "route", outside),
        ("cache private", "cache", outside),
        // Its value is not judged beside it, nor the names in it.
        ("cache banana", "cache", outside),
        ("privacy Public", "privacy", outside),
        ("placement edge", "placement", outside),
        ("key id", "key", of_another),
    ] {
        let first = page(&format!("view {{\n        {line}\n        {SHOWN}\n    }}"));
        let last = page(&format!("view {{\n        {SHOWN}\n        {line}\n    }}"));
        let after = page(&format!(
            "view {{\n        signal n: Int = 0\n        {line}\n        {SHOWN}\n    }}"
        ));
        for src in [first, last, after] {
            assert_eq!(told(&src), [["PW5105", line, &says(head), help]], "{src}");
        }
    }
    // One that is a block of code, and its parameters.
    let block = page(&format!(
        "view {{\n        release(h) {{ h }}\n        {SHOWN}\n    }}"
    ));
    let help = "move `release` to a resource, or remove it";
    let said = says("release");
    assert_eq!(told(&block), [["PW5105", "release(h)", &said, help]]);
    // Beside the `view` it is read.
    right(&page(&format!(
        "route \"/x/{{id}}\"\n    cache private\n    view {{ {SHOWN} }}"
    )));
}

/// **And in any other block that reads none.**
#[test]
fn a_clause_in_a_block_inside_a_body_is_told() {
    let src = page(&format!(
        "if id == \"a\" {{\n        cache private\n    }}\n    view {{ {SHOWN} }}"
    ));
    let said = "`cache` is written in a block inside `P`, where no clause is read";
    let help = "write it on a line of `P`'s own, outside the block";
    assert_eq!(told(&src), [["PW5105", "cache private", said, help]]);
    // A block inside a clause's: the clause's word is not the inner one's.
    let src = "module t\n\nresource R() -> Int {\n    acquire {\n        if true {\n            cache private\n        }\n        1\n    }\n}\n";
    let said = "`cache` is written in a block inside `R`, where no clause is read";
    let help = "write it on a line of `R`'s own, outside the block";
    assert_eq!(told(src), [["PW5105", "cache private", said, help]]);
    // The clause's own block is one too.
    let src = "module t\n\nresource R() -> Int {\n    acquire {\n        placement edge\n        1\n    }\n}\n";
    let said = "`placement` is written in `R`'s `acquire`, where no clause is read";
    let help = "write it on a line of `R`'s own, outside the `acquire`";
    assert_eq!(told(src), [["PW5105", "placement edge", said, help]]);
    // A function has no line for one, and `release(h) { .. }` in it did nothing.
    let src = "module t\n\nfn f() -> Int !{} {\n    release(h) { () }\n    1\n}\n";
    let said = "`f` is a function, and `release` belongs to a resource";
    let help = "move `release` to a resource, or remove it";
    assert_eq!(told(src), [["PW5105", "release(h)", said, help]]);
}

/// **The note is the block's**, where the declaration does take the clause: it said
/// that "on another declaration nothing reads it".
#[test]
fn a_clause_in_a_block_is_told_why() {
    let why = |src: &str| {
        let found = check_sources(&[("t.pw".to_string(), src.to_string())]);
        let mut notes = found.into_iter().flat_map(|(_, found)| found);
        notes.next().and_then(|d| d.explanation).unwrap_or_default()
    };
    let in_a_view = page(&format!(
        "view {{\n        cache private\n        {SHOWN}\n    }}"
    ));
    let said = why(&in_a_view);
    assert!(
        said.contains("on a line of its declaration's own"),
        "{said}"
    );
    // What is held too long is said of what holds it: a subscription pushes, and a
    // resource is held.
    for (made, held) in [
        (
            "let seen = observe intersection(self) -> Bool { scope page }",
            "A subscription keeps pushing updates",
        ),
        (
            "resource w {\n scope page\n acquire { 1 }\n release(h) { h }\n }",
            "A resource is held until",
        ),
    ] {
        let src =
            format!("module t\n\ncomponent C() {{\n    {made}\n    view {{ <p>a</p> }}\n}}\n");
        let said = why(&src);
        assert!(said.starts_with(held), "{said}");
    }
    // Control: a declaration that has no line for it.
    let said = why("module t\n\nfn f() -> Int !{}\n    cache private\n{\n    1\n}\n");
    assert!(said.contains("On another declaration"), "{said}");
}

/// **A statement's block reads the clauses that are its own**, and no others.
#[test]
fn a_statements_block_reads_its_own() {
    let component = |lines: &str| {
        format!("module t\n\ncomponent C(id: Int) {{\n    {lines}\n    view {{ <p>a</p> }}\n}}\n")
    };
    let resource = |more: &str| {
        component(&format!(
            "resource map {{\n        scope component\n        acquire {{ id }}\n        \
             release(h) {{ h }}{more}\n    }}"
        ))
    };
    let of_order = |found: Vec<[String; 4]>| -> Vec<[String; 4]> {
        found.into_iter().filter(|t| t[0] == "PW5105").collect()
    };
    assert_eq!(of_order(told(&resource(""))), Vec::<[String; 4]>::new());
    let said = "`placement` is written in `C`'s `resource`, which reads `scope`, `acquire`, \
                `release`";
    let help = "write it on a line of `C`'s own, outside the `resource`";
    assert_eq!(
        of_order(told(&resource("\n        placement browser"))),
        [["PW5105", "placement browser", said, help]]
    );
    // The value of one it reads is judged.
    let bogus = resource("").replace("scope component", "scope bogus");
    assert!(told(&bogus).iter().any(|t| t[0] == "PW0335"));
    // Each of the statements that read one, as the corpus writes them.
    for file in [
        "accepted/A-019-intersection-observation-controls-resource-lifetime.pw",
        "accepted/A-020-compositor-only-animation.pw",
        "accepted/A-023-semantically-independent-contained-subtree.pw",
        "accepted/A-024-audited-imperative-widget-escape.pw",
        "rejected/R-028-subscription-outlives-component-scope.pw",
        "rejected/R-031-unsafe-escape-hatch-without-justification.pw",
    ] {
        let path = format!("{}/../../examples/{file}", env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(&path).expect(&path);
        assert_eq!(of_order(told(&src)), Vec::<[String; 4]>::new(), "{file}");
    }
}

/// **And says each once** (PW0028), as a declaration does: the first was read.
#[test]
fn a_statements_block_says_each_clause_once() {
    let of = |lines: &str| {
        let src = format!(
            "module t\n\ncomponent C(id: Int) {{\n    {lines}\n    view {{ <p>a</p> }}\n}}\n"
        );
        let mut found = told(&src);
        found.retain(|t| t[0] == "PW0028");
        found
    };
    let map = |name: &str, more: &str| {
        format!(
            "resource {name} {{\n        scope component\n        acquire {{ id }}\n        \
             release(h) {{ h }}{more}\n    }}\n    "
        )
    };
    let once = "write it once";
    for (line, head) in [
        ("scope component", "scope"),
        ("scope page", "scope"),
        ("acquire { id }", "acquire"),
        ("release(g) { g }", "release"),
    ] {
        let found = of(&map("map", &format!("\n        {line}")));
        let said = format!("`C`'s `resource` declares `{head}` twice");
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        assert_eq!(found[0][2..], [said.as_str(), once]);
        assert!(line.starts_with(&found[0][1]), "{line}: {found:?}");
    }
    let seen = "let seen = observe intersection(self) -> Bool { scope component; scope page }";
    let said = "`C`'s `observe` declares `scope` twice";
    assert_eq!(of(seen), [["PW0028", "scope page", said, once]]);
    // Two of them have one each.
    let two = format!("{}{}", map("map", ""), map("other", ""));
    assert_eq!(of(&two), Vec::<[String; 4]>::new());
}

/// **`scope page` outlives a component**, as `scope session` does (PW2004), whether a
/// subscription declares it or a `resource`. The scope graph knew no scope of that name,
/// and read no resource's.
#[test]
fn a_page_outlives_a_component() {
    let of_scope = |made: &str, scope: &str| {
        let made = made.replace("SCOPE", &format!("scope {scope}"));
        let src = format!(
            "module t\n\ncomponent C(id: Int) {{\n    {made}\n    view {{ <p>a</p> }}\n}}\n"
        );
        let mut found = told(&src);
        found.retain(|t| t[0] == "PW2004");
        found
    };
    for (made, holds) in [
        (
            "let seen = observe intersection(self) -> Bool { SCOPE }",
            "subscription `observe.intersection`",
        ),
        (
            "resource w {\n SCOPE\n acquire { id }\n release(h) { h }\n }",
            "resource `w`",
        ),
    ] {
        assert_eq!(of_scope(made, "component"), Vec::<[String; 4]>::new());
        for (scope, named) in [
            ("page", "page"),
            ("session", "session"),
            ("application", "application"),
        ] {
            let said = format!("{holds} declares {named} scope inside a component");
            let kind = holds.split(' ').next().expect("a word");
            let help = format!(
                "write `scope component`: the {kind} then ends with the component that creates it"
            );
            let at = format!("scope {scope}");
            assert_eq!(of_scope(made, scope), [["PW2004", &at, &said, &help]]);
        }
        // What is no scope's name is told as that alone (PW0335).
        assert_eq!(of_scope(made, "route"), Vec::<[String; 4]>::new());
    }
}

/// What a page may show: a session's cart, a user's name, and everybody's menu.
const READ: &str = "module t\n\nsession query Cart(n: Int) -> Int { n }\n\n\
                    user query Mine(n: Int) -> Int { n }\n\n\
                    public query Menu(n: Int) -> Int { n }\n\n\
                    layout Shell(n: Int) {\n    view {\n        <header>{query Cart(n)}</header>\n        \
                    <slot />\n    }\n}\n\n";

fn showing(clause: &str, shown: &str) -> Vec<[String; 4]> {
    let src = format!(
        "{READ}page P(id: Int) {{\n    route \"/p/{{id}}\"\n    {clause}\n    \
         view {{ <title>a</title><p>{shown}</p> }}\n}}\n"
    );
    let ours = |t: &[String; 4]| ["PW5057", "PW0335"].contains(&&t[0][..]);
    told(&src).into_iter().filter(ours).collect()
}

/// **A page that shows more than its `privacy` says is told**, whose it is, and what
/// it reads that from.
#[test]
fn a_page_holds_no_more_than_it_says() {
    for (says, shown) in [
        ("privacy Public", "b"),
        ("privacy Public", "{query Menu(id)}"),
        ("privacy Session", "{query Cart(id)}"),
        ("privacy Session", "b"),
        ("privacy User", "{query Mine(id)}"),
        // It need not say.
        ("cache private", "{query Cart(id)}{query Mine(id)}"),
    ] {
        assert_eq!(showing(says, shown), Vec::<[String; 4]>::new(), "{says}");
    }
    for (says, shown, holds, help) in [
        (
            "privacy Public",
            "{query Cart(id)}",
            "Session<SessionId> from `Cart`",
            "write `privacy Session`, or hold nothing of a session's",
        ),
        (
            "privacy User",
            "{query Cart(id)}",
            "Session<SessionId> from `Cart`",
            "write `privacy Session`, or hold nothing of a session's",
        ),
        (
            "privacy Public",
            "{query Mine(id)}",
            "User<UserId> from `Mine`",
            "write `privacy User`, or hold nothing of a user's",
        ),
        // The one it does not say, and not the first it reads.
        (
            "privacy Session",
            "{query Cart(id)}{query Mine(id)}",
            "User<UserId> from `Mine`",
            "leave `privacy` out, since no one word says all it holds, or hold nothing of a user's",
        ),
    ] {
        let said = format!("`P` says `{says}`, and holds {holds}");
        let found = showing(says, shown);
        assert_eq!(found, [["PW5057", says, &said, help]], "{says} {shown}");
    }
    // What its layout shows is the page's too.
    let said = "`P` says `privacy Public`, and holds Session<SessionId> from its layout \
                `Shell`";
    let help = "write `privacy Session`, or hold nothing of a session's";
    let found = showing("privacy Public\n    layout Shell", "b");
    assert_eq!(found, [["PW5057", "privacy Public", said, help]]);
    let found = showing("privacy Session\n    layout Shell", "b");
    assert_eq!(found, Vec::<[String; 4]>::new());
    // And what a view it uses shows (ADR-0474), or a view in its layout.
    let panel = |clauses: &str, shown: &str| {
        let src = format!(
            "{READ}view Panel(n: Int) {{\n    <p>{{query Mine(n)}}</p>\n}}\n\n\
             layout Nav {{\n    view {{ <nav><Panel n={{1}} /></nav><slot /> }}\n}}\n\n\
             page P() {{\n    route \"/p\"\n    {clauses}\n    \
             view {{ <title>a</title>{shown} }}\n}}\n"
        );
        let mut found = told(&src);
        found.retain(|t| t[0] == "PW5057");
        found
    };
    let help = "write `privacy User`, or hold nothing of a user's";
    let said = "`P` says `privacy Public`, and holds User<UserId> from what `<Panel>` shows";
    let found = panel("privacy Public", "<Panel n={1} />");
    assert_eq!(found, [["PW5057", "privacy Public", said, help]]);
    let found = panel("privacy Public\n    layout Nav", "<p>b</p>");
    assert!(found[0][2].ends_with("from its layout `Nav`"), "{found:?}");
    for shown in ["<Panel n={1} />", "<p>b</p>"] {
        let found = panel("privacy User\n    layout Nav", shown);
        assert_eq!(found, Vec::<[String; 4]>::new());
    }
    // Both, where it holds two and says neither.
    let found = showing("privacy Public", "{query Cart(id)}{query Mine(id)}");
    assert!(
        found[0][3].ends_with("or hold nothing of a session's or a user's"),
        "{found:?}"
    );
    // Above the brace, and after a line, as any clause (ADR-0473).
    let after = showing("signal n: Int = 0\n    privacy Public", "{query Cart(id)}");
    assert_eq!(after.len(), 1);
}

/// **A page's `privacy` is one of four words** (PW0335).
#[test]
fn a_pages_privacy_is_a_labels_name() {
    for value in [
        "Nonsense",
        "public",
        "\"Public\"",
        "Session<SessionId>",
        "Secret",
        // What a device keeps is in no page that is sent.
        "Device",
    ] {
        let clause = format!("privacy {value}");
        let said = format!(
            "`{clause}`: `{value}` is not one of `Public`, `Session`, `User` or `Organization`"
        );
        let help = "write a value the policy has";
        assert_eq!(showing(&clause, "b"), [["PW0335", &clause, &said, help]]);
    }
    for value in ["Public", "Session", "User", "Organization"] {
        let found = showing(&format!("privacy {value}"), "b");
        assert_eq!(found, Vec::<[String; 4]>::new());
    }
    let found = showing("privacy = Public", "b");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0][3], "write `privacy Public`");
}

/// **A page's own keyword is what it holds too**: `session page` holds its reader's
/// session, whatever it shows.
#[test]
fn a_page_is_held_to_its_keyword() {
    let of = |keyword: &str, says: &str| {
        let src = page(&format!("{says}\n    view {{ {SHOWN} }}"));
        let mut found = told(&src.replace("page P", &format!("{keyword}page P")));
        found.retain(|t| t[0] == "PW5057");
        found
    };
    for (keyword, says, holds, help) in [
        (
            "session ",
            "privacy Public",
            "Session<SessionId>",
            "write `privacy Session`, or hold nothing of a session's",
        ),
        (
            "user ",
            "privacy Public",
            "User<UserId>",
            "write `privacy User`, or hold nothing of a user's",
        ),
        (
            "session ",
            "privacy User",
            "Session<SessionId>",
            "write `privacy Session`, or hold nothing of a session's",
        ),
        (
            "user ",
            "privacy Session",
            "User<UserId>",
            "write `privacy User`, or hold nothing of a user's",
        ),
    ] {
        let word = keyword.trim();
        let said = format!("`P` says `{says}`, and holds {holds} from its keyword `{word}`");
        assert_eq!(of(keyword, says), [["PW5057", says, &said, help]]);
    }
    // Which is what it is told of, whatever else brings the same.
    let src = READ.replace("Shell(n: Int)", "Shell");
    let src = src.replace("{query Cart(n)}", "a");
    let src = format!(
        "{}session page P() {{\n    route \"/p\"\n    layout Shell\n    privacy Public\n    \
         let c = query Cart(1)\n    view {{ <title>a</title><p>{{c}}</p> }}\n}}\n",
        src.replace("layout Shell", "session layout Shell")
    );
    let found = told(&src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0][2].ends_with("from its keyword `session`"),
        "{found:?}"
    );
    for (keyword, says) in [
        ("session ", "privacy Session"),
        ("user ", "privacy User"),
        ("", "privacy Public"),
    ] {
        assert_eq!(of(keyword, says), Vec::<[String; 4]>::new(), "{keyword}");
    }
}

/// **A clause that another rule places at a declaration's own line is placed in a block
/// too**, where no other rule asks: `requires` in a page's `view`.
#[test]
fn a_clause_of_another_declaration_is_told_which() {
    let of = |kind: &str, line: &str| {
        let src = format!(
            "module t\n\n{kind} P() {{\n    view {{\n        {line}\n        <p>b</p>\n    }}\n}}\n"
        );
        let found = told(&src).into_iter().filter(|t| t[1] == line);
        found
            .map(|t| [t[0].clone(), t[3].clone()])
            .collect::<Vec<_>>()
    };
    for (kind, line, help) in [
        (
            "component",
            "requires Admin",
            "move `requires` to a command or a query, or remove it",
        ),
        (
            "component",
            "not_found_on Missing",
            "move `not_found_on` to a page, or remove it",
        ),
        (
            "component",
            "redirect_on Moved",
            "move `redirect_on` to a page, or remove it",
        ),
        (
            "component",
            "layout Shell",
            "move `layout` to a page, or remove it",
        ),
        (
            "page",
            "not_found_on Missing",
            "write it on a line of `P`'s own, outside the `view`",
        ),
        (
            "page",
            "layout Shell",
            "write it on a line of `P`'s own, outside the `view`",
        ),
        // What is undone is what the platform held (PW0327).
        (
            "component",
            "rollback cart",
            "remove it: the platform restores what it held",
        ),
    ] {
        assert_eq!(of(kind, line), [["PW5105", help]], "{kind}: {line}");
    }
}

/// **An author's own `release` is called before a block**, and is no clause there.
#[test]
fn a_function_named_as_a_clause_is_called() {
    let of = |declared: &str| {
        let src = format!(
            "module t\n\n{declared}fn f(b: Int) -> Int !{{}} {{\n    release(b)\n    {{ b }}\n}}\n"
        );
        let mut found = told(&src);
        found.retain(|t| t[0] == "PW5105");
        found.len()
    };
    assert_eq!(of("fn release(b: Int) -> Int !{} { b }\n\n"), 0);
    assert_eq!(of(""), 1);
}

/// **And whatever else has the name is what any name is.** `let release = 1`, then
/// `release(x) { x }`, called a number and was told nothing.
#[test]
fn a_value_named_as_a_clause_is_told_as_any_is() {
    // Beside each word, the same program with a name that no clause has.
    let told_of = |src: &str, word: &str| {
        let told = told(&src.replace('@', word));
        let said = |t: [String; 4]| t.map(|part| part.replace(word, "@"));
        told.into_iter().map(said).collect::<Vec<_>>()
    };
    for (src, code) in [
        (
            "fn f(x: Int) -> Int !{} {\n    let @ = 1\n    @(x) { x }\n}\n",
            Some("PW0614"),
        ),
        (
            "fn f(x: Int) -> Int !{} {\n    let @ = 1\n    @() { x }\n}\n",
            Some("PW0614"),
        ),
        (
            "fn f(x: Int, @: Int) -> Int !{} {\n    @(x) { x }\n}\n",
            Some("PW0614"),
        ),
        (
            "query Q(x: Int) -> Int !{} {\n    let @ = 1\n    @(x) { x }\n}\n",
            Some("PW0614"),
        ),
        (
            "test \"a\" {\n    let @ = 1\n    @(1) { 1 }\n    expect 1 == 1\n}\n",
            Some("PW0614"),
        ),
        (
            "fn f(x: Int) -> Int !{} {\n    let @ = y => y\n    @(x) { x }\n}\n",
            None,
        ),
        // A function of the module's: what it is given is held to what it takes, and what
        // it answers to where it stands.
        (
            "fn @(a: String) -> Int !{} { 1 }\n\nfn f(x: Int) -> Int !{} {\n    @(x)\n    { x }\n}\n",
            Some("PW0605"),
        ),
        (
            "fn @(a: Int) -> Int !{} { a }\n\nfn f(x: Int) -> Int !{} {\n    let y = \"a\"\n    \
             @(y) { x }\n}\n",
            Some("PW0605"),
        ),
        (
            "fn @(a: Int) -> Int !{} { a }\n\nfn f(x: Int) -> Int !{} {\n    @(x) { x }\n}\n",
            None,
        ),
    ] {
        for word in ["release", "acquire", "draw", "on_mount", "on_unmount"] {
            let src = format!("module t\n\n{src}");
            let found = told_of(&src, word);
            assert_eq!(found, told_of(&src, "other"), "{word}: {src}");
            let codes: Vec<&str> = found.iter().map(|t| t[0].as_str()).collect();
            assert_eq!(codes, code.into_iter().collect::<Vec<_>>(), "{word}: {src}");
        }
    }
    // A table is no function, whatever its name is.
    let table = "module @\n\ntype R = R { id: Int }\n\ntable @\n    row R\n    key id\n\n\
                 fn f(x: Int) -> Int !{} {\n    @(x) { x }\n}\n";
    for word in ["release", "other"] {
        let mut of_the_call = told_of(table, word);
        of_the_call.retain(|t| t[1] == "@(x)");
        let codes: Vec<&str> = of_the_call.iter().map(|t| t[0].as_str()).collect();
        assert_eq!(codes, ["PW0021"], "{word}: {of_the_call:?}");
    }
    // Where the block's statement reads the clause, it is that, and binds its names.
    let read = "module t\n\ncomponent C(release: Int) {\n    resource map {\n        \
                scope component\n        acquire { 1 }\n        release(h) { h }\n    }\n    \
                <p>{release}</p>\n}\n";
    right(read);
    // And one of no block of code is told so there: until ADR-0480 it was told nothing.
    let bare = read
        .replace("C(release: Int)", "C(x: Int)")
        .replace("release(h) { h }", "release x")
        .replace("{release}", "{x}");
    let codes: Vec<_> = told(&bare).into_iter().map(|t| t[0].clone()).collect();
    assert_eq!(codes, ["PW0335"], "{bare}");
}

/// **What a clause that nothing reads holds is nothing's.** Its value named a session's
/// cart, so the page was told that it held one, or asked who its reader is, and each
/// help was for a page that held nothing.
#[test]
fn what_an_unread_clause_holds_is_not_the_pages() {
    const CART: &str = "module t\n\nsession query Cart(n: Int) -> Int { n }\n\n";
    let program = |clauses: &str, within: &str, shown: &str| {
        format!(
            "{CART}page P() {{\n    route \"/p\"\n    {clauses}\n    view {{\n        {within}\n        \
             <title>a</title>\n        <p>{shown}</p>\n    }}\n}}\n"
        )
    };
    for clauses in ["privacy Public", "cache shared", "placement build"] {
        for within in [
            "invalidates Cart(1)",
            "key Cart(1)",
            "cache shared vary Cart(1)",
            "optimistic Cart(1) as c => c",
            "requires SignedIn",
            "release(h) { Cart(1) }",
        ] {
            let src = program(clauses, within, "b");
            let codes: Vec<_> = told(&src).into_iter().map(|t| t[0].clone()).collect();
            assert_eq!(codes, ["PW5105"], "{src}");
        }
    }
    // One written another way too, in a statement's block.
    let resource = "resource map {\n        scope page\n        key => Cart(1)\n        \
                    acquire { 1 }\n        release(h) { () }\n    }";
    let src = program(&format!("privacy Public\n    {resource}"), "", "b");
    let codes: Vec<_> = told(&src).into_iter().map(|t| t[0].clone()).collect();
    assert_eq!(codes, ["PW5105"], "{src}");
    // Nor is it of what uses the view, or in a declaration that takes no such clause.
    let of_a_view = format!(
        "{CART}view V() {{\n    invalidates Cart(1)\n    <b>a</b>\n}}\n\n\
         page P() {{\n    invalidates Cart(1)\n    route \"/p\"\n    privacy Public\n    \
         view {{ <title>a</title><V /> }}\n}}\n"
    );
    let codes: Vec<_> = told(&of_a_view).into_iter().map(|t| t[0].clone()).collect();
    assert_eq!(codes, ["PW5105", "PW5105"], "{of_a_view}");
    // Nor its block of code, above the brace or below it.
    for (above, below) in [
        ("release(h) { Cart(1) }", ""),
        ("", "release(h) { Cart(1) }"),
    ] {
        let src = format!(
            "{CART}page P()\n    route \"/p\"\n    privacy Public\n    {above}\n{{\n    {below}\n    \
             view {{ {SHOWN} }}\n}}\n"
        );
        let codes: Vec<_> = told(&src).into_iter().map(|t| t[0].clone()).collect();
        assert_eq!(codes, ["PW5105"], "{src}");
    }
    // What the page does hold is told beside it, by what brings it.
    let src = program("privacy Public", "invalidates Cart(1)", "{query Cart(2)}");
    let codes: Vec<_> = told(&src).into_iter().map(|t| t[0].clone()).collect();
    assert_eq!(codes, ["PW5057", "PW5105"], "{src}");
    // And every other mistake, at its own line, with an `é` in what nothing reads.
    let src = program("cache private", "says \"é\"", "{nowhere}");
    let found = told(&src);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[1][..2], ["PW0021", "nowhere"], "{found:?}");
}

/// **A clause takes the block beside it, and no other**, and what stands after it is told.
/// An `acquire { 1 }` above a `view` took the `view` with it, and every error in it.
#[test]
fn what_stands_after_an_unread_clause_is_told() {
    let codes =
        |src: &str| -> Vec<String> { told(src).into_iter().map(|t| t[0].clone()).collect() };
    let shown = |src: &str| {
        told(src)
            .into_iter()
            .map(|t| t[1].clone())
            .collect::<Vec<_>>()
    };
    for (clause, itself) in [
        ("acquire { 1 }", "acquire { 1 }"),
        ("release(h) { () }", "release(h) { () }"),
        ("draw(c) { c }", "draw(c) { c }"),
        ("on_mount { gone() }", "on_mount"),
    ] {
        let src = format!(
            "module t\n\ncomponent C() {{\n    {clause}\n    let y = here\n    \
             view {{ <p>{{there}}</p> }}\n}}\n"
        );
        assert_eq!(shown(&src), [itself, "here", "there"], "{src}");
    }
    // One with no block of its own takes none that is further on.
    let observed = "module t\n\ncomponent C() {\n    let seen = observe intersection(self) -> Bool {\n        \
                    scope component\n        acquire: 1\n        true\n    }\n    let y = here\n    \
                    view { <p>{there}</p> }\n}\n";
    assert_eq!(shown(observed), ["acquire: 1", "here", "there"]);
    // Nor one with its own takes a second.
    let second = "module t\n\ncomponent C() {\n    release(h) { () }\n    { here }\n    view { <p>a</p> }\n}\n";
    assert_eq!(shown(second), ["release(h) { () }", "here"]);
    // Nor one that is not written with a block, a block on the next line.
    let next = "module t\n\ncomponent C(id: String) {\n    let z = if id == \"a\" {\n        key id\n        \
                { here }\n        2\n    } else { 2 }\n    view { <p>{z}</p> }\n}\n";
    assert_eq!(shown(next), ["key id", "here"]);
    // In a `view`, whatever its word is: the block is no line of the page's.
    for head in [
        "on_mount",
        "cache",
        "invalidates",
        "release",
        "release\n       ",
        "on_mount\n       ",
        "acquire // the cart\n       ",
    ] {
        let src = page(&format!(
            "route \"/x/{{id}}\"\n    privacy Public\n    \
             view {{\n        {head} {{ query Cart(1) }}\n        {SHOWN}\n    }}"
        ));
        let src = format!("{src}\nsession query Cart(n: Int) -> Int {{ n }}\n");
        assert_eq!(codes(&src), ["PW5105"], "{src}");
    }
    // An error that is told once, where it stands first, is told where it stands next.
    let twice = |within: &str| {
        format!(
            "module t\n\neffect clock.wall\n\nfn now() -> Int !{{clock.wall}} {{ 1 }}\n\n\
             materialize M(id: String) {{\n    placement edge\n    partition public\n    \
             view {{\n        {within}\n        <p>{{now()}}</p>\n    }}\n}}\n"
        )
    };
    assert_eq!(codes(&twice("<b>a</b>")), ["PW0401"]);
    let src = twice("invalidates now()");
    let found = told(&src);
    assert_eq!(codes(&src), ["PW5105", "PW0401"], "{found:?}");
    assert_eq!(found[1][1], "now()", "{found:?}");
    // What the clause alone does is not the materialization's.
    let alone = src.replace("{now()}", "a");
    assert_eq!(codes(&alone), ["PW5105"], "{alone}");
}

/// **One written another way is told where it stands too.** The help was to write
/// `placement browser` in a `resource`, which reads no such clause.
#[test]
fn one_written_another_way_is_told_where_it_stands() {
    let of = |line: &str| {
        told(&format!(
            "module t\n\ncomponent C(id: Int) {{\n    resource map {{\n        {line}\n        \
             acquire {{ id }}\n        release(h) {{ h }}\n    }}\n    \
             view {{ <p>a</p> }}\n}}\n"
        ))
    };
    let said = |head: &str| {
        format!(
            "`{head}` is written in `C`'s `resource`, which reads `scope`, `acquire`, `release`"
        )
    };
    for (line, head) in [
        ("placement: browser", "placement"),
        ("key => id", "key"),
        ("route: \"/x\"", "route"),
    ] {
        let found = of(line);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0][..3], ["PW5105", line, &said(head)]);
    }
    let found = of("scope: component");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0][3], "write `scope component`");
}

/// **What creates a handle is called what it is** (PW2004): a page's own subscription
/// may live as long as the page, and `scope session` outlives a page and a layout.
#[test]
fn a_scope_is_told_of_what_creates_it() {
    let of = |kind: &str, scope: &str| {
        let src = format!(
            "module t\n\n{kind} P() {{\n    let seen = observe intersection(self) -> Bool {{ \
             scope {scope} }}\n    view {{ {SHOWN} }}\n}}\n"
        );
        let mut found = told(&src);
        found.retain(|t| t[0] == "PW2004");
        found
    };
    let a_test = told(
        "module t\n\ntest \"a\" {\n    let seen = observe intersection(self) -> Bool { \
         scope session }\n    expect(1 == 1)\n}\n",
    );
    let longer = a_test.iter().find(|t| t[0] == "PW2004");
    let said = longer.map(|t| &t[2][..]).unwrap_or_default();
    assert!(said.ends_with("inside a test"), "{a_test:?}");
    for kind in ["page", "layout", "view", "component"] {
        let said =
            format!("subscription `observe.intersection` declares session scope inside a {kind}");
        let found = of(kind, "session");
        assert_eq!(found.len(), 1, "{kind}: {found:?}");
        assert_eq!(found[0][2], said);
        assert!(found[0][3].contains(&format!("the {kind} that creates it")));
    }
    assert_eq!(of("page", "page"), Vec::<[String; 4]>::new());
    // The help is right where it is followed.
    let found = of("page", "session");
    assert!(found[0][3].starts_with("write `scope page`"), "{found:?}");
}

/// **A clause in a block of a statement's block is not the statement's.** `release(h)
/// { .. }` is a block of its own, and what follows it stands in the `resource` again.
#[test]
fn a_block_in_a_statements_reads_none() {
    let within = |code: &str, after: &str| {
        format!(
            "module t\n\ncomponent C(id: Int) {{\n    resource map {{\n        \
             scope component\n        acquire {{ id }}\n        \
             release(h) {{\n            {code}\n            h\n        }}{after}\n    }}\n    \
             view {{ <p>a</p> }}\n}}\n"
        )
    };
    let of_order = |src: &str| -> Vec<[String; 4]> {
        let found = told(src).into_iter();
        found.filter(|t| t[0] == "PW5105").collect()
    };
    let said = "`cache` is written in `C`'s `release`, where no clause is read";
    let help = "move `cache` to a page, a query or a materialization, or remove it";
    let found = of_order(&within("cache private", ""));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0][..3], ["PW5105", "cache private", said]);
    assert!(
        found[0][3].starts_with("move `cache` to "),
        "{help}: {found:?}"
    );
    let found = of_order(&within("()", "\n        placement edge"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0][2].contains("`C`'s `resource`"), "{found:?}");
}

/// **What a page is given is held too, and a secret is told as one.** A parameter that
/// carries a label is what the page shows of it; and no `privacy` lets a page show a
/// secret, so it is told of that alone (PW5003).
#[test]
fn a_page_is_held_to_what_it_is_given() {
    let path = |file: &str| format!("{}/../../packages/{file}", env!("CARGO_MANIFEST_DIR"));
    let program = |src: String| {
        let library = [
            "pw-platform-web/capability.pw",
            "pw-platform-web/context.pw",
        ];
        let mut program: Vec<_> = (library.iter().map(|f| path(f)))
            .map(|f| (f.clone(), std::fs::read_to_string(&f).expect(&f)))
            .collect();
        program.push(("t.pw".to_string(), src));
        let found = check_sources(&program).into_iter();
        let found = found
            .filter(|(name, _)| name == "t.pw")
            .flat_map(|(_, ds)| ds);
        found.map(|d| (d.code, d.message)).collect::<Vec<_>>()
    };
    let given = |says: &str| {
        let mut found = program(format!(
            "module t\n\nimport capability.{{ User, UserId }}\n\n\
             page P(who: User<UserId>) {{\n    {says}\n    view {{ {SHOWN} }}\n}}\n"
        ));
        found.retain(|(code, _)| *code == "PW5057");
        found.into_iter().map(|(_, said)| said).collect::<Vec<_>>()
    };
    assert_eq!(given("privacy User"), Vec::<String>::new());
    let says = "`P` says `privacy Public`, and holds User<UserId> from its parameter `who`";
    assert_eq!(given("privacy Public"), [says]);
    let shown = program(
        "module t\n\nimport capability.{ Payments, Secret }\n\n\
         query Key(n: Int) -> Secret<Payments> { Secret(\"\") }\n\n\
         page P() {\n    route \"/p\"\n    privacy Public\n    \
         view { <title>a</title><p>{query Key(1)}</p> }\n}\n"
            .to_string(),
    );
    let codes: Vec<_> = shown.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, ["PW5003"], "{shown:?}");
}
