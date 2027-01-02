//! **A production deployment, as a process of its own** (ADR-0396): the
//! binary Cargo builds, given a deployment's environment. It is refused at
//! start for every reason that holds, each said; stated whole, it waits for its
//! databases, then serves its program and nothing of the development
//! server's; and it names what it sends with its own key. What each refusal
//! reads, and each route, is `src/tests/production_host.rs`'s.
//!
//! And ADR-0446: it takes as many connections as it says, says in its log what
//! it answered, and ends as it should when it is told to. And ADR-0447: what
//! its data works out is worked out before it listens. And ADR-0454: an
//! operator asks it for a command with `pleris-operate`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

const SERVER: &str = env!("CARGO_BIN_EXE_pw-dev-server");
const OPERATE: &str = env!("CARGO_BIN_EXE_pleris-operate");

/// A page the build marks, whose rows are named, and one a query fills.
const APP: &str = "module t\n\n\
public query Greeting() -> String !{} {\n    \"hello\"\n}\n\n\
page Home() {\n    route \"/\"\n\n    signal rows: List<Int> = [1, 2]\n\n    view {\n        \
<title>Home</title>\n        {#each rows as n (n)}<p>{n}</p>{/each}\n    }\n}\n\n\
page Bound() {\n    route \"/bound\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Bound</title>\n        <p>{greeting}</p>\n    }\n}\n\n\
page One(id: String) {\n    route \"/one/{id}\"\n\n    view {\n        <title>One</title>\n        \
<p>{id}</p>\n    }\n}\n";

/// A deployment's environment, whole.
const WHOLE: [(&str, &str); 4] = [
    ("PW_DEPLOYMENT", "production"),
    ("PW_ORIGIN", "https://app.example"),
    ("PW_IDENTITY", "none"),
    ("PW_SESSION_KEYS", ONE),
];
/// Two keys that sign nothing anywhere: the bytes 0 to 31, and 1 to 32.
const ONE: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const OTHER: &str = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA";

/// `APP` built as `pw build` builds it, and packaged where `packaged`.
fn built(packaged: bool) -> (tempfile::TempDir, PathBuf) {
    built_of(&[], vec![unit("t.pw", APP.to_string())], packaged)
}

/// The program of `more` and of `of`, each a source or a folder of them, built
/// and packaged so.
fn built_of(
    of: &[&str],
    more: Vec<pw_core::check::Unit>,
    packaged: bool,
) -> (tempfile::TempDir, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = tempfile::TempDir::with_prefix("pw-production-").expect("a temporary directory");
    let mut units = Vec::new();
    let platform = ["packages/pw-std", "packages/pw-platform-web"];
    for source in platform.iter().chain(of) {
        let source = root.join(source);
        let mut paths: Vec<PathBuf> = match std::fs::read_dir(&source) {
            Ok(folder) => folder.filter_map(|e| Some(e.ok()?.path())).collect(),
            Err(_) => vec![source],
        };
        paths.retain(|p| p.extension().is_some_and(|x| x == "pw"));
        paths.sort();
        for path in paths {
            let src = std::fs::read_to_string(&path).expect("a source");
            units.push(unit(&path.display().to_string(), src));
        }
    }
    units.extend(more);
    let build = pw_core::build::build(&units).expect("it builds");
    assert!(build.refusals().is_empty(), "{:?}", build.refusals());
    let out = dir.path().join("build");
    build.write(&out).expect("its build is written");
    if packaged {
        std::fs::write(out.join("delivery.json"), "{\"versioned\": true}").expect("written");
    }
    (dir, out)
}

fn unit(path: &str, src: String) -> pw_core::check::Unit {
    pw_core::check::Unit {
        hir: pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green),
        path: path.to_string(),
        src,
    }
}

