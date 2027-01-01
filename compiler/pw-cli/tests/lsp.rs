//! **`pw lsp` says in an editor what `pw check` says** (ADR-0459).
//!
//! The real binary, spoken to as an editor speaks to it. Whatever it writes
//! that is no message fails the test that reads it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// How long an answer may take, on a machine that is busy.
const PATIENCE: Duration = Duration::from_secs(20);

/// A directory of one test's own, gone when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("pw-lsp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        Scratch(dir.canonicalize().expect("a directory"))
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(&path, text).expect("written");
        self.uri(name)
    }

    fn uri(&self, name: &str) -> String {
        format!("file://{}", self.0.join(name).display())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One message of the server's, as the protocol frames it.
fn message(output: &mut impl BufRead) -> Option<Value> {
    let mut header = String::new();
    output.read_line(&mut header).ok()?;
    let length = header.strip_prefix("Content-Length: ")?.trim().parse();
    output.read_line(&mut header).ok()?;
    let mut body = vec![0; length.ok()?];
    output.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

struct Editor {
    server: Child,
    input: Option<ChildStdin>,
    messages: Receiver<Value>,
    asked: i64,
    /// Each file's findings, as the server last told them.
    shown: BTreeMap<String, Vec<Value>>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

impl Editor {
    /// A server that nothing has been said to.
    fn silent() -> Editor {
        let mut server = Command::new(env!("CARGO_BIN_EXE_pw"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("pw runs");
        let input = server.stdin.take();
        let mut output = BufReader::new(server.stdout.take().expect("its output"));
        let (send, messages) = channel();
        std::thread::spawn(move || {
            while let Some(said) = message(&mut output) {
                if send.send(said).is_err() {
                    return;
                }
            }
        });
        Editor {
            server,
            input,
            messages,
            asked: 0,
            shown: BTreeMap::new(),
        }
    }

    fn new() -> Editor {
        let mut editor = Editor::silent();
        let answer = editor.ask("initialize", json!({ "capabilities": {} }));
        let can = &answer["result"]["capabilities"];
        assert_eq!(can["positionEncoding"], "utf-16", "{answer}");
        assert_eq!(can["textDocumentSync"]["change"], 1, "{answer}");
        editor.tell("initialized", json!({}));
        editor
    }

    fn write(&mut self, bytes: &[u8]) {
        let input = self.input.as_mut().expect("its input");
        let written = input.write_all(bytes).and_then(|()| input.flush());
        assert!(written.is_ok(), "the server no longer reads: {written:?}");
    }

    fn send(&mut self, message: Value) {
        self.write(framed(&message).as_bytes());
    }

    fn tell(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// The server's next message, its findings noted.
    fn next(&mut self) -> Value {
        let next = self.messages.recv_timeout(PATIENCE);
        assert!(next.is_ok(), "the server said nothing: {next:?}");
        let said = next.unwrap_or_default();
        if said["method"] == "textDocument/publishDiagnostics" {
            let told = &said["params"];
            let found = told["diagnostics"].as_array().cloned().unwrap_or_default();
            // Left out, or a list: an editor may refuse the rest over a null.
            let null = |f: &Value| f.get("relatedInformation") == Some(&Value::Null);
            assert!(!found.iter().any(null), "{said}");
            self.shown
                .insert(told["uri"].as_str().unwrap_or_default().to_string(), found);
        }
        said
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        let id = self.asked;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let said = self.next();
            if said["id"] == id {
                return said;
            }
        }
    }

    /// Wait until `uri`'s findings are told, of `version` where it is open, and
    /// for all that is told with them.
    fn told(&mut self, uri: &str, version: Option<i64>) {
        loop {
            let said = self.next();
            let told = &said["params"];
            if told["uri"] == uri && told["version"].as_i64() == version {
                break;
            }
        }
        self.ask("pw/nothing", Value::Null);
    }

    fn open(&mut self, uri: &str, text: &str) {
        self.tell(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "pleris", "version": 1, "text": text } }),
        );
        self.told(uri, Some(1));
    }

    fn change(&mut self, uri: &str, version: i64, text: &str) {
        self.tell(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text }],
            }),
        );
        self.told(uri, Some(version));
    }

    fn close(&mut self, uri: &str) {
        self.tell(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
    }

    /// The codes shown for a file, in order.
    fn codes(&self, uri: &str) -> Vec<&str> {
        self.shown
            .get(uri)
            .into_iter()
            .flatten()
            .map(|found| found["code"].as_str().unwrap_or("none"))
            .collect()
    }

    fn ended(&mut self) -> Option<i32> {
        self.server.wait().ok()?.code()
    }
}

fn framed(message: &Value) -> String {
    let body = message.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

const KINDS: &str = "module kinds\n\nfn kinds() -> Int !{} {\n    3\n}\n";
const APP: &str = "module app\n\nimport kinds.{ kinds }\n\nfn all() -> Int !{} {\n    kinds()\n}\n";

#[test]
fn an_edit_is_checked_as_it_is_typed_and_the_disk_is_not() {
    let dir = Scratch::new("unsaved");
    let app = dir.write("app.pw", APP);
    let kinds = dir.write("kinds.pw", KINDS);
    let mut editor = Editor::new();
    editor.open(&app, APP);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);

    let wrong = APP.replace("    kinds()", "    \"three\"");
    editor.change(&app, 2, &wrong);
    assert_eq!(editor.codes(&app), ["PW0606"], "{:?}", editor.shown);
    let found = &editor.shown[&app][0];
    assert_eq!(
        found["range"]["start"],
        json!({ "line": 5, "character": 4 })
    );
    assert_eq!(found["range"]["end"], json!({ "line": 5, "character": 11 }));
    assert_eq!(found["severity"], 1);
    assert_eq!(
        found["relatedInformation"].as_array().map(Vec::len),
        Some(1)
    );
    let disk = std::fs::read_to_string(dir.0.join("app.pw")).unwrap_or_default();
    assert_eq!(disk, APP, "nothing is written");

    // What a change does to a file that is not open is told of that file, and
    // taken back.
    editor.change(&app, 3, APP);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
    editor.open(&kinds, KINDS);
    editor.close(&app);
    let wrong = KINDS.replace("Int", "String").replace('3', "\"3\"");
    editor.change(&kinds, 2, &wrong);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    assert_eq!(editor.codes(&app), ["PW0606"], "{:?}", editor.shown);
    editor.change(&kinds, 3, KINDS);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);

    // A file that is closed is the disk's again, and with none open there is
    // nothing to show.
    editor.change(&kinds, 4, &wrong);
    assert_eq!(editor.codes(&app), ["PW0606"], "{:?}", editor.shown);
    editor.close(&kinds);
    editor.told(&app, None);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);

    // What another program wrote is read when a file is saved.
    editor.open(&app, APP);
    dir.write("kinds.pw", &KINDS.replace('3', "\"3\""));
    editor.tell(
        "textDocument/didSave",
        json!({ "textDocument": { "uri": app } }),
    );
    editor.told(&kinds, None);
    assert_eq!(editor.codes(&kinds), ["PW0606"], "{:?}", editor.shown);
}

