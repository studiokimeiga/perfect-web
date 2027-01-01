//! **`pw new NAME` writes an app that checks, builds and is served**
//! (ADR-0459), outside the repository, as whoever starts one has it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A directory of one test's own, gone when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("pw-new-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        Scratch(dir.canonicalize().expect("a directory"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How `pw` ended in `dir`, and all it said.
fn pw(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pw"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("pw runs");
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn a_new_app_checks_and_builds_where_it_is() {
    let dir = Scratch::new("app");
    let (code, said) = pw(&dir.0, &["new", "my-notes"]);
    assert_eq!(code, Some(0), "{said}");
    let app = dir.0.join("my-notes");
    // The app the guide ends with, and not one that was right once.
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/Notes.pw");
    assert_eq!(read(app.join("Notes.pw")), read(example));
    assert_eq!(read(app.join("pleris.json")), "{ \"sources\": [\".\"] }\n");
    let (code, said) = pw(&app, &["check", "."]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said) = pw(&app, &["fmt", "--check", "Notes.pw"]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said) = pw(&app, &["build", "--dist", "dist", "."]);
    assert_eq!(code, Some(0), "{said}");
    assert!(app.join("dist/pw-runtime.mjs").is_file(), "{said}");
    assert_eq!(read(app.join(".gitignore")), "dist/\n");
    // What it says to run is what was run here, and a server that a checkout
    // builds.
    let readme = read(app.join("README.md"));
    assert!(readme.starts_with("# my-notes\n"), "{readme}");
    assert!(
        readme.contains("\npw check .\npw build --dist dist .\n"),
        "{readme}"
    );
    // It is committed with the app, so it says nothing of one machine, and
    // the server is had before it is run.
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let checkout = checkout.canonicalize().unwrap_or_default();
    for one in [&checkout, &dir.0] {
        assert!(!readme.contains(&*one.to_string_lossy()), "{readme}");
    }
    let built = readme.find("cargo build -p pw-dev-server");
    let run = readme.find("PW_IDENTITY=dev-accounts pw-dev-server dist\n");
    assert!(built.is_some() && built < run, "{readme}");
    // It is checked again with its build beside it.
    let (code, said) = pw(&app, &["check", "."]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn nothing_that_is_there_is_written_over() {
    let dir = Scratch::new("there");
    let kept = dir.0.join("mine/README.md");
    let made = std::fs::create_dir_all(dir.0.join("mine"))
        .and_then(|()| std::fs::write(&kept, "mine"))
        .and_then(|()| std::fs::create_dir(dir.0.join("empty")));
    assert!(made.is_ok(), "{made:?}");
    let (code, said) = pw(&dir.0, &["new", "mine"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("mine is not empty"), "{said}");
    assert_eq!(read(kept), "mine");
    assert!(!dir.0.join("mine/Notes.pw").exists());
    let (code, said) = pw(&dir.0, &["new", "mine/README.md"]);
    assert_eq!(code, Some(2), "{said}");
    // An empty directory is one to start in, by any path to it.
    let (code, said) = pw(&dir.0.join("empty"), &["new", "."]);
    assert_eq!(code, Some(0), "{said}");
    let readme = read(dir.0.join("empty/README.md"));
    assert!(readme.starts_with("# empty\n"), "{readme}");
    // An empty name is no directory, and least of all this one.
    let bare = dir.0.join("bare");
    assert!(std::fs::create_dir(&bare).is_ok());
    let (code, said) = pw(&bare, &["new", ""]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("an app needs a name"), "{said}");
    assert!(std::fs::read_dir(&bare).is_ok_and(|mut held| held.next().is_none()));
    for args in [&["new"][..], &["new", "one", "two"], &["new", "--help"]] {
        let (code, said) = pw(&dir.0, args);
        assert_eq!(code, Some(2), "{said}");
        assert!(said.contains("usage: pw new NAME"), "{said}");
    }
    assert!(!dir.0.join("one").exists());
}

/// A server that is ended when it is dropped.
struct Serving(Child);

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The development server is another package's, which this one's tests do not
/// build:
///
/// ```sh
/// just e14-new-app-served
/// ```
#[test]
#[ignore = "needs pw-dev-server, built beside pw"]
fn a_new_app_is_served_from_outside_the_repository() {
    let server = Path::new(env!("CARGO_BIN_EXE_pw")).with_file_name("pw-dev-server");
    assert!(server.is_file(), "build pw-dev-server first");
    let dir = Scratch::new("served");
    let (code, said) = pw(&dir.0, &["new", "notes"]);
    assert_eq!(code, Some(0), "{said}");
    let app = dir.0.join("notes");
    let (code, said) = pw(&app, &["build", "--dist", "dist", "."]);
    assert_eq!(code, Some(0), "{said}");
    let free = TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr());
    let port = free.map(|at| at.port()).unwrap_or_default();
    let child = Command::new(server)
        .arg("dist")
        .current_dir(&app)
        .env("PORT", port.to_string())
        .env("PW_IDENTITY", "dev-accounts")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the server runs");
    let mut serving = Serving(child);
    let output = serving.0.stdout.take().expect("what it says");
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let _ = tell.send(line);
        }
    });
    let listening = format!("pw dev server on {port}");
    let mut lines = std::iter::from_fn(|| told.recv_timeout(Duration::from_secs(60)).ok());
    assert!(lines.any(|line| line == listening), "it listens");
    let mut answer = String::new();
    let asked = TcpStream::connect(("127.0.0.1", port)).and_then(|mut stream| {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")?;
        stream.read_to_string(&mut answer)
    });
    assert!(answer.starts_with("HTTP/1.1 200"), "{asked:?}: {answer}");
    assert!(answer.contains("<h1>My notes</h1>"), "{answer}");
}