/// The server of `build` on `port`, with `said` and nothing else a
/// deployment states.
fn command(build: &Path, port: u16, said: &[(&str, &str)]) -> Command {
    let mut command = Command::new(SERVER);
    let kept = ["PATH", "HOME", "TMPDIR", "LLVM_PROFILE_FILE"];
    let kept = kept.map(|name| (name, std::env::var_os(name)));
    command
        .args([build, build])
        .env_clear()
        .envs(kept.into_iter().filter_map(|(name, v)| Some((name, v?))))
        .env("PORT", port.to_string())
        .envs(said.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

/// A port nothing is on, and that no other test here is given: below those a
/// system gives to whoever asks for any, which the tests beside this one do.
fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let of_this_process = 20_000 + (std::process::id() % 600) as u16 * 16;
    let port = std::iter::repeat_with(|| of_this_process + NEXT.fetch_add(1, Ordering::SeqCst))
        .take(1_000)
        .find(|port| TcpListener::bind(("127.0.0.1", *port)).is_ok());
    port.expect("a free port")
}

/// Waits until `child` says that it listens on `port`, a minute at most.
///
/// Its own word, and not that a connection is taken: [`free_port`] listens for
/// a moment, and a process that another test starts in it holds that listener
/// too, until it is the program it was started as. Whoever connects then is
/// taken by no server, and answered nothing.
fn listens(child: &mut Child, port: u16) {
    let mut lines = BufReader::new(child.stdout.take().expect("what it says")).lines();
    let (tell, told) = std::sync::mpsc::channel();
    // Read to its end: it goes on to say more, and must be able to.
    std::thread::spawn(move || {
        while let Some(Ok(line)) = lines.next() {
            let _ = tell.send(line);
        }
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    let listening = format!("pw dev server on {port}");
    let left = || deadline.saturating_duration_since(Instant::now());
    let serves = std::iter::from_fn(|| told.recv_timeout(left()).ok()).any(|l| l == listening);
    assert!(serves, "it serves: {:?}", child.try_wait());
}

/// What a deployment that must not start says as it ends, by line.
fn refused(build: &Path, said: &[(&str, &str)]) -> Vec<String> {
    refused_as(command(build, free_port(), said))
}

fn refused_as(mut command: Command) -> Vec<String> {
    let mut child = command.spawn().expect("it runs");
    // As long as a start is waited for: some of what refuses one is asked after
    // the program is compiled, which took a busy machine more than 20 seconds.
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("asked").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let ended = child.wait_with_output().expect("its end");
    let said = String::from_utf8_lossy(&ended.stderr).to_string();
    assert_eq!(ended.status.code(), Some(1), "{said}");
    said.lines().map(str::to_string).collect()
}

/// One deployment that serves, ended when it is dropped.
struct Deployed {
    child: Child,
    port: u16,
}

impl Deployed {
    fn start(build: &Path, said: &[(&str, &str)]) -> Deployed {
        let port = free_port();
        Deployed::started(command(build, port, said), port)
    }

    fn started(mut command: Command, port: u16) -> Deployed {
        let child = command.stdout(Stdio::piped()).spawn().expect("it runs");
        let mut deployed = Deployed { child, port };
        listens(&mut deployed.child, port);
        deployed
    }

    /// A connection of its own, on which `request` was sent.
    fn asked(&self, request: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("a connection");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        // One turned away may be closed before this is written.
        let _ = stream.write_all(request.as_bytes());
        stream
    }

    /// Sent the signal `name`, as a service manager sends one.
    fn told(&self, name: &str) {
        let pid = self.child.id().to_string();
        let sent = Command::new("kill").args(["-s", name, &pid]).status();
        assert!(sent.expect("kill runs").success(), "it is there to be told");
    }

    /// How it ended, within `most`, and what it had said, by line.
    fn ended(&mut self, most: Duration) -> (std::process::ExitStatus, Vec<String>) {
        let until = Instant::now() + most;
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("asked") {
                break status;
            }
            assert!(Instant::now() < until, "it has not ended in {most:?}");
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut said = String::new();
        let mut stderr = self.child.stderr.take().expect("what it says");
        stderr.read_to_string(&mut said).expect("read");
        (status, said.lines().map(str::to_string).collect())
    }

    /// `path` asked for: the answer's head and body, as sent.
    fn get(&self, path: &str) -> (String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("a connection");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let request = format!("GET {path} HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).expect("sent");
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answer = String::from_utf8_lossy(&answer).to_string();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap_or_default();
        assert!(!head.is_empty(), "{path} is answered: `{answer}`");
        (head.to_string(), body.to_string())
    }
}

impl Drop for Deployed {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// [`WHOLE`], `name` said as `value`.
fn but<'a>(name: &'a str, value: &'a str) -> Vec<(&'a str, &'a str)> {
    let rest = WHOLE.into_iter().filter(|(n, _)| *n != name);
    rest.chain([(name, value)]).collect()
}

/// A development server at a public origin would serve its test's controls to
/// whoever asked, and one setting forgotten is all that it takes.
#[test]
fn a_development_server_is_refused_at_a_public_origin() {
    let (_dir, build) = built(true);
    let forgotten: Vec<_> = WHOLE.into_iter().skip(1).collect();
    let said = refused(&build, &forgotten);
    assert!(
        matches!(&said[..], [why] if why.contains("PW_DEPLOYMENT=production")),
        "{said:?}"
    );
}

/// And a setting that is no text, which is not one that was not said.
#[test]
#[cfg(unix)]
fn a_deployment_is_refused_a_setting_that_is_no_text() {
    use std::os::unix::ffi::OsStrExt;
    let (_dir, build) = built(true);
    let mut command = command(&build, free_port(), &WHOLE);
    command.env("PW_PAYMENTS", std::ffi::OsStr::from_bytes(b"\xff"));
    let said = refused_as(command);
    assert!(
        matches!(&said[..], [why] if why.contains("PW_PAYMENTS is no text")),
        "{said:?}"
    );
}

#[test]
fn a_deployment_that_must_not_start_says_every_reason_and_ends() {
    let (_dir, packaged) = built(true);
    let (_dir, unpackaged) = built(false);
    let production = [
        ("PW_DEPLOYMENT", "production"),
        ("PW_FEED_TRANSACTIONS", "connection"),
        ("PW_CONNECTIONS", "3"),
    ];
    let said = refused(&unpackaged, &production);
    let each = [
        "PW_ORIGIN",
        "PW_FEED_TRANSACTIONS",
        "guest identity",
        "optimize-assets.mjs",
        "PW_CONNECTIONS",
    ];
    let has = said.iter().zip(each).all(|(line, why)| line.contains(why));
    assert!(has && said.len() == each.len(), "{said:?}");

    // The database it may not reach is not tried, and its address not said.
    let elsewhere = "postgresql://u:hidden@db.example/x";
    let said = refused(&packaged, &but("PW_TABLES_DATABASE_URL", elsewhere));
    assert!(
        matches!(&said[..], [why] if why.contains("PW_TABLES_DATABASE_URL")),
        "{said:?}"
    );
    assert!(
        !said[0].contains("hidden") && !said[0].contains("db.example"),
        "{said:?}"
    );

    // Nor one of an adapter written by hand, though it is here (ADR-0460).
    for name in ["PW_FEED_DATABASE_URL", "PW_STORE_DATABASE_URL"] {
        let said = refused(&packaged, &but(name, "postgresql://u:hidden@localhost/x"));
        assert!(
            matches!(&said[..], [why] if why.contains(name)
                && why.contains("use PW_TABLES_DATABASE_URL")
                && !why.contains("hidden")),
            "{said:?}"
        );
    }

    for (name, value, why) in [
        ("PW_SESSION_KEYS", "", "PW_SESSION_KEYS"),
        ("PW_IDENTITY", "", "guest identity"),
        ("PW_IDENTITY", "dev-accounts", "development"),
        ("PW_PAYMENTS", "dev", "payment provider"),
        ("PW_DEPLOYMENT", "", "PW_DEPLOYMENT"),
        ("PORT", "80a", "PORT"),
        ("PORT", "0", "PORT"),
    ] {
        let said = refused(&packaged, &but(name, value));
        assert!(
            said.iter().any(|line| line.contains(why)),
            "{name}={value}: {said:?}"
        );
    }
}

/// Whoever watches it, or sends it a reader, finds no one there until its
/// database has answered: that of the tables it declares, which it is given.
#[test]
fn a_deployment_does_not_listen_until_its_database_has_answered() {
    let (_dir, build) = built_of(&NOTES, Vec::new(), true);
    let database = TcpListener::bind(("127.0.0.1", 0)).expect("a database");
    let at = database.local_addr().expect("its address").port();
    let url = format!("host=127.0.0.1 port={at} user=u dbname=x sslmode=disable");
    let port = free_port();
    let child = command(&build, port, &but("PW_TABLES_DATABASE_URL", &url)).spawn();
    let mut deployed = Deployed {
        child: child.expect("it runs"),
        port,
    };
    // It has asked, and is not answered.
    let _asked = database.accept().expect("it asks its database");
    std::thread::sleep(Duration::from_millis(300));
    let ended = deployed.child.try_wait().expect("asked");
    assert!(ended.is_none(), "it waits: {ended:?}");
    let found = TcpStream::connect(("127.0.0.1", deployed.port));
    assert!(found.is_err(), "it does not listen yet");
}

#[test]
fn a_deployment_stated_whole_serves_its_program_alone() {
    let (_dir, build) = built(true);
    let deployed = Deployed::start(&build, &WHOLE);
    for (path, status, holds) in [
        ("/_pw/health", "200", "serving"),
        ("/", "200", "<title>Home</title>"),
        ("/bound", "200", "<title>Bound</title>"),
        ("/metrics", "404", "not found"),
        ("/bench/clock", "404", "not found"),
        ("/sign-in", "404", "There is no sign-in here."),
    ] {
        let (head, body) = deployed.get(path);
        assert_eq!(head.split(' ').nth(1), Some(status), "{path}: {head}");
        assert!(body.contains(holds), "{path}: {body}");
    }
    let (head, _) = deployed.get("/bound");
    assert!(head.contains("set-cookie: __Host-pw-session="), "{head}");
}

/// A page's rows and a resource's entry are named with its deployment's key:
/// every host of it names them alike, and nobody without the key can.
#[test]
fn a_deployment_names_what_it_sends_with_its_own_key() {
    let (_dir, build) = built(true);
    let answered = |path: &str, said: &[(&str, &str)]| Deployed::start(&build, said).get(path).1;
    let rows = |said: &[(&str, &str)]| answered("/", said);
    let one = rows(&WHOLE);
    assert!(one.contains("<!--pw:s0@"), "its rows are named: {one}");
    assert_eq!(one, rows(&WHOLE));
    assert_ne!(one, rows(&but("PW_SESSION_KEYS", OTHER)));
    assert_ne!(one, rows(&[]));

    // Only a development server answers with an entry's address by itself.
    let entry = |said: &[(&str, &str)]| answered("/menu-entry", said);
    let one = entry(&[("PW_SESSION_KEYS", ONE)]);
    assert!(one.contains("\"entry\":"), "{one}");
    assert_eq!(one, entry(&[("PW_SESSION_KEYS", ONE)]));
    assert_ne!(one, entry(&[("PW_SESSION_KEYS", OTHER)]));
    assert_ne!(one, entry(&[]));
}

// ---------------------------------------------------------------------------
// ADR-0446: what it takes, what it says, and how it ends
// ---------------------------------------------------------------------------

/// What is left to read of `stream`, to its end.
fn rest(stream: &mut TcpStream) -> String {
    let mut rest = Vec::new();
    let _ = stream.read_to_end(&mut rest);
    String::from_utf8_lossy(&rest).to_string()
}

/// Read as far as `last`.
fn read_to(stream: &mut TcpStream, last: &str) -> String {
    let mut read = String::new();
    let mut byte = [0];
    while !read.ends_with(last) {
        stream.read_exact(&mut byte).expect("more of an answer");
        read.push(char::from(byte[0]));
    }
    read
}

/// A page's subscription, held as long as a page holds one.
const SUBSCRIPTION: &str =
    "GET /stream?doc=1&since=0&mode=stream&hold=long HTTP/1.1\r\nHost: a\r\n\r\n";

/// A page asked for on a connection that is kept.
const PAGE: &str = "GET / HTTP/1.1\r\nHost: a\r\n\r\n";

/// A request whose body is half sent.
const HALF: &str = "POST /sign-out HTTP/1.1\r\nHost: a\r\nContent-Length: 4\r\n\r\nab";

/// Whether `is` comes to hold, within ten seconds.
fn comes_to(mut is: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(10);
    while !is() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// The pages that are only open leave room for a press, and whoever comes past
/// the last place is told so, until one leaves.
#[test]
fn a_deployment_takes_as_many_connections_as_it_says() {
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &but("PW_CONNECTIONS", "4"));
    // The connection that found it listening has closed.
    let mut pages = Vec::new();
    let subscribed = || {
        let mut page = deployed.asked(SUBSCRIPTION);
        let head = read_to(&mut page, "\r\n\r\n");
        (page, head)
    };
    assert!(
        comes_to(|| {
            let (page, head) = subscribed();
            if head.starts_with("HTTP/1.1 200") {
                pages.push(page);
            }
            pages.len() == 3
        }),
        "three pages are open"
    );
    let (mut page, head) = subscribed();
    assert!(
        head.starts_with("HTTP/1.1 503") && head.contains("retry-after: 1\r\n"),
        "{head}"
    );
    // Its connection is kept, as any answer's is, until it is closed here.
    assert_eq!(read_to(&mut page, "busy"), "busy");
    drop(page);
    assert!(
        comes_to(|| deployed.get("/").0.starts_with("HTTP/1.1 200")),
        "a press has the place that is left"
    );

    // The last place taken by one that has not said all it asks. The press before it
    // may still hold the place for a moment after its answer has ended, and then this
    // one is turned away at once: it is asked again until it is left waiting.
    let mut last = None;
    assert!(
        comes_to(|| {
            let mut half = deployed.asked(HALF);
            let _ = half.set_read_timeout(Some(Duration::from_millis(500)));
            let waits = half.read(&mut [0]).is_err_and(|e| {
                use std::io::ErrorKind::{TimedOut, WouldBlock};
                matches!(e.kind(), WouldBlock | TimedOut)
            });
            if waits {
                last = Some(half);
            }
            waits
        }),
        "one that is half said has the last place"
    );
    let answer = rest(&mut deployed.asked(PAGE));
    assert!(
        answer.starts_with("HTTP/1.1 503") && answer.contains("retry-after: 1\r\n"),
        "{answer}"
    );
    pages.pop();
    assert!(
        comes_to(|| deployed.get("/").0.starts_with("HTTP/1.1 200")),
        "a page that left gave its place back"
    );
    drop((pages, last));
    deployed.told("TERM");
    let (_, said) = deployed.ended(Duration::from_secs(20));
    let full = said.iter().filter(|line| line.contains("PW_CONNECTIONS"));
    assert_eq!(full.count(), 1, "said once a minute: {said:?}");
}

/// The files its connections need are asked for as it starts, and one that may
/// not have them is refused.
#[test]
#[cfg(unix)]
fn a_deployment_asks_for_the_files_its_connections_need() {
    let (_dir, build) = built(true);
    let limited = |limit: &str, port: u16, said: &[(&str, &str)]| {
        let whole = command(&build, port, said);
        let mut limited = Command::new("/bin/sh");
        limited
            .args([
                "-c",
                &format!("ulimit {limit} && exec \"$0\" \"$@\""),
                SERVER,
            ])
            .args(whole.get_args())
            .env_clear()
            .envs(whole.get_envs().filter_map(|(name, v)| Some((name, v?))))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        limited
    };
    let said = refused_as(limited("-n 200", free_port(), &WHOLE));
    assert!(
        matches!(&said[..], [why] if why.contains("6400 open files") && why.contains("may have 200")),
        "{said:?}"
    );

    // Given fewer than it may have, it takes what it needs: sixty connections
    // are more files than it was given.
    let port = free_port();
    let deployed = Deployed::started(limited("-Sn 64", port, &but("PW_CONNECTIONS", "64")), port);
    let mut open: Vec<TcpStream> = (0..60).map(|_| deployed.asked(HALF)).collect();
    let mut last = open.pop().expect("the sixtieth");
    last.write_all(b"cd").expect("the rest of it");
    let mut answer = [0; 9];
    let is_taken = last.read_exact(&mut answer).is_ok();
    assert!(is_taken && &answer == b"HTTP/1.1 ", "{is_taken}");
}

/// One line a request, of what the program declares: nothing of who asked, or
/// for what.
#[test]
fn a_deployment_says_what_it_answered_and_not_to_whom() {
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &WHOLE);
    for (method, path) in [
        ("GET", "/one/canary?q=canary"),
        ("HEAD", "/"),
        ("GET", "/canary"),
        ("CANARY", "/canary"),
        ("POST", "/command/canary"),
        ("GET", "/bundle/canary.mjs"),
        ("GET", "/_pw/health"),
        ("GET", "/pw-handlers"),
    ] {
        let headers = "Host: a\r\nCookie: canary=canary\r\nConnection: close\r\n\r\n";
        rest(&mut deployed.asked(&format!("{method} {path} HTTP/1.1\r\n{headers}")));
    }
    rest(&mut deployed.asked("GET / HTTP/1.1\r\nCanary: \u{ff}\r\nConnection: close\r\n\r\n"));
    rest(&mut deployed.asked(&format!(
        "GET /{} HTTP/1.1\r\n\r\n",
        "canary".repeat(20_000)
    )));
    // Two on one connection: each has its own.
    rest(&mut deployed.asked(&format!(
        "{PAGE}GET /canary HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n"
    )));
    deployed.told("TERM");
    let (_, said) = deployed.ended(Duration::from_secs(20));
    let mut answered: Vec<&str> = Vec::new();
    for line in &said {
        let Some((what, took)) = line.rsplit_once(", ") else {
            continue;
        };
        let took = took
            .strip_suffix(" ms")
            .and_then(|ms| ms.parse::<u64>().ok());
        assert!(took.is_some_and(|ms| ms < 20_000), "{line}");
        answered.push(what.strip_prefix("pw dev server: ").expect("its name"));
    }
    assert_eq!(
        answered,
        [
            "GET /one/{id}: 200",
            "HEAD /: 200",
            "GET a route it does not have: 404",
            "another method, a route it does not have: 404",
            "POST a route it does not have: 404",
            "GET /bundle/: 404",
            "GET /pw-handlers: 200",
            "GET /: 200",
            "a request it could not read: 431",
            "GET /: 200",
            "GET a route it does not have: 404",
        ],
        "{said:?}"
    );
    assert!(
        !said.iter().any(|l| l.to_lowercase().contains("canary")),
        "{said:?}"
    );
}

/// Whoever read its log is gone, as where a disk is full: it says nothing, and
/// answers as before.
#[test]
fn a_deployment_whose_log_nothing_takes_goes_on() {
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &WHOLE);
    drop(deployed.child.stderr.take());
    rest(&mut deployed.asked("GET / HTTP/1.1\r\nConnection: close\r\n\r\n"));
    std::thread::sleep(Duration::from_millis(500));
    let ended = deployed.child.try_wait().expect("asked");
    assert!(ended.is_none(), "it goes on: {ended:?}");
    let (head, _) = deployed.get("/one/two");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
}

/// Told to stop, it takes no more, lets go of what only waits, answers whoever
/// had asked, and ends.
#[test]
#[cfg(unix)]
fn a_deployment_told_to_stop_finishes_what_it_is_answering() {
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &WHOLE);
    let mut idle = deployed.asked(PAGE);
    read_to(&mut idle, "</html>");
    let mut page = deployed.asked(SUBSCRIPTION);
    let head = read_to(&mut page, "\r\n\r\n");
    assert!(head.contains("\r\nx-accel-buffering: no\r\n"), "{head}");
    let mut polled = deployed.asked(&SUBSCRIPTION.replace("&mode=stream", ""));
    let mut pressed = deployed.asked(HALF);
    let mut asks_late = deployed.asked("");
    std::thread::sleep(Duration::from_millis(300));

    let began = Instant::now();
    deployed.told("TERM");
    assert_eq!(rest(&mut page), "", "the page asks again");
    let polled = rest(&mut polled);
    assert!(polled.ends_with("{\"cursor\":0,\"frames\":[]}"), "{polled}");
    assert!(rest(&mut idle).trim().is_empty(), "nothing more");
    let port = deployed.port;
    let is_gone = || TcpStream::connect(("127.0.0.1", port)).is_err();
    assert!(comes_to(is_gone), "it takes no more");
    assert!(began.elapsed() < Duration::from_secs(5), "at once");
    // On a connection it had taken: answered, and told that it is the last.
    asks_late.write_all(PAGE.as_bytes()).expect("asked");
    let late = rest(&mut asks_late);
    assert!(
        late.starts_with("HTTP/1.1 200") && late.contains("connection: close\r\n"),
        "{late}"
    );
    let ended = deployed.child.try_wait().expect("asked");
    assert!(ended.is_none(), "it is answering: {ended:?}");

    pressed.write_all(b"cd").expect("the rest");
    let answer = rest(&mut pressed);
    assert!(
        answer.starts_with("HTTP/1.1 ") && answer.contains("connection: close\r\n"),
        "{answer}"
    );
    let (status, said) = deployed.ended(Duration::from_secs(5));
    assert_eq!(status.code(), Some(0), "{said:?}");
    assert_eq!(
        said.last().map(String::as_str),
        Some("pw dev server: stopped")
    );
}

/// It waits for one that does not end no longer than it says, and says so.
#[test]
#[cfg(unix)]
fn a_deployment_told_to_stop_ends() {
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &WHOLE);
    let _pressed = deployed.asked(HALF);
    std::thread::sleep(Duration::from_millis(300));
    deployed.told("INT");
    let (status, said) = deployed.ended(Duration::from_millis(9_500));
    assert_eq!(status.code(), Some(0), "{said:?}");
    let last = said.last().expect("its last word");
    assert!(last.contains("stopped, with 1 connection"), "{said:?}");
}

