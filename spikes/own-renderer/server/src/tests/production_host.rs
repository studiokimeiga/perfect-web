//! **What a production deployment refuses, and what it serves** (ADR-0396),
//! over a real connection. What the binary does with its environment is
//! `tests/production.rs`'s.

use super::device_store::served;
use super::prerender::{asked, get, header, status};
use super::*;
use crate::identity::{Deployment, Identity, SessionKeys};

/// A page the build marks, one a query fills, one at `/menu`, where the
/// development server has a route of its own, and one that sends a command
/// only a signed-in reader may.
const APP: &str = "module t\n\n\
predicate SignedIn\n    says \"Sign in to send.\"\n\n\
opaque type InteractionId = String\n\n\
public query Greeting() -> String !{} {\n    \"hello\"\n}\n\n\
command send(text: String) -> Result<Int, String>\n    requires SignedIn\n    \
idempotent_by InteractionId\n{\n    Ok(1)\n}\n\n\
page Home() {\n    route \"/\"\n\n    signal count: Int = 0\n\n    view {\n        \
<title>Home</title>\n        \
<button type=\"button\" on:press={() => count = count + 1}>{count}</button>\n    }\n}\n\n\
page Bound() {\n    route \"/bound\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Bound</title>\n        <p>{greeting}</p>\n    }\n}\n\n\
page Menu() {\n    route \"/menu\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Our menu</title>\n        <p>{greeting}</p>\n    }\n}\n\n\
page Sends() {\n    route \"/sends\"\n    cache private\n\n    view {\n        <title>Sends</title>\n        \
{#if SignedIn}<button type=\"button\" \
on:press={() => match send(\"a\") { Ok(_) => (), Err(_) => () }}>Send</button>{/if}\n    \
}\n}\n";

/// [`APP`]'s build as its packaging delivers it, with a runtime beside it.
fn packaged() -> Served {
    let mut s = served(APP);
    std::fs::write(s.dist.join("delivery.json"), "{\"versioned\": true}").expect("written");
    std::fs::write(s.dist.join("pw-runtime.mjs"), "export {}").expect("written");
    let (dist, artifacts, build) = (s.dist.clone(), s.artifacts.clone(), s.build_id.clone());
    s.server.delivery = Delivery::of(&dist, &artifacts, &build);
    s
}

/// [`packaged`], served as a production deployment that has no sign-in.
fn deployed() -> Served {
    let mut s = packaged();
    s.server.production = true;
    s.identity.use_no_sign_in();
    s
}

fn post(s: &Server, path: &str, body: &str) -> (String, Vec<u8>) {
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\nSec-Fetch-Site: same-origin\r\n\
         pw-interaction: i-1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    asked(s, &format!("{head}{body}"))
}

#[test]
fn a_production_deployment_serves_its_programs_routes() {
    let s = deployed();
    let handler = s
        .handler_identities()
        .into_iter()
        .next()
        .expect("a handler");
    let module = s.handler_module(&handler);
    std::fs::create_dir_all(module.parent().expect("a directory")).expect("made");
    std::fs::write(&module, "export {}").expect("written");
    for (path, holds) in [
        ("/", "<title>Home</title>"),
        ("/bound?from=here", "<title>Bound</title>"),
        ("/menu", "<title>Our menu</title>"),
        ("/pw-runtime.mjs", "export {}"),
        ("/pw-handlers", handler.as_str()),
        (&format!("/handler/{handler}.mjs?b=1"), "export {}"),
    ] {
        let (head, body) = get(&s, path, "");
        assert_eq!(status(&head), "200", "{path}: {head}");
        assert!(String::from_utf8_lossy(&body).contains(holds), "{path}");
    }
    // Its command is its own to refuse.
    let (head, body) = post(&s, "/command/t.send", "[\"a\"]");
    let said = String::from_utf8_lossy(&body);
    assert_eq!(status(&head), "403", "{head}\n{said}");
    assert!(said.contains("\"refused\":\"SignedIn\""), "{said}");
}

/// An answer that names no session, and that no cache keeps.
fn is_no_ones(head: &str) {
    assert_eq!(header(head, "set-cookie"), None, "{head}");
    assert_eq!(
        header(head, "cache-control"),
        Some("private, no-store"),
        "{head}"
    );
}

/// A build's own files, its images and fonts among them, each as what it is
/// and asked for again before it is used; and none of what the compiler said
/// to the host.
#[test]
fn it_serves_the_files_its_build_sends_a_browser() {
    let mut s = packaged();
    let files = [
        ("logo.svg", "image/svg+xml"),
        ("photo.png", "image/png"),
        ("photo.jpg", "image/jpeg"),
        ("photo.webp", "image/webp"),
        ("photo.avif", "image/avif"),
        ("moving.gif", "image/gif"),
        ("favicon.ico", "image/x-icon"),
        ("text.woff2", "font/woff2"),
        ("text.woff", "font/woff"),
        ("robots.txt", "text/plain; charset=utf-8"),
        ("app.webmanifest", "application/manifest+json"),
        ("app.css", "text/css; charset=utf-8"),
    ];
    let not_sent = ["contracts.json", "photo.png.br", "notes.md", "build-id"];
    for name in files.iter().map(|(name, _)| *name).chain(not_sent) {
        std::fs::write(s.dist.join(name), name).expect("written");
    }
    let (dist, artifacts, build) = (s.dist.clone(), s.artifacts.clone(), s.build_id.clone());
    s.server.delivery = Delivery::of(&dist, &artifacts, &build);
    s.server.production = true;
    s.identity.use_no_sign_in();
    for (name, mime) in files {
        let (head, body) = get(&s, &format!("/{name}"), "");
        assert_eq!(
            (status(&head), &body[..]),
            ("200", name.as_bytes()),
            "{head}"
        );
        assert_eq!(header(&head, "content-type"), Some(mime), "{name}");
        assert_eq!(header(&head, "set-cookie"), None, "{name}");
        assert_eq!(
            header(&head, "cache-control"),
            Some("public, no-cache"),
            "{name}"
        );
    }
    for name in not_sent {
        let (head, _) = get(&s, &format!("/{name}"), "");
        assert_eq!(status(&head), "404", "{name}");
        is_no_ones(&head);
    }
}