const SHELL: &str = "module shell\n\nsession layout Shell {\n    view {\n        <header><p>Shell</p></header>\n        <slot />\n    }\n}\n";
const PAGE: &str = "module page\n\nimport shell.{ Shell }\n\npage P() {\n    route  \"/p\"\n    layout Shell\n\n    view {\n        <title>P</title>\n        <p>🎈 {gone}</p>\n    }\n}\n";

#[test]
fn a_note_is_in_its_own_file_and_a_column_is_counted_as_editors_count() {
    let dir = Scratch::new("related");
    // A name that a URI must write otherwise.
    let shell = dir.write("a shell.pw", SHELL).replace(' ', "%20");
    let page = dir.write("page.pw", PAGE);
    let mut editor = Editor::new();
    editor.open(&page, PAGE);
    let found = editor.shown[&page].clone();
    let of = |code: &str| {
        let one = found.iter().find(|f| f["code"] == code);
        one.cloned().unwrap_or_default()
    };
    let note = &of("PW5046")["relatedInformation"][0];
    assert_eq!(note["location"]["uri"], shell, "{found:?}");
    let at = json!({ "line": 2, "character": 15 });
    assert_eq!(note["location"]["range"]["start"], at, "{found:?}");
    assert_eq!(note["message"], "`Shell` is declared `session` here");

    // `<p>`, a balloon of two units, a space and a brace.
    let gone = found.iter().find(|f| f["range"]["start"]["line"] == 10);
    let range = gone.map(|f| f["range"].clone()).unwrap_or_default();
    assert_eq!(range["start"]["character"], 15, "{found:?}");
    assert_eq!(range["end"]["character"], 19, "{found:?}");
}

#[test]
fn a_file_that_does_not_parse_is_wrong_alone() {
    let dir = Scratch::new("broken");
    let kinds = dir.write("kinds.pw", KINDS);
    let app = dir.write("app.pw", APP);
    let mut editor = Editor::new();
    editor.open(&app, APP);
    editor.open(&kinds, KINDS);
    editor.change(&kinds, 2, &KINDS.replace("3", "3 +"));
    let codes = editor.codes(&kinds);
    assert_eq!(codes.first(), Some(&"PW0009"), "{:?}", editor.shown);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
    // The rest is checked on beside it.
    editor.change(&app, 2, &APP.replace("kinds()", "\"three\""));
    assert_eq!(editor.codes(&app), ["PW0606"], "{:?}", editor.shown);
    editor.change(&app, 3, APP);
    editor.change(&kinds, 3, KINDS);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);

    // A note in a text that is no longer there is not shown.
    let dir = Scratch::new("broken-note");
    let shell = dir.write("shell.pw", SHELL);
    let page = dir.write("page.pw", PAGE);
    editor.open(&shell, SHELL);
    editor.open(&page, PAGE);
    let notes = |editor: &Editor| {
        let found = editor.shown[&page].iter();
        found
            .filter(|f| f["code"] == "PW5046")
            .map(|f| f["relatedInformation"].as_array().map_or(0, Vec::len))
            .collect::<Vec<_>>()
    };
    assert_eq!(notes(&editor), [1], "{:?}", editor.shown);
    editor.change(&shell, 2, &SHELL.replace("<slot />", "<slot"));
    editor.change(&page, 2, &format!("{PAGE}\n"));
    assert_eq!(notes(&editor), [0], "{:?}", editor.shown);

    // One that never did shows why, as `pw check` says it.
    let dir = Scratch::new("never");
    let app = dir.write("app.pw", "module app\n\nfn all( {\n");
    editor.open(&app, "module app\n\nfn all( {\n");
    assert_ne!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
}