/// Told twice, it ends at once, as a program that hears no signal does.
#[test]
#[cfg(unix)]
fn a_deployment_told_twice_ends_at_once() {
    use std::os::unix::process::ExitStatusExt;
    let (_dir, build) = built(true);
    let mut deployed = Deployed::start(&build, &WHOLE);
    let _pressed = deployed.asked(HALF);
    std::thread::sleep(Duration::from_millis(300));
    deployed.told("TERM");
    std::thread::sleep(Duration::from_millis(300));
    deployed.told("TERM");
    let (status, said) = deployed.ended(Duration::from_secs(3));
    assert_eq!(status.signal(), Some(15), "{said:?}");
}

/// kiokun.com's program.
const KIOKUN: [&str; 3] = [
    "examples/kiokun-site",
    "examples/kiokun/Shards.pw",
    "examples/kiokun/dictionary.pw",
];

/// **A dictionary has its search index before it listens** (ADR-0447): the
/// first reader does not wait for it, and where there is none to make it of,
/// it does not start.
#[test]
fn a_dictionary_is_ready_before_it_listens() {
    let (dir, build) = built_of(&KIOKUN, Vec::new(), true);
    let at = |name: &str| dir.path().join(name);
    let app = at("app");
    for of in ["src/lib/generated", "static/game_data"] {
        std::fs::create_dir_all(app.join(of)).expect("its app");
    }
    for of in [
        "src/lib/japanese-labels.json",
        "src/lib/generated/search-aliases.json",
        "static/game_data/component_glosses.json",
    ] {
        std::fs::write(app.join(of), "{}").expect("its app");
    }
    let (data, cache) = (at("output_dictionary"), at("cache"));
    std::fs::create_dir_all(&data).expect("its entries");
    std::fs::create_dir_all(&cache).expect("its cache");
    let places = [
        ("KIOKUN_DATA", &data),
        ("KIOKUN_APP", &app),
        ("KIOKUN_CACHE", &cache),
    ];
    let places = places.map(|(name, at)| (name, at.to_str().expect("a path")));
    let said: Vec<_> = WHOLE.into_iter().chain(places).collect();

    let refused = refused(&build, &said);
    let missing = refused.last().expect("why");
    assert!(missing.contains("output_search_index.csv"), "{refused:?}");

    // Past what is kept in memory: the index is a file, there once it is made.
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../examples/kiokun/data/search-sample.csv");
    let sample = std::fs::read_to_string(sample).expect("the sample");
    let (head, rows) = sample.split_once('\n').expect("its rows");
    let rows = rows.repeat(5 * (1 << 20) / rows.len() + 1);
    std::fs::write(at("output_search_index.csv"), format!("{head}\n{rows}")).expect("its rows");
    // One that was ended as it made its own left this.
    let cut_off = cache.join("kiokun-search-building-0123");
    std::fs::create_dir(&cut_off).expect("a stage");
    std::fs::write(cut_off.join("index.db"), "half").expect("half an index");
    let older = cache.join("kiokun-search-v2-older");
    std::fs::create_dir(&older).expect("another dictionary's");
    let _deployed = Deployed::start(&build, &said);
    let indexes = std::fs::read_dir(&cache).expect("its cache").count();
    assert!(!cut_off.exists(), "what was left half made is gone");
    assert!(older.exists(), "what was whole is not");
    assert_eq!(indexes, 2, "made by the time it answers its first request");
}

