//! A fragment kept for everyone holds no one reader's value (ADR-0481).
//!
//! `partition public` with `{query Cart(1)}` in the `view` checked clean, and so did a
//! view, a call and a parameter that brought the same. PW5101 read what a
//! materialization says that it depends on, and what its value reads, and not its markup.

use pw_core::check::check_sources;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in ["packages/pw-std", "packages/pw-platform-web"] {
        let entries = std::fs::read_dir(root.join(d)).unwrap_or_else(|e| panic!("{d}: {e}"));
        let mut paths: Vec<_> = entries.map(|e| e.expect("an entry").path()).collect();
        paths.retain(|p| p.extension().is_some_and(|x| x == "pw"));
        paths.sort();
        for p in paths {
            let text = std::fs::read_to_string(&p).expect("a source");
            out.push((p.display().to_string(), text));
        }
    }
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

const READ: &str = "module t

import capability.{ Organization, OrganizationId, Payments, Secret, Session, SessionId }
import capability.{ User, UserId }

type Carts = Carts { count: Int }

session query Cart(n: Int) -> Int { n }

user query Mine(n: Int) -> Int { n }

public query Menu(id: String) -> String { id }

fn who() -> User<UserId> !{ } { todo }

fn key() -> Secret<Payments> !{ } { todo }

fn carts(n: Int) -> Int { Cart(n) }

fn seats() -> Organization<OrganizationId> !{ } { todo }

fn basket(n: Int) -> Int !{ session.read }
    host \"store:data/carts#basket\"

fn visits() -> Int !{ database.read<Carts> }
    host \"store:data/carts#visits\"

fn sum_of(who: User<UserId>) -> Int !{ session.read }
    host \"store:data/carts#sum\"

fn seen(n: Int) -> () !{ session.read }
    host \"store:data/carts#seen\"

fn token() -> Secret<Payments> !{ session.read }
    host \"store:data/carts#token\"

fn orders(key: Secret<Payments>) -> Int !{ secret.read }
    host \"store:data/orders#count\"

view Shown() { <b>{query Cart(1)}</b> }

view Around() { <Shown /> }

view Plain(id: String) { <b>{query Menu(id)}</b> }
";

/// Each error of a materialization `M`: its code, what it underlines, what it says, and
/// what to do.
fn told(params: &str, clauses: &str, body: &str) -> Vec<[String; 4]> {
    of_a_source(&format!(
        "{READ}\nmaterialize M({params}) {{\n    placement origin\n    {clauses}\n    {body}\n}}\n"
    ))
}

fn of_a_source(src: &str) -> Vec<[String; 4]> {
    let found = check_sources(&sources(src)).into_iter();
    let found = found.filter(|(n, _)| n == "t.pw").flat_map(|(_, ds)| ds);
    found
        .map(|d| {
            let help = d.repairs.first().map(|r| r.description.clone());
            let at = src[d.primary_span].to_string();
            [d.code.to_string(), at, d.message, help.unwrap_or_default()]
        })
        .collect()
}

fn keeps(what: &str, label: &str) -> String {
    format!("`M` is materialized into a shared entry and keeps {what}, which is {label}")
}

/// **Whatever brings a reader's value to a shared fragment is told**, at the clause that
/// shares it, by its name, with whose it is.
#[test]
fn a_shared_fragment_keeps_no_readers_value() {
    let session = "Session<SessionId>";
    for (body, what, label) in [
        ("view { <p>{query Cart(1)}</p> }", "`Cart`", session),
        (
            "let c = query Cart(1)\n    view { <p>{c}</p> }",
            "`c`",
            session,
        ),
        ("view { <Shown /> }", "what `<Shown>` shows", session),
        (
            "view { <p><Around /></p> }",
            "what `<Around>` shows",
            session,
        ),
        (
            "let w = who()\n    view { <p>a</p> }",
            "`who`",
            "User<UserId>",
        ),
        // A function that reads it, and answers a number.
        ("view { <p>{carts(1)}</p> }", "`carts`", session),
        // One that the host answers, and whose row alone says that it reads the session.
        (
            "let b = basket(1)\n    view { <p>{b}</p> }",
            "`basket`",
            session,
        ),
        // No key names an organization here, as a shared cache's may (ADR-0128).
        (
            "let s = seats()\n    view { <p>a</p> }",
            "`seats`",
            "Organization<OrganizationId>",
        ),
        // Beside what anybody may see, the one that nobody else may is named.
        (
            "view { <p>{query Menu(id)}</p><Plain id={id} /><Shown /> }",
            "what `<Shown>` shows",
            session,
        ),
    ] {
        let help = format!(
            "materialize `M` with `partition private`, or leave {what} out of `M` and read it in the page"
        );
        let expected = [["PW5101", "partition public", &keeps(what, label), &help]];
        assert_eq!(
            told("id: String", "partition public", body),
            expected,
            "{body}"
        );
    }
    // Its parameter, which each entry is found by.
    let help =
        "materialize `M` with `partition private`, or give `M` a parameter that is no reader's";
    let said = keeps("its parameter `s`", session);
    let of_a_parameter = told(
        "s: Session<SessionId>",
        "partition public",
        "view { <p>a</p> }",
    );
    assert_eq!(
        of_a_parameter,
        [["PW5101", "partition public", &said, help]]
    );
}

