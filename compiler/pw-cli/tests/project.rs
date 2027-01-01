//! **`pw check DIR` checks a whole app** (ADR-0459): what its project file,
//! `pleris.json`, names, or each `.pw` file under it where it holds none, with
//! the standard packages. Files given by name are checked as they always were.
//!
//! The binary is run as a user runs it, as `related_files.rs` runs it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository")
}

/// A directory of one test's own, gone when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("pw-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        Scratch(dir.canonicalize().expect("a directory"))
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(&path, text).expect("written");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How `pw` ended, and all it said.
fn pw(args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pw"))
        .args(args)
        .current_dir(repository())
        .output()
        .expect("pw runs");
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn named(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

/// The `.pw` files directly in `dir`, in order.
fn files_in(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .expect("a directory")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .map(|p| p.display().to_string())
        .collect();
    files.sort();
    files
}

/// What a developer writes today: every file of the packages, then the app's.
fn the_long_command(app: &Path) -> (Option<i32>, String) {
    let packages = repository().join("packages");
    let mut args = vec!["check".to_string(), "--plain".to_string()];
    args.extend(files_in(&packages.join("pw-std")));
    args.extend(files_in(&packages.join("pw-platform-web")));
    args.extend(files_in(app));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    pw(&args)
}

#[test]
fn a_directory_is_checked_as_the_long_command_checks_it() {
    let guestbook = repository().join("examples/guestbook");
    let (code, said) = pw(&["check", "--plain", "examples/guestbook"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("no diagnostics"), "{said}");
    assert_eq!((code, said), the_long_command(&guestbook));

    // And one that is wrong says the same of it, at the same places.
    let app = Scratch::new("wrong");
    for file in files_in(&guestbook) {
        let text = std::fs::read_to_string(&file).expect("read");
        let name = Path::new(&file).file_name().expect("a name");
        app.write(
            named(Path::new(name)),
            &text.replace("    1000\n", "    \"many\"\n"),
        );
    }
    let (code, said) = pw(&["check", "--plain", named(&app.0)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("Entries.pw:35:5"), "{said}");
    assert_eq!((code, said), the_long_command(&app.0));
}

#[test]
fn a_file_named_twice_is_checked_once() {
    let (code, said) = pw(&["check", "examples/guestbook"]);
    assert_eq!(code, Some(0), "{said}");
    let twice = pw(&[
        "check",
        "examples/guestbook",
        "examples/guestbook/book.pw",
        "packages/pw-std/list.pw",
    ]);
    assert_eq!(twice, (code, said));
}

const KINDS: &str = "module shared.kinds\n\nfn kinds() -> Int !{} {\n    3\n}\n";
const APP: &str =
    "module app\n\nimport shared.kinds.{ kinds }\n\nfn all() -> Int !{} {\n    kinds()\n}\n";

#[test]
fn a_project_file_names_the_sources() {
    let dir = Scratch::new("sources");
    dir.write("shared/kinds.pw", KINDS);
    // Beside what it names, and no source of its own.
    dir.write(
        "shared/other.pw",
        "module other\n\nfn no() -> Int !{} {\n    \"no\"\n}\n",
    );
    dir.write("app/app.pw", APP);
    let app = dir.0.join("app");
    let (code, said) = pw(&["check", "--plain", named(&app)]);
    assert_eq!(code, Some(1), "without a project file: {said}");
    assert!(said.contains("shared.kinds"), "{said}");

    let project = dir.write(
        "app/pleris.json",
        r#"{ "sources": [".", "../shared/kinds.pw"] }"#,
    );
    let (code, said) = pw(&["check", "--plain", named(&app)]);
    assert_eq!(code, Some(0), "{said}");

    // A build reads the same program.
    let dist = dir.0.join("dist");
    let (code, said) = pw(&["build", "--dist", named(&dist), named(&app)]);
    assert_eq!(code, Some(0), "{said}");
    let record = std::fs::read_to_string(dist.join("sources.json")).unwrap_or_default();
    assert!(record.contains("shared/kinds.pw"), "{record}");
    assert!(!record.contains("other.pw"), "{record}");

    // Files alone are checked as given, whatever is beside them.
    std::fs::write(&project, "not JSON").expect("written");
    let (code, said) = pw(&["check", named(&dir.0.join("shared/kinds.pw"))]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said) = pw(&["check", named(&app.join("app.pw"))]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("1 file(s)"), "{said}");
}

#[test]
fn a_project_file_that_is_wrong_is_refused_by_what_is_wrong() {
    let dir = Scratch::new("malformed");
    dir.write("app.pw", "module app\n");
    dir.write("empty/README", "");
    for (text, why) in [
        ("{ sources: 1 }", "this is not JSON"),
        ("[\".\"]", "a project is an object"),
        ("{}", "`sources` is a list"),
        ("{ \"sources\": \".\" }", "`sources` is a list"),
        ("{ \"sources\": [] }", "`sources` is a list"),
        ("{ \"sources\": [\".\", 1] }", "`sources` is a list"),
        (
            "{ \"sources\": [\".\"], \"schema-lock\": \"schema.lock\" }",
            "`schema-lock` is no key of a project",
        ),
        (
            "{ \"sources\": [\".\"], \"schema_lock\": 1 }",
            "`schema_lock` is the path of a file",
        ),
        ("{ \"sources\": [\"gone.pw\"] }", "gone.pw is not there"),
        ("{ \"sources\": [\"empty\"] }", "empty holds no .pw file"),
        (
            "{ \"sources\": [\"empty/README\"] }",
            "empty/README is no .pw file",
        ),
    ] {
        dir.write("pleris.json", text);
        let (code, said) = pw(&["check", named(&dir.0)]);
        assert_eq!(code, Some(2), "{text}: {said}");
        assert!(said.contains("pleris.json: "), "{text}: {said}");
        assert!(said.contains(why), "{text}: {said}");
    }
    // The nearest file that is right.
    dir.write("pleris.json", "{ \"sources\": [\".\"] }");
    let (code, said) = pw(&["check", named(&dir.0)]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn what_is_a_tools_is_no_source_and_a_link_is_followed_once() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new("walk");
    let wrong = KINDS.replace('3', "\"3\"");
    dir.write("app/app.pw", APP);
    // A source, by any name an app gives its directory, and through a link.
    dir.write("app/dist/more.pw", "module more\n");
    dir.write("shared/kinds.pw", KINDS);
    let app = dir.0.join("app");
    let link = |to: &Path, name: &str| symlink(to, app.join(name)).expect("a link");
    link(&dir.0.join("shared"), "linked");
    let (code, before) = pw(&["check", "--plain", named(&app)]);
    assert_eq!(code, Some(0), "{before}");
    let files = files_in(&repository().join("packages/pw-std")).len()
        + files_in(&repository().join("packages/pw-platform-web")).len();
    assert!(
        before.contains(&format!("{} file(s)", files + 3)),
        "{before}"
    );

    // What a tool keeps there, and what Emacs marks an unsaved file with.
    dir.write("app/node_modules/one/kinds.pw", &wrong);
    dir.write("app/.git/kinds.pw", &wrong);
    dir.write("app/.kinds.pw", &wrong);
    link(Path::new("someone@here.1234"), ".#app.pw");
    link(Path::new("nowhere.pw"), "gone.pw");
    // And links that lead back, to where it began and to each other.
    link(&app, "again");
    link(&dir.0, "above");
    dir.write("shared/README", "");
    symlink(&app, dir.0.join("shared/back")).expect("a link");
    assert_eq!(pw(&["check", "--plain", named(&app)]), (code, before));
}

#[test]
fn a_project_is_held_to_the_schema_lock_it_names() {
    let dir = Scratch::new("lock");
    let note = "module Notes\n\ntype Note = Note { id: String, text: String }\n\ntable Notes\n    row Note\n    key id\n";
    let source = dir.write("app/Notes.pw", note);
    let app = dir.0.join("app");
    let built = dir.0.join("built");
    let (code, said) = pw(&["build", "--dist", named(&built), named(&source)]);
    assert_eq!(code, Some(0), "{said}");
    let _ = std::fs::copy(built.join("build/schema.lock"), app.join("schema.lock"));
    dir.write(
        "app/pleris.json",
        r#"{ "sources": ["."], "schema_lock": "schema.lock" }"#,
    );
    let (code, said) = pw(&["check", named(&app)]);
    assert_eq!(code, Some(0), "{said}");

    // A field dropped without a word, of a table that is released.
    dir.write("app/Notes.pw", &note.replace(", text: String", ""));
    let (code, said) = pw(&["check", "--plain", named(&app)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("PW0366"), "{said}");

    // Its tests are of the program that is checked, and of no other.
    let (code, said) = pw(&["test", "--plain", named(&app)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("PW0366"), "{said}");

    // One project named in two ways is held to one lock.
    dir.write("app/Notes.pw", note);
    let again = dir.0.join("app/../app");
    let (code, said) = pw(&["check", named(&app), named(&again)]);
    assert_eq!(code, Some(0), "{said}");
    dir.write("app/Notes.pw", &note.replace(", text: String", ""));

    // The lock given is the one asked for.
    let (code, said) = pw(&["build", "--dist", named(&built), named(&source)]);
    assert_eq!(code, Some(0), "{said}");
    let other = built.join("build/schema.lock");
    let (code, said) = pw(&["check", "--schema-lock", named(&other), named(&app)]);
    assert_eq!(code, Some(0), "{said}");

    // Two projects held to two locks are no one program.
    dir.write("other/Other.pw", "module Other\n");
    dir.write(
        "other/pleris.json",
        r#"{ "sources": ["."], "schema_lock": "../built/build/schema.lock" }"#,
    );
    let (code, said) = pw(&["check", named(&app), named(&dir.0.join("other"))]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("two schema locks"), "{said}");

    let _ = std::fs::remove_file(app.join("schema.lock"));
    let (code, said) = pw(&["check", named(&app)]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("schema.lock"), "{said}");
}