// ---------------------------------------------------------------------------
// ADR-0454: what an operator asks of it
// ---------------------------------------------------------------------------

/// A directory for a socket, `mode` who may enter. A socket's path may be no
/// longer than a hundred bytes, so not where a test's other files are.
fn a_directory(mode: u32) -> (tempfile::TempDir, String) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::TempDir::with_prefix_in("pw-op-", "/tmp").expect("a directory");
    let mode = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(dir.path(), mode).expect("its mode");
    let at = dir.path().join("operator.sock");
    (dir, at.to_str().expect("a path").to_string())
}

/// What `pleris-operate` ends with, prints and says, asked `of` the host at
/// `socket`.
fn operate(socket: &str, of: &[&str]) -> (Option<i32>, String, String) {
    let mut command = Command::new(OPERATE);
    command.args(of).env("PW_OPERATOR_SOCKET", socket);
    let ended = command.output().expect("it runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    (
        ended.status.code(),
        text(&ended.stdout),
        text(&ended.stderr),
    )
}

/// The program of `deploy/try`, which has a command of its operator's.
const NOTES: [&str; 1] = ["deploy/try"];

/// Its operator takes a note down, from another process.
#[test]
fn an_operator_asks_a_host_for_a_command() {
    let (_built, build) = built_of(&NOTES, Vec::new(), false);
    let (_dir, socket) = a_directory(0o700);
    let mut serves = Deployed::start(&build, &[("PW_OPERATOR_SOCKET", &socket)]);
    let left = |id: &str| {
        let note = format!("[{{\"id\":\"{id}\",\"text\":\"{id}\"}}]");
        let mut stream = serves.asked(&format!(
            "POST /command/notes.app.leave HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\
             Sec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\n\
             Pw-Interaction: leaves-{id}\r\nContent-Length: {}\r\n\r\n{note}",
            note.len()
        ));
        let said = rest(&mut stream);
        assert!(said.starts_with("HTTP/1.1 202"), "{said}");
    };
    left("kept");
    left("wrong");
    let shown = |id: &str| serves.get("/").1.contains(id);
    assert!(shown("kept") && shown("wrong"));

    let strike = |name: &str, id: &str| operate(&socket, &["--name", name, "notes.app.strike", id]);
    let ok = (Some(0), "{\"$case\":\"ok\"}".to_string(), String::new());
    assert_eq!(strike("n-1", "\"wrong\""), ok);
    assert!(shown("kept") && !shown("wrong"));
    assert_eq!(
        strike("n-1", "\"wrong\""),
        ok,
        "asked again, it is answered"
    );
    let mut unread = Command::new(OPERATE);
    unread.args(["--name", "n-1", "notes.app.strike", "\"wrong\""]);
    unread.env("PW_OPERATOR_SOCKET", &socket);
    let mut unread = unread.stdout(Stdio::piped()).spawn().expect("it runs");
    drop(unread.stdout.take());
    let ended = unread.wait().expect("its end");
    assert_eq!(ended.code(), Some(0), "though no one reads its answer");
    let (status, answer, _) = strike("n-2", "\"wrong\"");
    assert_eq!(status, Some(1), "{answer}");
    assert!(answer.contains("there is no such note"), "{answer}");
    let (status, _, why) = strike("n-1", "\"kept\"");
    assert_eq!(status, Some(1), "{why}");
    assert!(why.contains("other arguments") && shown("kept"), "{why}");
    let (status, _, why) = strike("n-3", "kept");
    assert_eq!(
        status,
        Some(2),
        "it is asked nothing that is no JSON: {why}"
    );

    // It is told to stop, and nothing is there to ask.
    serves.told("TERM");
    serves.ended(Duration::from_secs(20));
    let (status, _, why) = strike("n-4", "\"kept\"");
    assert_eq!(status, Some(2), "{why}");
}