#[test]
fn a_file_is_checked_with_the_program_it_is_part_of() {
    let dir = Scratch::new("which");
    dir.write("shared/kinds.pw", KINDS);
    let app = dir.write("app/pages/app.pw", APP);
    let mut editor = Editor::new();
    // Nothing says what `kinds` is.
    editor.open(&app, APP);
    let alone = editor.codes(&app).len();
    assert_ne!(alone, 0, "{:?}", editor.shown);
    // A project file above it does.
    let project = r#"{ "sources": ["pages", "../shared"] }"#;
    dir.write("app/pleris.json", project);
    editor.change(&app, 2, APP);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
    // One to be saved among its sources is one of them.
    let more = dir.uri("app/pages/more.pw");
    editor.open(&more, "module more\n\nfn more() -> Int !{} {\n    1\n}\n");
    let uses = APP.replace("kinds.{ kinds }", "more.{ more }");
    editor.change(&app, 3, &uses.replace("kinds()", "more()"));
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
    editor.change(&app, 4, APP);

    // One the project does not name is its own directory's.
    let beside = "module beside\n\nfn all() -> Int !{} {\n    2\n}\n";
    let other = dir.write("app/other/beside.pw", beside);
    dir.write("app/other/under/wrong.pw", &beside.replace('2', "\"2\""));
    editor.open(&other, beside);
    assert_eq!(editor.codes(&other), [""; 0], "{:?}", editor.shown);
    let under = dir.uri("app/other/under/wrong.pw");
    assert_eq!(editor.codes(&under), [""; 0], "{:?}", editor.shown);
    editor.change(&other, 2, &beside.replace('2', "\"2\""));
    assert_eq!(editor.codes(&other), ["PW0606"], "{:?}", editor.shown);
    // And a buffer that was never saved is alone.
    let untitled = "untitled:Untitled-1";
    editor.open(untitled, &beside.replace('2', "\"2\""));
    assert_eq!(editor.codes(untitled), ["PW0606"], "{:?}", editor.shown);

    // Of a project that cannot be read, each open file says so.
    dir.write("app/pleris.json", r#"{ "source": ["pages"] }"#);
    editor.change(&app, 5, APP);
    let said = json!(editor.shown[&app]).to_string();
    assert!(said.contains("this program is not checked"), "{said}");
    assert!(said.contains("`source` is no key"), "{said}");
    dir.write("app/pleris.json", project);
    editor.change(&app, 6, APP);
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
}

#[test]
fn a_program_is_held_to_its_projects_schema_lock() {
    let dir = Scratch::new("lock");
    let notes = "module Notes\n\ntype Note = Note { id: String, text: String }\n\ntable Notes\n    row Note\n    key id\n";
    let uri = dir.write("Notes.pw", notes);
    let built = dir.0.join("built");
    let made = Command::new(env!("CARGO_BIN_EXE_pw"))
        .args(["build", "--dist"])
        .args([&built, &dir.0.join("Notes.pw")])
        .stdout(Stdio::null())
        .status();
    assert!(made.is_ok_and(|status| status.success()));
    let _ = std::fs::copy(built.join("build/schema.lock"), dir.0.join("schema.lock"));
    dir.write(
        "pleris.json",
        r#"{ "sources": ["Notes.pw"], "schema_lock": "schema.lock" }"#,
    );
    let mut editor = Editor::new();
    editor.open(&uri, notes);
    assert_eq!(editor.codes(&uri), [""; 0], "{:?}", editor.shown);
    editor.change(&uri, 2, &notes.replace(", text: String", ""));
    assert_eq!(editor.codes(&uri), ["PW0366"], "{:?}", editor.shown);
}

#[test]
fn a_file_beside_a_project_that_names_it_is_the_projects() {
    let dir = Scratch::new("beside");
    // `kinds` needs `base`, which is in neither's directory, and no project
    // file is above either.
    let based = "module kinds\n\nimport base.{ base }\n\nfn kinds() -> Int !{} {\n    base()\n}\n";
    let kinds = dir.write("shared/kinds.pw", based);
    dir.write(
        "lib/base.pw",
        "module base\n\nfn base() -> Int !{} {\n    1\n}\n",
    );
    dir.write(
        "app/pleris.json",
        r#"{ "sources": [".", "../shared/kinds.pw", "../lib/base.pw"] }"#,
    );
    let app = dir.write("app/app.pw", APP);
    let mut editor = Editor::new();
    // Nothing has led to a project yet.
    editor.open(&kinds, based);
    assert_ne!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    editor.open(&app, APP);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    editor.change(&kinds, 2, &based.replace("base()\n", "\"1\"\n"));
    assert_eq!(editor.codes(&kinds), ["PW0606"], "{:?}", editor.shown);
    editor.change(&kinds, 3, based);
    // It stays the project's when what led there is closed.
    editor.close(&app);
    editor.change(&kinds, 4, &format!("{based}\n"));
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
}

#[test]
fn a_file_of_a_project_that_cannot_be_read_is_not_checked() {
    let dir = Scratch::new("unread");
    let based = "module kinds\n\nimport base.{ base }\n\nfn kinds() -> Int !{} {\n    base()\n}\n";
    let kinds = dir.write("shared/kinds.pw", based);
    let base = "module base\n\nfn base() -> Int !{} {\n    1\n}\n";
    let sources = r#"{ "sources": [".", "../shared/kinds.pw", "../lib/base.pw"] }"#;
    let gone = sources.replace("base.pw", "gone.pw");
    dir.write("app/pleris.json", &gone);
    dir.write("lib/base.pw", base);
    let app = dir.write("app/app.pw", APP);
    let mut editor = Editor::new();
    // Not even at first, where its file says what it names.
    editor.open(&app, APP);
    editor.open(&kinds, based);
    let not_checked = |editor: &Editor, uri: &str, why: &str| {
        assert_eq!(editor.codes(uri), ["none"], "{:?}", editor.shown);
        let said = editor.shown[uri][0]["message"].as_str().unwrap_or_default();
        assert!(said.contains("this program is not checked"), "{said}");
        assert!(said.contains(why), "{said}");
    };
    not_checked(&editor, &app, "gone.pw is not there");
    not_checked(&editor, &kinds, "gone.pw is not there");
    let saved = |editor: &mut Editor, version: i64| {
        editor.change(
            &kinds,
            version,
            &format!("{based}{}", "\n".repeat(version as usize)),
        );
    };
    dir.write("app/pleris.json", sources);
    saved(&mut editor, 2);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    // Nor when it is no project any more, nor when what led there is closed.
    dir.write("app/pleris.json", "{ \"sources\": [");
    saved(&mut editor, 3);
    not_checked(&editor, &kinds, "this is not JSON");
    editor.close(&app);
    saved(&mut editor, 4);
    not_checked(&editor, &kinds, "this is not JSON");
    // One it does not name is no part of it.
    let other = dir.write("shared/other.pw", "module other\n");
    editor.open(&other, "module other\n");
    assert_eq!(editor.codes(&other), [""; 0], "{:?}", editor.shown);
    dir.write("app/pleris.json", sources);
    saved(&mut editor, 5);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
}

#[test]
fn what_a_project_names_is_the_directorys_once_no_file_of_the_project_is_open() {
    let dir = Scratch::new("left");
    let wrong = "module kinds\n\nfn kinds() -> Int !{} {\n    \"1\"\n}\n";
    dir.write("shared/kinds.pw", wrong);
    let kinds = dir.uri("shared/kinds.pw");
    dir.write(
        "app/pleris.json",
        r#"{ "sources": [".", "../shared/kinds.pw"] }"#,
    );
    let other = dir.write("shared/other.pw", "module other\n");
    let app = dir.write("app/app.pw", APP);
    let mut editor = Editor::new();
    editor.open(&app, APP);
    editor.open(&other, "module other\n");
    assert_eq!(editor.codes(&kinds), ["PW0606"], "{:?}", editor.shown);
    editor.close(&app);
    editor.change(&other, 2, "module other\n\n");
    assert_eq!(editor.codes(&kinds), ["PW0606"], "{:?}", editor.shown);
}

#[test]
fn of_two_projects_that_name_a_file_the_one_that_can_be_read_has_it() {
    let dir = Scratch::new("either");
    let based = "module kinds\n\nimport base.{ base }\n\nfn kinds() -> Int !{} {\n    base()\n}\n";
    let kinds = dir.write("shared/kinds.pw", based);
    dir.write(
        "lib/base.pw",
        "module base\n\nfn base() -> Int !{} {\n    1\n}\n",
    );
    let sources = r#"{ "sources": [".", "../shared/kinds.pw", "../lib/base.pw"] }"#;
    let mut editor = Editor::new();
    for project in ["a", "b"] {
        dir.write(&format!("{project}/pleris.json"), sources);
        let app = dir.write(&format!("{project}/app.pw"), APP);
        editor.open(&app, APP);
    }
    editor.open(&kinds, based);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    dir.write("a/pleris.json", "{");
    editor.change(&kinds, 2, &format!("{based}\n"));
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    // Of two that cannot be, it is not checked.
    dir.write("b/pleris.json", "{");
    editor.change(&kinds, 3, based);
    assert_eq!(editor.codes(&kinds), ["none"], "{:?}", editor.shown);
}

#[test]
fn a_nearest_project_that_cannot_be_read_has_what_it_last_named() {
    let dir = Scratch::new("nearest");
    let based = "module kinds\n\nimport base.{ base }\n\nfn kinds() -> Int !{} {\n    base()\n}\n";
    let kinds = dir.write("a/kinds.pw", based);
    dir.write(
        "lib/base.pw",
        "module base\n\nfn base() -> Int !{} {\n    1\n}\n",
    );
    let own = r#"{ "sources": ["app.pw", "kinds.pw", "../lib/base.pw"] }"#;
    dir.write("a/pleris.json", own);
    dir.write("b/pleris.json", &own.replace("\"kinds", "\"../a/kinds"));
    let first = dir.write("a/app.pw", APP);
    let second = dir.write("b/app.pw", APP);
    let spare = dir.write("a/spare.pw", "module spare\n");
    let mut editor = Editor::new();
    editor.open(&first, APP);
    editor.open(&second, APP);
    editor.open(&spare, "module spare\n");
    editor.open(&kinds, based);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);

    dir.write("a/pleris.json", "{");
    editor.change(&kinds, 2, &format!("{based}\n"));
    assert_eq!(editor.codes(&first), ["none"], "{:?}", editor.shown);
    // The other names it too, and can be read.
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    // It never named this one.
    assert_eq!(editor.codes(&spare), [""; 0], "{:?}", editor.shown);

    // One that never said what it names has what is under it.
    dir.write("c/pleris.json", "{");
    let under = dir.write("c/under.pw", "module under\n");
    editor.open(&under, "module under\n");
    assert_eq!(editor.codes(&under), ["none"], "{:?}", editor.shown);
}