/// **And a value that is kept, as markup is.** No page reads a private one that makes a
/// value (ADR-0277), so the help does not say to make it one. A secret is nobody's to keep,
/// and is told before a reader's value beside it.
#[test]
fn a_shared_value_keeps_none_either() {
    let of = |makes: &str, result: &str| {
        let src = format!(
            "{READ}\ntype Who = Who {{ who: User<UserId> }}\n\n\
             type Kept = Kept {{ key: Secret<Payments> }}\n\n\
             materialize M(id: String) -> {result} {{\n    placement origin\n    \
             partition public\n    {makes}\n}}\n"
        );
        of_a_source(&src)
    };
    let help = "leave `who` out of `M` and read it in the page";
    let said = keeps("`who`", "User<UserId>");
    let who = of("Who { who: who() }", "Who");
    assert_eq!(who, [["PW5101", "partition public", &said, help]]);
    let help = "keep in `M` what the secret fetched, and not the secret";
    let said = keeps("`key`", "Secret<Payments>");
    let key = of("Kept { key: key() }", "Kept");
    assert_eq!(key, [["PW5101", "partition public", &said, help]]);
    let beside = of("let u = who()\n    Kept { key: key() }", "Kept");
    assert_eq!(beside, [["PW5101", "partition public", &said, help]]);
    // A reader's own key, from the session: it is not kept, and what it fetches is theirs.
    let help = "leave `token` out of `M` and read it in the page";
    let said = keeps("`token`", "Session<SessionId>");
    let fetched = of("orders(token())", "Int");
    assert_eq!(fetched, [["PW5101", "partition public", &said, help]]);
    // What nothing is read for, and its own type says.
    let help = "have `M` answer what any reader may see";
    let said = keeps("what it answers", "User<UserId>");
    let typed = of("todo", "User<UserId>");
    let typed: Vec<_> = typed.iter().filter(|t| t[0] == "PW5101").collect();
    assert_eq!(typed, [&["PW5101", "partition public", &said, help]]);
    // One that is only used is not kept.
    let used = of("let k = key()\n    id", "String");
    assert!(!used.iter().any(|t| t[0] == "PW5101"), "{used:?}");
}

/// **What anybody may see is kept for everyone**, and a reader's own for that reader.
#[test]
fn what_is_public_or_kept_apart_is_right() {
    for (clauses, body) in [
        ("partition public", "view { <p>a</p> }"),
        (
            "partition public",
            "view { <p>{query Menu(id)}</p><Plain id={id} /> }",
        ),
        // The host's own number, which no session is read for.
        (
            "partition public",
            "let v = visits()\n    view { <p>{v}</p> }",
        ),
        ("partition private", "view { <p>{query Cart(1)}</p> }"),
        ("partition private", "view { <Shown /> }"),
    ] {
        let found = told("id: String", clauses, body);
        assert_eq!(found, Vec::<[String; 4]>::new(), "{clauses}: {body}");
    }
}

/// **Each brings its own**: of a session's and a user's, the first is told, as a session's
/// alone; and one shared materialization is told whatever is told of another.
#[test]
fn each_is_told_of_its_own() {
    let both = told(
        "id: String",
        "partition public",
        "view { <p>{query Cart(1)}</p><p>{query Mine(1)}</p> }",
    );
    let said = keeps("`Cart`", "Session<SessionId>");
    let messages: Vec<_> = both.iter().map(|t| &t[2]).collect();
    assert_eq!(messages, [&said]);
    let of_two = of_a_source(&format!(
        "{READ}\nmaterialize First(id: String) {{\n    placement origin\n    \
         partition public\n    depends_on Cart(1)\n    view {{ <p>a</p> }}\n}}\n\n\
         materialize M(id: String) {{\n    placement origin\n    partition public\n    \
         view {{ <p>{{query Cart(1)}}</p> }}\n}}\n"
    ));
    let at: Vec<_> = of_two.iter().map(|t| (&t[0][..], &t[1][..])).collect();
    let expected = [
        ("PW5101", "depends_on Cart(1)"),
        ("PW5101", "partition public"),
    ];
    assert_eq!(at, expected, "{of_two:?}");
}