/// A command of [`NOTES`] sent as a page sends one, `own` its interaction and
/// `after` the one it names, `cookie` its session's. An answer is waited for
/// less long than a command may wait for one that runs (10 s), so that one
/// answered no sooner than that fails.
fn pressed(at: &Deployed, cookie: &str, own: &str, after: Option<&str>) -> TcpStream {
    let note = format!("[{{\"id\":\"{own}\",\"text\":\"{own}\"}}]");
    let after = after.map_or(String::new(), |one| format!("Pw-After: {one}\r\n"));
    let stream = at.asked(&format!(
        "POST /command/notes.app.leave HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\
         Sec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\n{cookie}\
         Pw-Interaction: {own}\r\n{after}Content-Length: {}\r\n\r\n{note}",
        note.len()
    ));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    stream
}

/// **Commands that wait for each other are all answered, at once** (ADR-0460),
/// and their session's next press runs.
#[test]
fn commands_that_name_each_other_are_answered() {
    let (_built, build) = built_of(&NOTES, Vec::new(), false);
    let serves = Deployed::start(&build, &[]);
    let (head, _) = serves.get("/");
    let session = (head.lines())
        .filter_map(|line| line.strip_prefix("set-cookie: "))
        .find(|line| line.contains("session="))
        .and_then(|line| line.split(';').next());
    let cookie = format!("Cookie: {}\r\n", session.expect("its session"));
    for many in 1..=3 {
        let name = |i: usize| format!("ring-{many}-{}", i % many);
        let sent: Vec<TcpStream> = (0..many)
            .map(|i| pressed(&serves, &cookie, &name(i), Some(&name(i + 1))))
            .collect();
        for mut one in sent {
            let said = rest(&mut one);
            assert!(said.starts_with("HTTP/1.1 409"), "of {many}: `{said}`");
            assert!(said.contains("\"early\":true"), "of {many}: {said}");
        }
    }
    // A page's quick presses, the later here first.
    let mut second = pressed(&serves, &cookie, "second", Some("first"));
    let said = rest(&mut pressed(&serves, &cookie, "first", None));
    assert!(said.starts_with("HTTP/1.1 202"), "{said}");
    let said = rest(&mut second);
    assert!(said.starts_with("HTTP/1.1 202"), "{said}");
}