#[test]
fn two_programs_with_one_file_do_not_take_back_each_others_findings() {
    let dir = Scratch::new("shared");
    // `app` finds nothing in `kinds`, and `bare`, which does not name what it
    // needs, does.
    let based = "module kinds\n\nimport base.{ base }\n\nfn kinds() -> Int !{} {\n    base()\n}\n";
    let kinds = dir.write("shared/kinds.pw", based);
    dir.write(
        "shared/base.pw",
        "module base\n\nfn base() -> Int !{} {\n    1\n}\n",
    );
    dir.write("app/pleris.json", r#"{ "sources": [".", "../shared"] }"#);
    dir.write(
        "bare/pleris.json",
        r#"{ "sources": [".", "../shared/kinds.pw"] }"#,
    );
    let app = dir.write("app/app.pw", APP);
    let bare = dir.write("bare/app.pw", APP);
    let mut editor = Editor::new();
    editor.open(&app, APP);
    editor.open(&kinds, based);
    assert_eq!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    editor.open(&bare, APP);
    assert_ne!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    // The one that finds nothing is checked last, and takes nothing back.
    editor.change(&app, 2, &format!("{APP}\n"));
    assert_ne!(editor.codes(&kinds), [""; 0], "{:?}", editor.shown);
    // What both say is shown once.
    editor.change(&kinds, 2, &KINDS.replace('3', "\"3\""));
    assert_eq!(editor.codes(&kinds), ["PW0606"], "{:?}", editor.shown);
}

#[test]
fn an_expression_nested_deep_ends_nothing() {
    let dir = Scratch::new("deep");
    let app = dir.write("app.pw", APP);
    let deep = format!("{}1{}", "(".repeat(4000), ")".repeat(4000));
    let mut editor = Editor::new();
    editor.open(&app, &APP.replace("kinds()", &deep));
    editor.change(&app, 2, "module app\n");
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
}

const OUTLINE: &str = "module Books

import List

type Kind = | Novel(Int) | Essay

type Book = Book { title: String, kind: Kind }

table Books
    row Book
    key title

opaque type Shelf = String

query Titles() -> List<String> !{} {
    []
}

test \"one is one\" {
    expect 1 == 1
}

page P() {
    route \"/p\"

    fn shout(word: String) -> String !{} {
        word
    }

    view {
        <title>P</title>
    }
}
";

/// An outline: each name, its kind's number, and what is in it, by two spaces.
fn outline(symbols: &Value, by: &str) -> Vec<String> {
    let mut out = Vec::new();
    for symbol in symbols.as_array().into_iter().flatten() {
        let name = symbol["name"].as_str().unwrap_or_default();
        out.push(format!("{by}{name} {}", symbol["kind"]));
        out.extend(outline(&symbol["children"], &format!("{by}  ")));
    }
    out
}