/// **Once**: what it says that it depends on is told there (ADR-0118), and not again.
#[test]
fn what_it_depends_on_is_told_once() {
    let found = told(
        "id: String",
        "partition public\n    depends_on Cart(1)",
        "view { <p>{query Cart(1)}</p> }",
    );
    let of_markup: Vec<_> = found.iter().map(|t| (&t[1][..], &t[3][..])).collect();
    let help = "materialize `M` with `partition private`, or drop the dependency on `Cart` and \
                read it per reader";
    assert_eq!(of_markup, [("depends_on Cart(1)", help)], "{found:?}");
    // And a query that its value reads, which the resource graph tells.
    let found = of_a_source(&format!(
        "{READ}\nmaterialize M(id: String) -> Int {{\n    placement origin\n    \
         partition public\n    query Cart(1)\n}}\n"
    ));
    let of_a_value: Vec<_> = found.iter().map(|t| (&t[2][..], &t[3][..])).collect();
    let said = "`M` is materialized into a shared entry and depends on `Cart`, which is \
                declared `session`";
    // No page reads a private one that makes a value (ADR-0277).
    let help = "drop the dependency on `Cart` and read it per reader";
    assert_eq!(of_a_value, [(said, help)]);
}

/// **What the host reads of the session is the session's**, in a shared cache as in a
/// shared fragment, where the function's own types say nothing of whose it is. Where what it
/// is given says, it is that.
#[test]
fn what_the_host_reads_of_the_session_is_the_sessions() {
    let cached = |makes: &str| {
        let src = format!(
            "{READ}\npublic query Q(id: String) -> Int\n    cache shared\n    \
             key id\n    freshness 5.seconds\n{{ {makes} }}\n"
        );
        let found = of_a_source(&src).into_iter();
        let found = found.map(|[code, _, message, _]| format!("{code} {message}"));
        found.collect::<Vec<_>>()
    };
    let says = |label: &str| vec![format!("PW5001 `Q` is {label} and declares a shared cache")];
    assert_eq!(cached("basket(1)"), says("Session<SessionId>"));
    assert_eq!(cached("sum_of(who())"), says("User<UserId>"));
    assert_eq!(cached("visits()"), Vec::<String>::new());
    // One that answers nothing keeps nothing.
    assert_eq!(cached("seen(1)\n    1"), Vec::<String>::new());
    // And no session is there to read where a page is made at build.
    let built = of_a_source(&format!(
        "{READ}\npage P {{\n    route \"/p\"\n    placement build\n    \
         view {{ <title>a</title><p>{{basket(1)}}</p> }}\n}}\n"
    ));
    let built: Vec<_> = built.iter().map(|t| &t[2][..]).collect();
    let said = "`P` cannot run in any world: it holds Session<SessionId>";
    assert_eq!(built, [said]);
}

/// **Whose it is, the first to read it may say.** The host finds a user by the session, so
/// what a `user query` makes of that is the user's, and its page's `privacy User` is true.
#[test]
fn what_the_host_reads_is_whose_its_reader_says() {
    let shown = |query: &str| {
        let found = of_a_source(&format!(
            "{READ}\n{query}\n\npage P(id: String) {{\n    route \"/p/{{id}}\"\n    \
             privacy User\n    let n = query N(id)\n    \
             view {{ <title>a</title><p>{{n}}</p> }}\n}}\n"
        ));
        let messages = found.into_iter().map(|[_, _, message, _]| message);
        messages.collect::<Vec<_>>()
    };
    let none = Vec::<String>::new();
    let by_a_call = "(id: String) -> Int !{ session.read } { basket(1) }";
    let by_a_user_fn = "user fn theirs() -> Int !{ session.read }\n    \
                        host \"store:data/carts#theirs\"\n\n\
                        query N(id: String) -> Int !{ session.read } { theirs() }";
    assert_eq!(shown(&format!("user query N{by_a_call}")), none);
    assert_eq!(shown(by_a_user_fn), none);
    // One that says nothing leaves it the session's, and so to each that reads that.
    let said = ["`P` says `privacy User`, and holds Session<SessionId> from `N`"];
    assert_eq!(shown(&format!("query N{by_a_call}")), said);
}