/// **A sixteenth of a deployment's connections may wait for a command that has
/// not come** (ADR-0460); the next is told so, and a press that waits for none
/// runs meanwhile.
#[test]
fn a_deployment_keeps_connections_for_the_commands_that_run() {
    let (_built, build) = built_of(&NOTES, Vec::new(), false);
    let serves = Deployed::start(&build, &[("PW_CONNECTIONS", "32")]);
    // Each of a session of its own, as none says one.
    let waits: Vec<TcpStream> = (0..3)
        .map(|i| pressed(&serves, "", &format!("waits-{i}"), Some("lost")))
        .collect();
    let said = rest(&mut pressed(&serves, "", "runs", None));
    assert!(said.starts_with("HTTP/1.1 202"), "{said}");
    let said: Vec<String> = waits.into_iter().map(|mut one| rest(&mut one)).collect();
    assert!(
        said.iter().all(|one| one.starts_with("HTTP/1.1 409")),
        "{said:?}"
    );
    let busy = said.iter().filter(|one| one.contains("\"busy\":true"));
    assert_eq!(busy.count(), 1, "{said:?}");
}

/// **A GET that says it has a body, and sends none, is answered at once**
/// (ADR-0460), and so is a HEAD: the client here waits eight seconds, and the
/// host reads a body for ten. One that says it has none is served, and a press
/// is read whole though it comes in parts.
#[test]
fn a_get_with_a_body_is_not_waited_for() {
    let (_built, build) = built_of(&NOTES, Vec::new(), false);
    let serves = Deployed::start(&build, &[]);
    let of = |method: &str, path: &str, length: usize| {
        let mut one = serves.asked(&format!(
            "{method} {path} HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\
             Content-Length: {length}\r\n\r\n"
        ));
        let _ = one.set_read_timeout(Some(Duration::from_secs(8)));
        rest(&mut one)
    };
    for path in ["/", "/pw-runtime.mjs", "/stream?doc=1&since=0", "/health"] {
        for method in ["GET", "HEAD"] {
            let said = of(method, path, 5);
            assert!(
                said.starts_with("HTTP/1.1 400"),
                "{method} {path}: `{said}`"
            );
        }
    }
    assert!(of("GET", "/", 0).starts_with("HTTP/1.1 200"));
    let note = "[{\"id\":\"slow\",\"text\":\"slow\"}]";
    let mut press = serves.asked(&format!(
        "POST /command/notes.app.leave HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\
         Sec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n",
        note.len()
    ));
    std::thread::sleep(Duration::from_millis(200));
    let _ = press.write_all(note.as_bytes());
    let said = rest(&mut press);
    assert!(said.starts_with("HTTP/1.1 202"), "{said}");
}