/// Two pages that are at any path of one or two parts.
const ANYWHERE: &str = "module t\n\n\
page One(slug: String) {\n    route \"/{slug}\"\n\n    view {\n        \
<title>One</title>\n        <p>{slug}</p>\n    }\n}\n\n\
page Two(user: String, post: String) {\n    route \"/{user}/{post}\"\n\n    view {\n        \
<title>Two</title>\n        <p>{user} {post}</p>\n    }\n}\n";

/// A page at `/{slug}` is at neither a development server's route nor one of
/// the platform's, by any method: it had opened each of them again, a test's
/// clock among them.
#[test]
fn a_page_anywhere_is_not_where_the_hosts_routes_are() {
    let mut s = served(ANYWHERE);
    s.identity.use_no_sign_in();
    s.server.production = true;
    // Nor is it where the build has a file, which its own pages may name.
    std::fs::write(s.dist.join("app.css"), "a file").expect("a stylesheet");
    let (dist, artifacts, build) = (s.dist.clone(), s.artifacts.clone(), s.build_id.clone());
    for is_production in [false, true] {
        s.server.production = is_production;
        if is_production {
            std::fs::write(dist.join("delivery.json"), "{\"versioned\": true}").expect("written");
            s.server.delivery = Delivery::of(&dist, &artifacts, &build);
        }
        let (head, body) = get(&s, "/app.css", "");
        assert_eq!(
            (status(&head), &body[..]),
            ("200", &b"a file"[..]),
            "{head}"
        );
        let (head, body) = get(&s, "/other.css", "");
        let title = "<title>One</title>";
        assert!(String::from_utf8_lossy(&body).contains(title), "{head}");
    }
    let is_at = |path: &str, title: &str| {
        let (head, body) = get(&s, path, "");
        assert_eq!(status(&head), "200", "{path}: {head}");
        let title = format!("<title>{title}</title>");
        assert!(String::from_utf8_lossy(&body).contains(&title), "{path}");
    };
    for path in [
        "/menu",
        "/menu-entry",
        "/delivery.json",
        "/bench",
        "/payments",
    ] {
        is_at(path, "One");
    }
    for path in [
        "/page/t.One~ui",
        "/page/x",
        "/stream/live",
        "/payments/history",
    ] {
        is_at(path, "Two");
    }
    let hosts = [
        "/metrics",
        "/StorePage.html",
        "/bench/clock",
        "/bench/clock?advance=1",
        "/bench/records",
        "/bench/order",
        "/bench/none",
        "/command/menu",
        "/command/none",
        "/dev-idp/authorize",
        production::WEBHOOK,
        "/_pw/none",
        "/%zz",
        "/%zz/a",
    ];
    for path in hosts {
        for (head, _) in [get(&s, path, ""), post(&s, path, "[]")] {
            assert_eq!(status(&head), "404", "{path}: {head}");
            is_no_ones(&head);
        }
    }
    // The build's modules are the host's to have, or not.
    for under in production::MODULES {
        let (head, _) = get(&s, &format!("{under}none.mjs"), "");
        assert_eq!(status(&head), "404", "{under}: {head}");
        is_no_ones(&head);
    }
    let (head, _) = post(&s, "/anywhere", "");
    assert_eq!(status(&head), "404", "a page is asked for by GET: {head}");
    is_no_ones(&head);
    s.server.production = false;
    let (head, body) = get(&s, "/metrics", "");
    let said = String::from_utf8_lossy(&body);
    assert!(
        status(&head) == "200" && !said.contains("<title>"),
        "in development: {said}"
    );
}

/// What it answers itself, by the one method each is asked for with.
#[test]
fn it_serves_what_a_page_and_its_runtime_ask_for() {
    let s = served_feed();
    let serves = |method: &str, route: &str| production::serves(&s, method, route);
    let modules = production::MODULES.map(|under| ("GET", under));
    let uploads = [("POST", "/uploads/post-image"), ("GET", "/images/none")];
    for (method, route) in production::PLATFORM
        .into_iter()
        .chain(modules)
        .chain(uploads)
    {
        assert!(serves(method, route), "{method} {route}");
    }
    let once = production::PLATFORM.into_iter().chain(modules);
    for (method, route) in once {
        let other = if method == "GET" { "POST" } else { "GET" };
        assert!(!serves(other, route), "{other} {route}");
        assert!(!serves("PUT", route), "PUT {route}");
    }
    // A provider's word, where there is a provider.
    assert!(!serves("POST", production::WEBHOOK));
    assert!(s.payments.set(payments::unreachable()).is_ok(), "set once");
    assert!(serves("POST", production::WEBHOOK));
    assert!(!serves("GET", production::WEBHOOK));
}