#[test]
fn an_outline_is_what_the_file_declares() {
    let dir = Scratch::new("outline");
    let books = dir.write("Books.pw", OUTLINE);
    let mut editor = Editor::new();
    editor.open(&books, OUTLINE);
    let of = json!({ "textDocument": { "uri": books } });
    let declared = [
        "Kind 10",
        "  Novel 22",
        "  Essay 22",
        "Book 23",
        "  title 8",
        "  kind 8",
        "Books 23",
        "Shelf 23",
        "Titles 12",
        "one is one 12",
        "P 5",
        "  shout 12",
    ];
    let said = editor.ask("textDocument/documentSymbol", of.clone());
    // And none of what the compiler writes for a table.
    assert_eq!(outline(&said["result"], ""), declared, "{said}");
    let titles = said["result"][4].clone();
    assert_eq!(titles["detail"], "query", "{titles}");
    let place = |line: u64, character: u64| json!({ "line": line, "character": character });
    assert_eq!(titles["range"]["start"], place(14, 0), "{titles}");
    assert_eq!(titles["range"]["end"], place(16, 1), "{titles}");
    assert_eq!(titles["selectionRange"]["start"], place(14, 6), "{titles}");
    assert_eq!(titles["selectionRange"]["end"], place(14, 12), "{titles}");

    // A test's sentence is no name to be told of.
    assert_eq!(editor.over(&books, place(18, 8)), Value::Null);

    // While a word is half typed, the rest is still there.
    editor.change(&books, 2, &OUTLINE.replace("    []", "    [ +"));
    let said = editor.ask("textDocument/documentSymbol", of);
    let names = outline(&said["result"], "");
    assert_eq!(names.first(), Some(&"Kind 10".to_string()), "{said}");
    assert!(names.contains(&"Titles 12".to_string()), "{said}");

    let other = json!({ "textDocument": { "uri": dir.uri("other.pw") } });
    let said = editor.ask("textDocument/documentSymbol", other);
    assert_eq!(said.get("result"), Some(&Value::Null), "{said}");
}

#[test]
fn a_file_is_formatted_as_pw_fmt_formats_it() {
    let dir = Scratch::new("format");
    let ugly = "module app\nfn one( a:Int )->Int !{} { a+1 }\n\n\n\nfn two() -> String !{} {\n\"\u{1f388}\" }";
    let app = dir.write("app.pw", ugly);
    let mut editor = Editor::new();
    editor.open(&app, ugly);
    let asked = json!({
        "textDocument": { "uri": app },
        "options": { "tabSize": 2, "insertSpaces": true },
    });
    let said = editor.ask("textDocument/formatting", asked.clone());
    let made = Command::new(env!("CARGO_BIN_EXE_pw"))
        .args(["fmt", "app.pw"])
        .current_dir(&dir.0)
        .output();
    assert!(made.is_ok_and(|made| made.status.success()));
    let formatted = std::fs::read_to_string(dir.0.join("app.pw")).unwrap_or_default();
    assert_ne!(formatted, ugly);
    let whole = json!([{
        "range": {
            "start": { "line": 0, "character": 0 },
            // The last line, `"🎈" }`, whose balloon is of two units.
            "end": { "line": 6, "character": 6 },
        },
        "newText": formatted,
    }]);
    assert_eq!(said["result"], whole, "{said}");
    // A file keeps the ends its lines have.
    let windows = |text: &str| text.replace('\n', "\r\n");
    editor.change(&app, 5, &windows(ugly));
    let said = editor.ask("textDocument/formatting", asked.clone());
    assert_eq!(said["result"][0]["newText"], windows(&formatted), "{said}");
    // What is formatted already needs no edit, and what is broken gets none.
    editor.change(&app, 6, &formatted);
    let said = editor.ask("textDocument/formatting", asked.clone());
    assert_eq!(said["result"], json!([]), "{said}");
    editor.change(&app, 7, &ugly.replace("a+1", "a+"));
    let said = editor.ask("textDocument/formatting", asked);
    assert_eq!(said.get("result"), Some(&Value::Null), "{said}");
}

const CART: &str = "module cart

import context.{ current_session }
import capability.{ Session, SessionId }

session query Cart(session: Session<SessionId>) -> Int !{} {
    3
}

page P() {
    route \"/p\"
    cache shared

    let cart = query Cart(current_session())

    view {
        <title>P</title>
        <p>{cart}</p>
    }
}
";

#[test]
fn a_fix_that_is_an_edit_is_offered_and_puts_it_right() {
    let dir = Scratch::new("fix");
    let text = CART;
    let cart = dir.write("cart.pw", text);
    let mut editor = Editor::new();
    editor.open(&cart, text);
    assert_eq!(editor.codes(&cart), ["PW5001"], "{:?}", editor.shown);
    let found = editor.shown[&cart].first().cloned().unwrap_or_default();
    let asked = |range: &Value| {
        json!({
            "textDocument": { "uri": cart },
            "range": range,
            "context": { "diagnostics": [] },
        })
    };
    let said = editor.ask("textDocument/codeAction", asked(&found["range"]));
    let fix = &said["result"][0];
    assert_eq!(said["result"].as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(fix["kind"], "quickfix", "{said}");
    assert_eq!(fix["diagnostics"], json!([found]), "{said}");
    let edit = &fix["edit"]["changes"][&cart][0];
    let line = text.lines().position(|line| line == "    cache shared");
    assert_eq!(
        edit["range"]["start"]["line"].as_u64(),
        line.map(|line| line as u64)
    );
    assert_eq!(edit["range"]["start"]["character"], 4, "{said}");
    assert_eq!(edit["range"]["end"]["character"], 16, "{said}");
    assert_eq!(edit["newText"], "cache private", "{said}");
    // Not away from what it fixes, nor for one who asks for another kind.
    let top = json!({
        "start": { "line": 0, "character": 0 },
        "end": { "line": 0, "character": 0 },
    });
    let said = editor.ask("textDocument/codeAction", asked(&top));
    assert_eq!(said["result"], json!([]), "{said}");
    let mut refactor = asked(&found["range"]);
    refactor["context"]["only"] = json!(["refactor"]);
    let said = editor.ask("textDocument/codeAction", refactor);
    assert_eq!(said["result"], json!([]), "{said}");

    // Applied, it is right. Asked at once, the answer is of the new text.
    let right = text.replace("cache shared", "cache private");
    editor.tell(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": cart, "version": 2 },
            "contentChanges": [{ "text": right }],
        }),
    );
    let said = editor.ask("textDocument/codeAction", asked(&found["range"]));
    assert_eq!(said["result"], json!([]), "{said}");
    assert_eq!(editor.codes(&cart), [""; 0], "{:?}", editor.shown);

    // A finding whose repairs are words has none.
    editor.change(&cart, 3, &right.replace("    3", "    \"3\""));
    assert_eq!(editor.codes(&cart), ["PW0606"], "{:?}", editor.shown);
    let found = editor.shown[&cart].first().cloned().unwrap_or_default();
    let words = found["message"].as_str().unwrap_or_default().to_string();
    assert!(words.contains("help: "), "it has a repair: {words}");
    let said = editor.ask("textDocument/codeAction", asked(&found["range"]));
    assert_eq!(said["result"], json!([]), "{said}");
}