/// A deployment takes none where it names no socket, and does not start where
/// another user could come to the one it names.
#[test]
fn a_deployment_listens_for_its_operator_where_it_says() {
    let (_built, build) = built(true);
    let (_open, open) = a_directory(0o755);
    // Among whatever else keeps it from starting, each said at once.
    let mut said = but("PW_ORIGIN", "http://app.example");
    said.push(("PW_OPERATOR_SOCKET", &open));
    let why = refused(&build, &said);
    for name in ["PW_ORIGIN", "PW_OPERATOR_SOCKET"] {
        assert!(why.iter().any(|w| w.contains(name)), "{name}: {why:?}");
    }

    let (_own, own) = a_directory(0o700);
    let said = but("PW_OPERATOR_SOCKET", &own);
    let _deployed = Deployed::start(&build, &said);
    let (status, _, why) = operate(&own, &["t.no_such"]);
    assert_eq!(status, Some(1), "{why}");
    assert!(why.contains("the program has none"), "{why}");
}

/// Where whether it committed is not known, it says so, and the name to ask
/// again under; one too long to be taken is not sent.
#[test]
fn an_operator_is_told_what_is_not_known() {
    let (_dir, socket) = a_directory(0o700);
    let host = std::os::unix::net::UnixListener::bind(&socket).expect("a socket");
    let asked = std::thread::spawn(move || {
        ["", "{\"committed\":null,\"answer\":null,\"why\":\"so\"}\n"].map(|answer| {
            let mut line = String::new();
            if let Ok((mut stream, _)) = host.accept() {
                let _ = BufReader::new(&stream).read_line(&mut line);
                let _ = stream.write_all(answer.as_bytes());
            }
            line
        })
    });
    for _ in 0..2 {
        let (status, _, why) = operate(&socket, &["--name", "n-7", "t.sell"]);
        assert_eq!(status, Some(3), "{why}");
        assert!(why.contains("--name n-7"), "{why}");
    }
    let asked = asked.join().unwrap_or_default();
    assert!(asked.iter().all(|a| a.contains("n-7")), "{asked:?}");
    let long = format!("\"{}\"", "a".repeat(64 * 1024));
    let (status, _, why) = operate(&socket, &["t.sell", &long]);
    assert_eq!(status, Some(2), "{why}");
    assert!(why.contains("at most"), "{why}");
}