/// Each answered by a development server: in production it is not there, and
/// no session is made for whoever asks.
#[test]
fn it_has_nothing_of_the_development_servers() {
    let mut s = deployed();
    let page = "/page/t.Bound~ui";
    for path in [
        "/bench/clock",
        "/bench/calls",
        "/bench/records",
        "/metrics",
        "/menu-entry",
        "/StorePage.html",
        "/delivery.json",
        "/dev-idp/authorize",
        "/sign-out",
        "/%zz",
        page,
    ] {
        let (head, body) = get(&s, path, "");
        assert_eq!(
            (status(&head), &body[..]),
            ("404", &b"not found"[..]),
            "{path}"
        );
        is_no_ones(&head);
    }
    for path in [
        "/bench/clock?advance=1",
        "/bench/fault?operation=pw:host/session%23read&how=fail",
        "/command/menu",
        "/command/none",
        "/payments/webhook",
        "/_pw/health",
        "/",
    ] {
        let (head, _) = post(&s, path, "[]");
        assert_eq!(status(&head), "404", "{path}: {head}");
        is_no_ones(&head);
    }
    s.server.production = false;
    for path in ["/bench/clock", "/metrics", "/delivery.json", page] {
        assert_eq!(
            status(&get(&s, path, "").0),
            "200",
            "{path}, in development"
        );
    }
}

#[test]
fn it_says_that_it_serves_and_names_no_one() {
    let (head, body) = get(&deployed(), "/_pw/health", "");
    assert_eq!((status(&head), &body[..]), ("200", &b"serving"[..]));
    is_no_ones(&head);
}

#[test]
fn a_sign_in_where_there_is_none_is_said() {
    let s = deployed();
    for path in ["/sign-in", "/sign-up", "/sign-in/callback?state=a&code=b"] {
        let (head, body) = get(&s, path, "");
        assert_eq!(status(&head), "404", "{path}: {head}");
        let said = String::from_utf8_lossy(&body);
        assert!(said.contains("There is no sign-in here."), "{path}: {said}");
    }
}

/// Why it failed is its operator's to read: a page, one that asks nothing,
/// and one that moves nowhere. A command's is `feed_pg`'s, where a database
/// refuses one.
#[test]
fn a_reader_is_told_what_failed_and_not_why() {
    let mut s = deployed();
    // Nothing answers its query, and nothing writes its first page.
    s.server.components.remove("t.Greeting").expect("the query");
    s.server.templates.retain(|t| !t.name.contains("Home"));
    let mut moves = redirects::served_with(redirects::permanent);
    let mut told = |production: bool| {
        s.server.production = production;
        moves.server.production = production;
        let answers = [
            get(&s, "/bound", ""),
            get(&s, "/", ""),
            get(&moves, "/word/same", ""),
        ];
        answers.map(|(head, body)| {
            assert!(["404", "500", "503"].contains(&status(&head)), "{head}");
            String::from_utf8_lossy(&body).to_string()
        })
    };
    assert_eq!(
        told(true),
        [
            "`Bound` cannot be shown",
            "`t.Home~ui` cannot be shown",
            "`kiokun.site.WordPage~ui` cannot be moved",
        ]
    );
    let [shown, asks_nothing, moved] = told(false);
    assert!(shown.starts_with("`Bound` cannot be shown: "), "{shown}");
    assert!(
        asks_nothing.starts_with("`t.Home~ui` cannot be shown: "),
        "{asks_nothing}"
    );
    assert!(moved.contains("moves `same` to itself"), "{moved}");
}

/// A page whose one region comes when its query does.
const STREAMED: &str = "module t\n\n\
public query Late() -> Result<String, String>\n    delivery streamed\n    \
timeout  3.seconds\n{\n    Ok(\"late\")\n}\n\n\
page Waits() {\n    route \"/\"\n\n    view {\n        <title>Waits</title>\n        \
<stream query={Late()}>\n            <placeholder><p>Soon</p></placeholder>\n            \
<ready as={said}><p>{said}</p></ready>\n            \
<failed><p>Not now</p></failed>\n        </stream>\n    }\n}\n";

/// What no reader is told at all is in the log: a region that did not come,
/// a query that was not read again, and a page that is no longer current.
#[test]
fn what_failed_is_in_the_log_whoever_was_told() {
    let logged = |what: &str| {
        let logged = production::logged();
        logged.iter().any(|line| line.starts_with(what))
    };
    let mut s = served(STREAMED);
    s.server.components.remove("t.Late").expect("the query");
    let (_, body) = get(&s, "/", "");
    let said = String::from_utf8_lossy(&body);
    assert!(said.contains("Not now"), "{said}");
    assert!(
        logged("`t.Late` was not answered"),
        "a region that did not come"
    );

    let (head, body) = get(&s, "/pw-read?binding=none&seq=1&doc=1&key=%7B%7D", "");
    assert_eq!((status(&head), &body[..]), ("400", &b"{}"[..]));
    assert!(
        logged("a query was not read again"),
        "a query not read again"
    );
    pw_table_postgres::note_failure("53300");
    s.unshowable(&("no one's".to_string(), 1), "PostgreSQL 53300: canary-1");
    assert!(
        logged("an open page cannot be kept current: the database has no room"),
        "a page not kept current"
    );
    let logged = production::logged();
    assert!(
        !logged.iter().any(|line| line.contains("canary-1")),
        "{logged:?}"
    );
}