#[test]
fn what_is_asked_while_a_check_is_due_is_answered_or_cancelled() {
    let mut editor = Editor::new();
    let uri = "untitled:1";
    let change = |version: i64| {
        json!({
            "textDocument": { "uri": uri, "version": version, "text": APP },
            "contentChanges": [{ "text": APP }],
        })
    };
    let asked = |id: i64| {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/codeAction",
            "params": { "textDocument": { "uri": uri }, "range": {}, "context": {} },
        })
    };
    editor.tell("textDocument/didOpen", change(1));
    editor.send(asked(101));
    editor.send(asked(102));
    editor.tell("$/cancelRequest", json!({ "id": 101 }));
    let said = editor.next();
    assert_eq!(said["id"], 101, "{said}");
    assert_eq!(said["error"]["code"], -32800, "{said}");
    let told = editor.next();
    assert_eq!(told["params"]["uri"], uri, "its findings first: {told}");
    let said = editor.next();
    assert_eq!(said["id"], 102, "{said}");
    assert_eq!(said["result"], json!([]), "{said}");
    // A place in a text that is changed meanwhile is of no text now; one in
    // another file is as good as it was.
    editor.tell("textDocument/didChange", change(2));
    editor.send(asked(110));
    let mut other = asked(111);
    other["params"]["textDocument"]["uri"] = json!("untitled:2");
    editor.send(other);
    editor.tell("textDocument/didChange", change(3));
    let said = editor.next();
    assert_eq!(said["id"], 110, "{said}");
    assert_eq!(said["error"]["code"], -32801, "{said}");
    editor.next();
    let said = editor.next();
    assert_eq!(said["id"], 111, "{said}");
    assert_eq!(said["result"], json!([]), "{said}");
    // What still waits when the server is shut down is told so.
    editor.tell("textDocument/didChange", change(4));
    editor.send(asked(103));
    editor.send(json!({ "jsonrpc": "2.0", "id": 104, "method": "shutdown" }));
    let said = editor.next();
    assert_eq!(said["id"], 103, "{said}");
    assert_eq!(said["error"]["code"], -32803, "{said}");
    let said = editor.next();
    assert_eq!(said["id"], 104, "{said}");
    assert_eq!(said.get("result"), Some(&Value::Null), "{said}");
}

const SHAPES: &str = "module shapes

type Shape = | Circle(Int) | Empty

type Book = Book { title: String, shape: Shape }

type Box<T> = Box { held: T }

fn area(shape: Shape) -> Int !{} {
    match shape {
        Circle(r) => r,
        Empty => 0,
    }
}
";
const COVERS: &str = "module covers

import List
import shapes.{ Book, Box, Shape, area }

fn all(n: Int) -> List<Int> !{} {
    let n = area(Shape.Circle(n))
    List.map([n], n => n + 1)
}

fn inside(box: Box<Book>) -> String !{} {
    box.held.title
}

fn deep(box: Box<Box<Book>>) -> String !{} {
    box.held.held.title
}

fn made(title: String) -> Book !{} {
    Book { title: title, shape: Shape.Empty }
}

fn boxed(held: Int) -> Box<Int> !{} {
    Box { held }
}

view Cover(book: Book) {
    <p>{book.title}</p>
}

