//! **A production deployment, as a process of its own** (ADR-0396): the
//! binary Cargo builds, given a deployment's environment. It is refused at
//! start for every reason that holds, each said; stated whole, it waits for its
//! databases, then serves its program and nothing of the development
//! server's; and it names what it sends with its own key. What each refusal reads, and each route, is
//! `src/tests/production_host.rs`'s.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

const SERVER: &str = env!("CARGO_BIN_EXE_pw-dev-server");

/// A page the build marks, whose rows are named, and one a query fills.
const APP: &str = "module t\n\n\
public query Greeting() -> String !{} {\n    \"hello\"\n}\n\n\
page Home() {\n    route \"/\"\n\n    signal rows: List<Int> = [1, 2]\n\n    view {\n        \
<title>Home</title>\n        {#each rows as n (n)}<p>{n}</p>{/each}\n    }\n}\n\n\
page Bound() {\n    route \"/bound\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Bound</title>\n        <p>{greeting}</p>\n    }\n}\n";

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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = tempfile::TempDir::with_prefix("pw-production-").expect("a temporary directory");
    let mut units = Vec::new();
    for source in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(root.join(source))
            .expect(source)
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for path in paths {
            let src = std::fs::read_to_string(&path).expect("a source");
            units.push(unit(&path.display().to_string(), src));
        }
    }
    units.push(unit("t.pw", APP.to_string()));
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
    let deadline = Instant::now() + Duration::from_secs(20);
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
        let mut command = command(build, port, said);
        let child = command.stdout(Stdio::piped()).spawn().expect("it runs");
        let mut deployed = Deployed { child, port };
        listens(&mut deployed.child, port);
        deployed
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
    ];
    let said = refused(&unpackaged, &production);
    let each = [
        "PW_ORIGIN",
        "PW_FEED_TRANSACTIONS",
        "guest identity",
        "optimize-assets.mjs",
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
/// database has answered.
#[test]
fn a_deployment_does_not_listen_until_its_database_has_answered() {
    let (_dir, build) = built(true);
    let database = TcpListener::bind(("127.0.0.1", 0)).expect("a database");
    let at = database.local_addr().expect("its address").port();
    let url = format!("host=127.0.0.1 port={at} user=u dbname=x sslmode=disable");
    let port = free_port();
    let child = command(&build, port, &but("PW_STORE_DATABASE_URL", &url)).spawn();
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