/// A page whose progress is what nothing divides, and a command that stops
/// where it is sent nothing to divide by.
const DIVIDES: &str = "module t\n\n\
opaque type InteractionId = String\n\n\
public query Parts() -> Int !{} {\n    0\n}\n\n\
command divide(by: Int) -> Result<Int, String>\n    requires Anyone\n    \
idempotent_by InteractionId\n{\n    Ok(100 / by)\n}\n\n\
page Divided() {\n    route \"/\"\n\n    let parts = query Parts()\n\n    \
view {\n        <title>Divided</title>\n        <progress value={100 / parts}></progress>\n        \
<button type=\"button\" \
on:press={() => match divide(1) { Ok(_) => (), Err(_) => () }}>Divide</button>\n    \
}\n}\n";

/// **What stopped is said**: a page an attribute of which cannot be computed is
/// answered, as one whose text cannot, and a command that did not commit is
/// named, as one that did is not, nor one its reader may not send.
#[test]
fn a_page_and_a_command_that_stop_are_in_the_log() {
    let said = |what: &str| {
        let logged = production::logged();
        logged.iter().filter(|line| line.starts_with(what)).count()
    };
    let mut s = served(DIVIDES);
    s.server.production = true;
    s.identity.use_no_sign_in();
    let (head, body) = get(&s, "/", "");
    assert_eq!(status(&head), "503", "{head}");
    assert_eq!(String::from_utf8_lossy(&body), "`Divided` cannot be shown");
    assert_eq!(said("`Divided` cannot be shown"), 1, "its page");

    let (head, body) = post(&s, "/command/t.divide", "[0]");
    assert_eq!(status(&head), "202", "{head}");
    assert_eq!(&body[..], &br#"{"committed":false}"#[..]);
    assert_eq!(said("`t.divide` did not commit"), 1, "its command");
    post(&s, "/command/t.divide", "[1]");
    assert_eq!(said("`t.divide` did not commit"), 1, "one that did");
    let (head, _) = post(&deployed(), "/command/t.send", "[\"a\"]");
    assert_eq!(status(&head), "403", "{head}");
    assert_eq!(said("`t.send`"), 0, "its reader's to know, who may not");
}

/// How a database failed is said in words of the host's own, and nothing of
/// what it said; a failure of anything else is what failed alone.
#[test]
fn the_log_says_how_a_database_failed_and_none_of_its_words() {
    for code in [
        "", "08006", "23505", "42P01", "40001", "53300", "57014", "P0001",
    ] {
        pw_table_postgres::note_failure(code);
    }
    let line = |what: &str, why: &str| {
        production::log(what, why);
        let logged = production::logged();
        let line = logged
            .iter()
            .rev()
            .find(|line| line.starts_with("canary-2"));
        line.expect("a line").to_string()
    };
    for (why, how) in [
        ("PostgreSQL: error connecting to server", "was not reached"),
        ("PostgreSQL 08006: x", "connection was lost"),
        (
            "the cart: PostgreSQL 23505: a@b.example is taken",
            "refused a value",
        ),
        ("PostgreSQL 42P01: x", "does not have what was asked for"),
        ("PostgreSQL 40001: x", "another transaction"),
        ("PostgreSQL 53300: x", "no room"),
        ("PostgreSQL 57014: x", "stopped"),
        ("PostgreSQL P0001: x", "the database refused it"),
    ] {
        let line = line("canary-2", why);
        assert!(line.contains(how) && !line.contains(why), "{why}: {line}");
        assert!(!line.contains("a@b.example"), "{line}");
    }
    let said = line(
        "canary-2
forged",
        "`a@b.example` is no address",
    );
    assert_eq!(said, "canary-2 forged");
    // What a failure looks like is a reader's to write: no database failed so.
    let said = line(
        "canary-2",
        "`PostgreSQL 53100: ` is no word, nor PostgreSQL 53",
    );
    assert_eq!(said, "canary-2");
}

/// Every route the server answers itself is one no program may declare
/// (PW7001), or yields to the program's; and what the compiler refuses is
/// what the server keeps from a page that is anywhere.
#[test]
fn each_route_of_the_servers_own_is_reserved() {
    assert_eq!(production::RESERVED, pw_core::reserved::RESERVED);
    let yields = ["/menu", "/menu-entry", "/page/"];
    let source = include_str!("../main.rs");
    let source = &source[..source.find("\nmod tests {").expect("the server's own part")];
    let literal = routes_named_in(source);
    for known in [
        "/bench/clock",
        "/metrics",
        "/stream",
        "/bundle/",
        "/StorePage.html",
    ] {
        assert!(literal.iter().any(|r| r == known), "{literal:?}");
    }
    let platform = production::PLATFORM.map(|(_, route)| route);
    let own = [production::WEBHOOK, accounts::DEV_AUTHORIZE].into_iter();
    let own = own.chain(platform).chain(production::MODULES);
    let own = own.map(str::to_string).chain(literal);
    for route in own.filter(|route| !yields.contains(&route.as_str())) {
        assert!(
            pw_core::reserved::reserved_by(&route).is_some(),
            "a program may declare `{route}`, which the server answers itself"
        );
    }
}

/// **Nothing a server does once it serves writes a line of its own**: each
/// goes through the log, which keeps a failure's words out ([`production::log`],
/// [`production::say`]). What `main` says as it starts is whoever starts it's
/// to read, and a trace is asked for by name (`PW_TRACE`).
#[test]
fn every_line_a_server_writes_goes_through_its_log() {
    fn files(at: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(at).expect("the server's source") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                files(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    files(&src, &mut found);
    found.retain(|path| !path.starts_with(src.join("tests")));
    let mut writes = Vec::new();
    for path in &found {
        let source = std::fs::read_to_string(path).expect("a source file");
        let own = source.split("mod tests {\n").next().unwrap_or_default();
        let mut of = "";
        for line in own.lines() {
            // The item a line is in: a function, or one of an `impl`.
            let item = line.trim_start().trim_start_matches("pub(crate) ");
            if let Some(name) = item.trim_start_matches("pub ").strip_prefix("fn ") {
                of = name.split(['(', '<']).next().unwrap_or_default();
            }
            let says = ["println!(", "eprint!(", "dbg!(", "stderr()", "stdout()"];
            if says.iter().any(|by| item.contains(by)) && !item.starts_with("//") {
                writes.push(format!(
                    "{}: {of}",
                    path.strip_prefix(&src).expect("under src").display()
                ));
            }
        }
    }
    writes.sort();
    writes.dedup();
    assert!(found.len() > 25, "{found:?}");
    assert_eq!(
        writes,
        [
            // No server: what an operator runs, which answers them in their own
            // terminal (ADR-0454). Nothing of it is in a host.
            "bin/pleris-operate.rs: main",
            "main.rs: main",
            "main.rs: trace",
            "production.rs: refuse",
            "production.rs: say"
        ]
    );
}

/// The routes a match arm or a prefix names in `source`.
fn routes_named_in(source: &str) -> Vec<String> {
    let openings = [
        "(\"GET\", \"",
        "(\"POST\", \"",
        "route.starts_with(\"",
        "strip_prefix(\"/",
    ];
    let mut routes = Vec::new();
    for opening in openings {
        for (at, _) in source.match_indices(opening) {
            let start = at + opening.len() - usize::from(opening.ends_with('/'));
            let end = source[start..].find('"').map_or(start, |n| start + n);
            routes.push(source[start..end].to_string());
        }
    }
    routes.retain(|route| route.len() > 1 && route.starts_with('/'));
    routes
}

fn stated(origin: &str, session_keys: Option<SessionKeys>) -> Deployment {
    Deployment {
        development: false,
        origin: origin.to_string(),
        session_keys,
    }
}

/// Why a deployment of `program` at `deployment` may not start, `said` stated
/// beside no sign-in.
fn refused_at(program: &Served, deployment: &Deployment, said: &[(&str, &str)]) -> Vec<String> {
    let said = |name: &str| {
        let stated = said.iter().chain(&[("PW_IDENTITY", "none")]);
        let mut stated = stated.filter(|(n, _)| *n == name);
        stated.next().map(|(_, value)| value.to_string())
    };
    production::refused(deployment, (&program.dist, &program.artifacts), &said)
}

/// [`refused_at`], at an origin of its own, with a key.
fn refused(program: &Served, said: &[(&str, &str)]) -> Vec<String> {
    let deployment = stated("https://a.example", Some(SessionKeys::made()));
    refused_at(program, &deployment, said)
}

/// That `refused` is a reason for each of `names`, and no other.
fn is_for(refused: &[String], names: &[&str]) {
    let has = refused
        .iter()
        .zip(names)
        .all(|(why, name)| why.contains(name));
    assert!(
        has && refused.len() == names.len(),
        "{names:?}: {refused:?}"
    );
}

/// The deployment, its settings, its program and its build, each at fault.
#[test]
fn a_production_deployment_is_refused_for_every_reason_at_once() {
    let sound = packaged();
    is_for(&refused(&sound, &[]), &[]);
    is_for(
        &refused_at(&sound, &stated("https://a.example", None), &[]),
        &["PW_SESSION_KEYS"],
    );
    let said = [
        ("PW_FEED_TRANSACTIONS", "connection"),
        (
            "PW_STORE_DATABASE_URL",
            "postgresql://u:hidden@db.example/x",
        ),
        (
            "PW_TABLES_DATABASE_URL",
            "postgresql://u:hidden@db.example/x",
        ),
        ("PW_IDENTITY", "guest"),
        ("PW_SESSION_IDLE", "soon"),
        ("PW_PAYMENTS", "dev"),
        ("PW_RENDER_SEATS", "many"),
        ("PW_FEED_SCHEMA", "a_test"),
        ("PW_TABLES_SCHEMA", "a_test"),
        ("PW_UPLOAD_MAX_BYTES", "5MB"),
    ];
    let deployment = stated("http://a.example", None);
    let reasons = refused_at(&served_feed(), &deployment, &said);
    let each = [
        "PW_ORIGIN",
        "PW_FEED_TRANSACTIONS",
        "PW_STORE_DATABASE_URL",
        "PW_TABLES_DATABASE_URL is no database on this machine",
        "the guest identity model",
        "PW_SESSION_IDLE",
        "development payment provider",
        "PW_RENDER_SEATS",
        "PW_FEED_SCHEMA",
        "PW_TABLES_SCHEMA",
        "PW_FEED_DATABASE_URL",
        "PW_BLOB_DIR",
        "PW_UPLOAD_MAX_BYTES",
        "optimize-assets.mjs",
    ];
    is_for(&reasons, &each);
    assert!(!reasons.concat().contains("hidden"), "{reasons:?}");
}

#[test]
fn a_database_is_on_this_machine_or_refused() {
    let program = packaged();
    let refused = |url: &str| !refused(&program, &[("PW_TABLES_DATABASE_URL", url)]).is_empty();
    for here in [
        "postgresql://u@localhost/x",
        "postgresql://u@127.0.0.1:5432/x",
        "host=/run/postgresql user=u dbname=x",
        "host=::1 user=u",
        "hostaddr=127.0.0.1 user=u",
    ] {
        assert!(!refused(here), "{here}");
    }
    for elsewhere in [
        "postgresql://u@db.example/x",
        "postgresql://u@db.example/x?sslmode=require",
        "postgresql://u@localhost,db.example/x",
        "host=localhost hostaddr=10.0.0.4 user=u",
        "hostaddr=10.0.0.4 user=u",
        "user=u dbname=x",
        "not an address",
    ] {
        assert!(refused(elsewhere), "{elsewhere}");
    }
}

/// The two adapters written by hand are not a production deployment's
/// (ADR-0460): whichever is named is refused, the setting to use said and no
/// address, and the same database is taken for the program's tables.
#[test]
fn a_database_for_an_adapter_written_by_hand_is_refused() {
    let program = packaged();
    let here = "postgresql://u:hidden@localhost/x";
    let [feed, store] = ["PW_FEED_DATABASE_URL", "PW_STORE_DATABASE_URL"];
    for names in [&[feed][..], &[store], &[feed, store]] {
        let said: Vec<_> = names.iter().map(|name| (*name, here)).collect();
        let reasons = refused(&program, &said);
        is_for(&reasons, names);
        for why in &reasons {
            assert!(why.contains("use PW_TABLES_DATABASE_URL"), "{why}");
            assert!(
                !why.contains("hidden") && !why.contains("localhost"),
                "{why}"
            );
        }
    }
    is_for(&refused(&program, &[("PW_TABLES_DATABASE_URL", here)]), &[]);
}

/// A command that keeps nothing itself, and has another run later.
const SCHEDULES: &str = "module t\n\nimport clock.{ minutes }\n\n\
opaque type InteractionId = String\n\n\
command remind(order: String) -> Result<Int, String>\n    invoked_by    Clock\n    \
idempotent_by InteractionId\n{\n    Ok(1)\n}\n\n\
command remind_later(order: String) -> Result<Int, String> !{ clock.schedule }\n    \
requires Anyone\n{\n    schedule remind(order) after minutes(30)\n    Ok(1)\n}\n";

/// What a program keeps is somewhere that outlives the process, and there. One
/// kept by an adapter written by hand has no such place in production.
#[test]
fn a_program_is_refused_where_what_it_keeps_would_be_lost() {
    let store = served_from(|app| app.to_string(), None);
    let here = std::env::temp_dir();
    let here = here.to_str().expect("a path");
    let dictionary = ["KIOKUN_DATA", "KIOKUN_APP", "KIOKUN_CACHE"];
    for (program, database, places) in [
        (
            served_feed(),
            Some("PW_FEED_DATABASE_URL"),
            &["PW_BLOB_DIR"][..],
        ),
        (store, Some("PW_STORE_DATABASE_URL"), &[]),
        (served(SCHEDULES), Some("PW_STORE_DATABASE_URL"), &[]),
        (
            guestbook::served_guestbook(),
            Some("PW_TABLES_DATABASE_URL"),
            &[],
        ),
        (kiokun::served_kiokun(), None, &dictionary),
    ] {
        std::fs::write(program.dist.join("delivery.json"), "{\"versioned\": true}")
            .expect("written");
        // An upload is a signed-in reader's, and no one signs in.
        let sent = (places == ["PW_BLOB_DIR"]).then_some("it takes uploads");
        let and_sent = |names: &[&'static str]| -> Vec<&'static str> {
            names.iter().copied().chain(sent).collect()
        };
        let names: Vec<&str> = database.into_iter().chain(places.iter().copied()).collect();
        let reasons = refused(&program, &[]);
        is_for(&reasons, &and_sent(&names));
        let by_hand = database.filter(|name| *name != "PW_TABLES_DATABASE_URL");
        if by_hand.is_some() {
            assert!(reasons[0].contains("declares tables"), "{reasons:?}");
        }
        let and_still = |names: &[&'static str]| -> Vec<&'static str> {
            and_sent(&[by_hand.as_slice(), names].concat())
        };
        let database = database.filter(|_| by_hand.is_none());
        let database = database.map(|name| (name, "host=localhost"));
        let at = |place: &'static str| -> Vec<(&str, &str)> {
            let places = places.iter().map(|name| (*name, place));
            database.into_iter().chain(places).collect()
        };
        is_for(
            &refused(&program, &at("/no/such/place")),
            &and_still(places),
        );
        let here: &'static str = Box::leak(here.to_string().into_boxed_str());
        is_for(&refused(&program, &at(here)), &and_still(&[]));
    }
}

/// The dictionary's search index is kept where its deployment says.
#[test]
fn the_index_is_kept_where_it_is_said() {
    let said = crate::kiokun::search_cache_at(Some("/var/lib/pleris".to_string()));
    assert_eq!(said, std::path::Path::new("/var/lib/pleris"));
    let in_the_checkout = crate::kiokun::search_cache_at(None);
    assert!(in_the_checkout.ends_with("target/kiokun-search"));
}

/// Every reader of a setting takes one that is no text for one not said.
#[test]
#[cfg(unix)]
fn a_setting_that_is_no_text_is_refused() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let stated = [
        ("PW_PAYMENTS", OsString::from_vec(vec![0xff])),
        ("KIOKUN_CACHE", OsString::from_vec(vec![b'/', 0xff])),
        ("ANOTHERS", OsString::from_vec(vec![0xff])),
        ("PW_IDENTITY", "none".into()),
    ];
    let stated = stated.map(|(name, value)| (OsString::from(name), value));
    let refused = production::not_text(stated.into_iter());
    is_for(&refused, &["PW_PAYMENTS", "KIOKUN_CACHE"]);
}

/// A deployment told of a provider, which these tests ask nothing of.
fn a_provider(name: &str) -> Option<String> {
    let said = match name {
        "PW_OIDC_ISSUER" => "https://id.example",
        "PW_OIDC_CLIENT_ID" => "a-client",
        "PW_OIDC_CLIENT_SECRET" => "what it holds there",
        _ => return None,
    };
    Some(said.to_string())
}

/// A development server is no one's but this machine's, whoever may sign in.
#[test]
fn a_development_server_is_not_at_a_public_origin() {
    let at = |origin: &str, development: bool| {
        let deployment = Deployment {
            development,
            ..stated(origin, Some(SessionKeys::made()))
        };
        let identity = Identity::default();
        ["none", "oidc", "guest", "dev-accounts"].map(|choice| {
            identity
                .choose(&deployment, Some(choice), &a_provider)
                .is_ok()
        })
    };
    assert_eq!(at("http://127.0.0.1:3143", true), [true; 4]);
    assert_eq!(at("https://a.example", true), [false; 4]);
    assert_eq!(at("http://a.example", true), [false; 4]);
    assert_eq!(at("https://a.example", false), [true, true, false, false]);
}

/// **A production deployment's provider is named whole, and is not on this
/// machine**; which it is refused for before it opens anything.
#[test]
fn a_provider_that_is_not_whole_is_refused() {
    let production = Deployment {
        development: false,
        ..stated("https://a.example", Some(SessionKeys::made()))
    };
    let refused = |issuer: Option<&str>| {
        let said = |name: &str| match name {
            "PW_OIDC_ISSUER" => issuer.map(str::to_string),
            _ => a_provider(name),
        };
        let identity = Identity::default();
        identity.choose(&production, Some("oidc"), &said).err()
    };
    assert_eq!(refused(Some("https://id.example/a")), None);
    for issuer in [
        None,
        Some(""),
        Some("http://id.example"),
        Some("http://127.0.0.1:9000"),
        Some("https://localhost.example:0/?a"),
        Some("https://127.0.0.1"),
    ] {
        let why = refused(issuer).unwrap_or_default();
        assert!(why.contains("PW_OIDC_ISSUER"), "{issuer:?}: {why}");
    }
}

/// The dictionary's files keep no run, whatever database is named.
#[test]
fn a_dictionary_that_schedules_is_refused() {
    let program = packaged();
    let contracts = program.artifacts.join("contracts.json");
    let text = std::fs::read_to_string(&contracts).expect("contracts.json");
    let mut stated: serde_json::Value = serde_json::from_str(&text).expect("contracts");
    let import = |interface: &str| serde_json::json!({ "interface": interface, "name": "x" });
    let first = &mut stated.as_array_mut().expect("contracts")[0]["imports"];
    *first = serde_json::json!([import("kiokun:data/words"), import("pw:host/schedules")]);
    std::fs::write(&contracts, stated.to_string()).expect("written");
    let here = std::env::temp_dir();
    let here = here.to_str().expect("a path");
    let said = [
        ("KIOKUN_DATA", here),
        ("KIOKUN_APP", here),
        ("KIOKUN_CACHE", here),
        ("PW_TABLES_DATABASE_URL", "host=localhost"),
    ];
    is_for(&refused(&program, &said), &["it schedules runs"]);
}

/// A build made for development, and none.
#[test]
fn a_production_deployment_is_refused_a_build_that_is_not_its() {
    is_for(&refused(&served(APP), &[]), &["optimize-assets.mjs"]);
    let gone = packaged();
    std::fs::remove_file(gone.artifacts.join("contracts.json")).expect("removed");
    is_for(&refused(&gone, &[]), &["contracts.json"]);
}

#[test]
fn a_key_made_for_one_use_is_no_others() {
    let (one, other) = (SessionKeys::made(), SessionKeys::made());
    let made = [
        one.made_for("entries"),
        one.made_for("instances"),
        other.made_for("entries"),
    ];
    assert_eq!(made[0], one.made_for("entries"));
    assert_eq!(
        made.iter().collect::<std::collections::BTreeSet<_>>().len(),
        made.len()
    );
    assert!(made.iter().all(|key| key.len() == 64), "{made:?}");
}

/// The database the tests below run against, where the environment names one
/// (`just e14-production-host` runs them, and refuses to without one).
fn database() -> Option<String> {
    let url = super::tables_pg::database();
    if url.is_none() {
        eprintln!("skipped: no throwaway database is named");
    }
    url
}

/// A command, and what it is sent.
type Sent<'a> = (&'a str, &'a [serde_json::Value]);

/// **Where no one signs in, a command is its program's to refuse**, on a
/// layer that keeps sessions as on one that keeps none: `anyones` commits,
/// and `guarded` is refused by what it requires, for a reader with a cookie
/// and for one with none.
fn runs_its_commands(s: &Server, anyones: Sent, guarded: Sent) {
    s.identity.use_no_sign_in();
    for (session, first, second) in [("", "i-1", "i-2"), ("a", "i-3", "i-4")] {
        let answer = s.command_answer(anyones.0, session, anyones.1, Some(first));
        let is_done = answer.as_ref().is_ok_and(|answer| answer.committed);
        assert!(is_done, "{}: {:?}", anyones.0, answer.map(|a| a.why));
        let answer = s.command_answer(guarded.0, session, guarded.1, Some(second));
        let refused = answer.as_ref().ok().and_then(|a| a.refused.as_deref());
        assert_eq!(
            refused,
            Some("SignedIn"),
            "{:?}",
            answer.as_ref().map(|a| &a.why)
        );
    }
}

#[test]
fn on_postgres_a_store_that_signs_no_one_in_runs_its_commands() {
    let Some(url) = database() else { return };
    let s = super::store_pg::served(&url);
    let add = [shown("espresso"), serde_json::json!(1)];
    runs_its_commands(&s, (ADD, &add), ("store.page.cancel_order", &[]));
}

/// The feed, its `post` anyone's: every command it has is a user's.
#[test]
fn on_postgres_a_feed_that_signs_no_one_in_runs_its_commands() {
    let Some(url) = database() else { return };
    let anyones = |app: &str| {
        let post = "command post(text: PostText) -> Result<Post, FeedError>\n    requires      ";
        assert!(app.contains(&format!("{post}SignedIn")), "its `post`");
        app.replace(&format!("{post}SignedIn"), &format!("{post}Anyone"))
    };
    let s = super::feed_pg::served_changed_on(&url, "no_sign_in", anyones);
    let text = [serde_json::json!("Hello")];
    runs_its_commands(&s, ("feed.app.post", &text), ("feed.app.mark_read", &[]));
}

/// **A command its database refused is in the log**, with how it was, and none
/// of its words: who sent it is told that it did not commit.
#[test]
fn on_postgres_a_command_its_database_refuses_is_in_the_log() {
    let Some(url) = database() else { return };
    let schema = super::tables_pg::Schema::new(&url, "refused_log");
    let sources = [super::tables::TABLES, &["examples/tables/writer.pw"]].concat();
    let (_dir, out) = super::tables::built(&sources, &[]);
    let s = super::tables_pg::serve(&out, &schema);
    s.identity.use_no_sign_in();
    let kept = schema.sql("ALTER TABLE \"Lists\" RENAME TO \"Moved\"");
    assert_eq!(kept, Ok(()), "its table, moved");
    let list = serde_json::json!({ "id": "canary-3", "name": "N", "slug": "home", "added": 1 });
    let answer = s.command_answer("tables.writer.rename", "a", &[list], Some("i-1"));
    let committed = answer.map(|answer| answer.committed);
    assert_eq!(committed, Ok(false));
    let logged = production::logged();
    let how = "`tables.writer.rename` did not commit: the database does not have";
    assert!(
        logged.iter().any(|line| line.starts_with(how)),
        "{logged:?}"
    );
    assert!(
        !logged.iter().any(|line| line.contains("canary-3")),
        "{logged:?}"
    );
}

/// And declared tables; a session their database still keeps, of when the
/// deployment had a sign-in, is no one's there.
#[test]
fn on_postgres_tables_that_sign_no_one_in_are_written() {
    let Some(url) = database() else { return };
    let schema = super::tables_pg::Schema::new(&url, "no_sign_in");
    let mut sources = super::tables::TABLES.to_vec();
    sources.extend(["examples/tables/writer.pw", "examples/tables/guarded.pw"]);
    let (_dir, out) = super::tables::built(&sources, &[]);
    let before = super::tables_pg::serve(&out, &schema);
    before.identity.signed_in_for_test("a", "ada", "Ada");
    drop(before);
    assert_eq!(schema.count("pw_sessions"), "1", "kept");
    let s = super::tables_pg::serve(&out, &schema);
    let list =
        [serde_json::json!({ "id": "chores", "name": "Chores", "slug": "home", "added": 1 })];
    let guarded = ("tables.guarded.make_signed", &list[..]);
    runs_its_commands(&s, ("tables.writer.rename", &list), guarded);
    assert_eq!(schema.count("\"Lists\""), "1", "one list");

    // Who asks is still who asked as it commits, and where it wrote nothing: it
    // is asked again, as no statement of its transaction says so.
    for (session, writes) in [("b", true), ("c", false)] {
        let actor = s.identity.principals().command_actor(session);
        let actor = actor.expect("no one");
        let ends = |changed: bool| {
            let mut staged = s.data.begin(session);
            staged.authorize(&actor).expect("admitted");
            if changed {
                s.identity.signed_in_for_test(session, "ada", "Ada");
            }
            if !writes {
                return staged.revalidate();
            }
            staged.commit(&[], &[], None, &[], None).map(drop)
        };
        let ended = ends(false);
        assert!(ended.is_ok(), "no one's, and no one's still: {ended:?}");
        assert!(ends(true).is_err(), "another's by then");
    }
}