query First() -> Book !{}
    freshness 5.minutes
{
    made(\"c\")
}

query Names() -> List<String> !{}
    freshness 5.minutes
{
    [\"a\", \"b\"]
}

page Home() {
    route \"/covers\"

    let first = query First()
    let names = query Names()

    view {
        <title>Covers</title>
        <Cover book={first} />
        {#each names as name (name)}
            <p>{name}</p>
        {/each}
    }
}
";

/// The place of the bar in `marked`, which is written once in `text`.
fn place(text: &str, marked: &str) -> Value {
    let (before, after) = marked.split_once('|').unwrap_or_default();
    let written = [before, after].concat();
    assert_eq!(text.matches(&written).count(), 1, "{marked}");
    let at = text.find(&written).unwrap_or_default() + before.len();
    let line = text[..at].matches('\n').count();
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let character = text[start..at].encode_utf16().count();
    json!({ "line": line, "character": character })
}

impl Editor {
    fn at(&mut self, method: &str, uri: &str, position: Value) -> Value {
        let asked = json!({ "textDocument": { "uri": uri }, "position": position });
        let said = self.ask(method, asked);
        assert!(said.get("result").is_some(), "{said}");
        said["result"].clone()
    }

    fn goes(&mut self, uri: &str, position: Value) -> Value {
        self.at("textDocument/definition", uri, position)
    }

    fn over(&mut self, uri: &str, position: Value) -> Value {
        self.at("textDocument/hover", uri, position)["contents"]["value"].clone()
    }
}

#[test]
fn a_name_goes_to_what_it_means() {
    let dir = Scratch::new("definition");
    let shapes = dir.write("shapes.pw", SHAPES);
    let covers = dir.write("covers.pw", COVERS);
    let mut editor = Editor::new();
    editor.open(&covers, COVERS);
    assert_eq!(editor.codes(&covers), [""; 0], "{:?}", editor.shown);
    for (from, to) in [
        // Three bindings of one name, and each use its own.
        ("Circle(|n))", "all(|n: Int"),
        ("map([|n]", "let |n = "),
        ("=> |n + 1", "[n], |n =>"),
        ("inside(|box: Box", "inside(|box: Box"),
        ("title: |title,", "made(|title"),
        // A field given alone is the value of its name.
        ("Box { |held }", "boxed(|held"),
        ("(na|me)}\n", "as |name"),
        ("{|book.title", "Cover(|book"),
        ("<p>{na|me}", "as |name"),
        ("    m|ade(", "fn |made"),
        ("first = query Fi|rst(", "\nquery |First("),
        ("<Cov|er", "view |Cover"),
        ("{fir|st}", "let |first"),
    ] {
        let gone = editor.goes(&covers, place(COVERS, from));
        assert_eq!(gone["uri"], covers, "{from}: {gone}");
        assert_eq!(gone["range"]["start"], place(COVERS, to), "{from}: {gone}");
    }
    for (from, to) in [
        ("n = ar|ea(", "fn |area"),
        ("Shape, area| }", "fn |area"),
        ("import sha|pes", "module |shapes"),
        ("area(Sha|pe.", "type |Shape"),
        ("Shape.Circ|le", "| |Circle"),
        ("Shape.Em|pty", "| |Empty"),
        // The type, and not the case that has its name.
        ("(book: Bo|ok)", "type |Book"),
        ("box: Box<Bo|ok>", "type |Book"),
        ("    Bo|ok {", "type |Book"),
        ("box.he|ld.title", "Box { |held"),
        ("box.held.tit|le", "Book { |title"),
        ("{ tit|le: title", "Book { |title"),
        ("{book.tit|le}", "Book { |title"),
    ] {
        let gone = editor.goes(&covers, place(COVERS, from));
        assert_eq!(gone["uri"], shapes, "{from}: {gone}");
        // The cases are written after a bar, which marks no place here.
        let to = match to.strip_prefix("| |") {
            Some(case) => {
                let text = SHAPES.lines().nth(2).unwrap_or_default();
                json!({ "line": 2, "character": text.find(case) })
            }
            None => place(SHAPES, to),
        };
        assert_eq!(gone["range"]["start"], to, "{from}: {gone}");
    }
    // A standard package's, which is in no directory of the program's.
    let gone = editor.goes(&covers, place(COVERS, "List.ma|p"));
    let uri = gone["uri"].as_str().unwrap_or_default();
    assert!(uri.ends_with("/packages/pw-std/list.pw"), "{gone}");
    let gone = editor.goes(&covers, place(COVERS, "import Li|st"));
    let uri = gone["uri"].as_str().unwrap_or_default();
    assert!(uri.ends_with("/packages/pw-std/list.pw"), "{gone}");

    // What names nothing, what is no name, and what the language has.
    let wrong = COVERS.replace("<p>{name}", "<p>{gone(name)}");
    editor.change(&covers, 2, &wrong);
    assert_ne!(editor.codes(&covers), [""; 0], "{:?}", editor.shown);
    for none in [
        "{go|ne(",
        "rou|te ",
        "\"/cov|ers",
        "n + |1",
        "(n: I|nt)",
        "l|et n =",
    ] {
        let gone = editor.goes(&covers, place(&wrong, none));
        assert_eq!(gone, Value::Null, "{none}");
        assert_eq!(
            editor.over(&covers, place(&wrong, none)),
            Value::Null,
            "{none}"
        );
    }
    let past = json!({ "line": 999, "character": 0 });
    assert_eq!(editor.goes(&covers, past), Value::Null);

    // In a file half typed there is no telling, nor to where one's name was.
    editor.change(&covers, 3, COVERS);
    editor.open(&shapes, SHAPES);
    for (from, to) in [("  Circ|le(r)", "| Circle"), ("=> |r,", "(r)")] {
        let gone = editor.goes(&shapes, place(SHAPES, from));
        let at = SHAPES.find(to).unwrap_or_default() + to.len()
            - to.trim_start_matches(['|', ' ', '(']).len();
        let line = SHAPES[..at].matches('\n').count();
        assert_eq!(gone["range"]["start"]["line"], line, "{from}: {gone}");
        let start = SHAPES[..at].rfind('\n').map_or(0, |i| i + 1);
        assert_eq!(gone["range"]["start"]["character"], at - start, "{from}");
    }
    // Names are read again when the program has changed.
    let more = SHAPES.replace("fn area", "fn none() -> Int !{} {\n    0\n}\n\nfn area");
    editor.change(&shapes, 2, &more);
    let gone = editor.goes(&covers, place(COVERS, "n = ar|ea("));
    assert_eq!(gone["range"]["start"], place(&more, "fn |area"), "{gone}");
    let moved = format!("\n\n{}", SHAPES.replace("=> 0", "=> 0 +"));
    editor.change(&shapes, 3, &moved);
    let gone = editor.goes(&covers, place(COVERS, "n = ar|ea("));
    assert_eq!(gone, Value::Null);
    // Not in the file itself, though the name is where it was.
    let broken = more.replace("=> r,", "=> r +,");
    editor.change(&shapes, 4, &broken);
    let gone = editor.goes(&shapes, place(&broken, "match sha|pe"));
    assert_eq!(gone, Value::Null);
}

#[test]
fn over_a_name_is_what_it_is() {
    let dir = Scratch::new("hover");
    dir.write("shapes.pw", SHAPES);
    let covers = dir.write("covers.pw", COVERS);
    let mut editor = Editor::new();
    editor.open(&covers, COVERS);
    for (over, said) in [
        ("n = ar|ea(", "fn area(shape: Shape) -> Int !{}"),
        ("map([|n]", "n: Int"),
        ("let |n =", "n: Int"),
        ("inside(|box: Box", "box: Box<Book>"),
        ("as na|me", "name: String"),
        // What it holds here, of a type that holds any.
        ("box.he|ld.title", "Box.held: Book"),
        // The smallest expression that names it, and not the one around.
        ("box.he|ld.held", "Box.held: Box<Book>"),
        ("held.he|ld.title", "Box.held: Book"),
        ("box.held.tit|le", "Book.title: String"),
        ("Shape.Circ|le", "Shape.Circle(Int)"),
        ("import sha|pes", "module shapes"),
        (
            "(book: Bo|ok)",
            "type Book = Book { title: String, shape: Shape }",
        ),
        (
            "area(Sha|pe.",
            "type Shape =\n    | Circle(Int)\n    | Empty",
        ),
        (
            "List.ma|p",
            "fn map<T, U>(items: List<T>, f: fn(T) -> U) -> List<U> !{}",
        ),
        ("<Cov|er", "view Cover(book: Book)"),
    ] {
        assert_eq!(editor.over(&covers, place(COVERS, over)), said, "{over}");
    }
    // The name it is of, and Markdown for an editor that reads it.
    let whole = editor.at("textDocument/hover", &covers, place(COVERS, "n = ar|ea("));
    assert_eq!(whole["contents"]["kind"], "plaintext", "{whole}");
    assert_eq!(whole["range"]["start"], place(COVERS, "n = |area("));
    assert_eq!(whole["range"]["end"], place(COVERS, "n = area|("));
    let mut editor = Editor::silent();
    let format = json!({ "hover": { "contentFormat": ["markdown", "plaintext"] } });
    editor.ask(
        "initialize",
        json!({ "capabilities": { "textDocument": format } }),
    );
    editor.open(&covers, COVERS);
    let whole = editor.at("textDocument/hover", &covers, place(COVERS, "let |n ="));
    let marked = json!({ "kind": "markdown", "value": "```pleris\nn: Int\n```" });
    assert_eq!(whole["contents"], marked);
}

const HELD: &str = "module held

import capability.{ Secret }

type Pay = Pay { name: String }

fn keys() -> Secret<Pay> !{} {
    todo()
}

fn spend(key: Secret<Pay>) -> Int !{} {
    1
}

fn all() -> Int !{} {
    use key: Secret<Pay> = keys()
    spend(key)
}
";

#[test]
fn a_name_that_use_binds_is_one() {
    let dir = Scratch::new("use");
    let held = dir.write("held.pw", HELD);
    let mut editor = Editor::new();
    editor.open(&held, HELD);
    let at = |marked: &str| place(HELD, marked);
    for name in ["use |key:", "spend(|key)\n"] {
        let gone = editor.goes(&held, at(name));
        assert_eq!(gone["range"]["start"], at("use |key:"), "{name}: {gone}");
        assert_eq!(gone["range"]["end"], at("use key|:"), "{name}: {gone}");
        let said = editor.over(&held, at(name));
        assert_eq!(said, "key: Secret<Pay>", "{name}");
    }
}

#[test]
fn what_a_table_gives_goes_to_the_table() {
    let dir = Scratch::new("table");
    let text = include_str!("../../../examples/notes/Notes.pw");
    let notes = dir.write("Notes.pw", text);
    let mut editor = Editor::new();
    editor.open(&notes, text);
    assert_eq!(editor.codes(&notes), [""; 0], "{:?}", editor.shown);
    for (from, to) in [
        ("Notes.of_aut|hor", "table |Notes"),
        ("Notes.ins|ert", "table |Notes"),
        ("|Notes.of_author", "module |Notes"),
        ("row   No|te", "type |Note"),
        ("key   m|e\n", "MyNotes(|me"),
        ("note.te|xt", "UserId, |text: String }"),
        (
            "MyNot|es(current_user())\n    optimistic    MyNotes(current_user()) as notes => List.concat",
            "query |MyNotes(me:",
        ),
        (
            "optimistic    MyNot|es(current_user()) as notes => List.concat",
            "query |MyNotes(me:",
        ),
        ("notes = query MyNot|es(", "query |MyNotes(me:"),
        ("concat(no|tes", "as |notes => List.concat"),
        (
            "requires      Signed|In\n    idempotent_by PressId\n    invalidates   MyNotes(current_user())\n    optimistic    MyNotes(current_user()) as notes => List.concat",
            "predicate |SignedIn",
        ),
        ("hidden={Signed|In}", "predicate |SignedIn"),
        ("{#if Signed|In}", "predicate |SignedIn"),
        ("bind:value={dr|aft}", "signal |draft"),
        ("match ad|d(", "command |add"),
        ("() => rem|ove(", "command |remove"),
        ("Err(no|te) =>", "Err(|note) =>"),
        (
            "Notes.insert(m|e",
            "let |me = current_user()\n    Notes.insert",
        ),
    ] {
        let gone = editor.goes(&notes, place(text, from));
        assert_eq!(gone["uri"], notes, "{from}: {gone}");
        assert_eq!(gone["range"]["start"], place(text, to), "{from}: {gone}");
    }
    for (over, said) in [
        (
            "Notes.of_aut|hor",
            "fn of_author(author: capability.User<UserId>) -> List<Note> !{ database.read<Notes> }\n// written for table Notes",
        ),
        (
            "query MyNot|es(me",
            "user query MyNotes(me: User<UserId>) -> List<String> !{ database.read<Notes> }",
        ),
        (
            "table No|tes",
            "table Notes\n    row Note\n    key author, text\n    owned by author",
        ),
        ("Signed|In\n    says", "predicate SignedIn"),
        ("opaque type Press|Id", "opaque type PressId = String"),
        ("signal dr|aft", "draft: String"),
    ] {
        assert_eq!(editor.over(&notes, place(text, over)), said, "{over}");
    }
}

#[test]
fn it_begins_and_ends_as_the_protocol_has_it() {
    let mut editor = Editor::silent();
    let early = editor.ask("textDocument/formatting", json!({}));
    assert_eq!(early["error"]["code"], -32002, "{early}");
    editor.ask("initialize", json!({}));
    let again = editor.ask("initialize", json!({}));
    assert_eq!(again["error"]["code"], -32600, "{again}");
    let unknown = editor.ask("textDocument/nothing", json!({}));
    assert_eq!(unknown["error"]["code"], -32601, "{unknown}");
    // One that is no message, and one that says nothing, end nothing.
    editor.write(b"Content-Length: 3\r\n\r\n{,}");
    let wrong = editor.next();
    assert_eq!(wrong["error"]["code"], -32700, "{wrong}");
    editor.send(json!({ "jsonrpc": "2.0", "id": 77 }));
    let wrong = editor.next();
    assert_eq!(wrong["error"]["code"], -32600, "{wrong}");
    editor.tell("$/nothing", json!({}));
    let done = editor.ask("shutdown", Value::Null);
    assert_eq!(done.get("result"), Some(&Value::Null), "{done}");
    let late = editor.ask("textDocument/formatting", json!({}));
    assert_eq!(late["error"]["code"], -32600, "{late}");
    editor.tell("exit", Value::Null);
    assert_eq!(editor.ended(), Some(0));

    // Told to end without a word before, and left.
    let mut editor = Editor::new();
    editor.tell("exit", Value::Null);
    assert_eq!(editor.ended(), Some(1));
    let mut editor = Editor::new();
    editor.input = None;
    assert_eq!(editor.ended(), Some(1));
}

#[test]
fn messages_come_in_pieces_and_together() {
    let dir = Scratch::new("frames");
    let app = dir.write("app.pw", "module app\n");
    let opened = framed(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": { "uri": app, "version": 1, "text": "module é\n" } },
    }));
    let changed = framed(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": app, "version": 2 },
            "contentChanges": [{ "text": "module app\n" }],
        },
    }));
    let mut editor = Editor::new();
    let both = [opened, changed].concat().into_bytes();
    // Within the first's header, and within a character of its text.
    let accent = both.iter().position(|b| *b == 0xc3).unwrap_or_default();
    for piece in [&both[..9], &both[9..=accent], &both[accent + 1..]] {
        editor.write(piece);
        std::thread::sleep(Duration::from_millis(20));
    }
    editor.told(&app, Some(2));
    assert_eq!(editor.codes(&app), [""; 0], "{:?}", editor.shown);
}
