//! **Whose a table's rows are** (track `row-ownership`, ADR-0384's H1): an
//! owned table's clauses, the reads and writes it gives, each by the
//! reader's handle in the place of the field it leads with, the seen row a
//! reader it shares with is answered, `tables.json`'s owners, and each
//! refusal beside its valid neighbour: PW0368 to PW0370, and the ways a
//! program could reach another's rows that the checker refuses (a plain id,
//! PW0605; a forged handle, PW5037; a shared cache, PW5001; a read of every
//! row, PW0368; a binding by hand, PW0362).
//!
//! The fixture is `examples/owned/`. Recorded by `just e14-row-ownership`.

use pw_core::check::{Unit, check_sources};
use pw_core::diagnostics::Diagnostic;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The platform's packages.
fn platform() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<_> = std::fs::read_dir(root().join(dir))
            .expect("packages")
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                format!("{dir}/{}", p.file_name().unwrap().to_string_lossy()),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(root().join("examples/owned").join(name)).expect("fixture")
}

/// A domain result held by an assertion, so a test fails at an `assert!`
/// (the mutation producer's native assertion rule), never at an `expect`.
fn held<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> T {
    assert!(result.is_ok(), "{what}: {:?}", result.as_ref().err());
    match result {
        Ok(value) => value,
        Err(_) => unreachable!(),
    }
}

/// An optional domain value held by an assertion.
fn found_one<T>(value: Option<T>, what: &str) -> T {
    assert!(value.is_some(), "{what}");
    match value {
        Some(value) => value,
        None => unreachable!(),
    }
}

/// The platform, the fixture's table and source, and `files`: the fixture's
/// `app.pw` only where `files` names it, since a probe of a changed table
/// is the table's, not the app's.
fn program(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out = platform();
    for f in ["Notes.pw", "NoteData.pw"] {
        if !files.iter().any(|(n, _)| *n == f) {
            out.push((f.to_string(), fixture(f)));
        }
    }
    out.extend(files.iter().map(|(n, s)| (n.to_string(), s.to_string())));
    out
}

/// The diagnostics of the fixture's files and `files`.
fn diagnostics(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    check_sources(&program(files))
        .into_iter()
        .filter(|(n, _)| !n.starts_with("packages/"))
        .flat_map(|(_, d)| d)
        .collect()
}

fn found(files: &[(&str, &str)]) -> Vec<(String, String)> {
    diagnostics(files)
        .into_iter()
        .map(|d| (d.code.to_string(), d.message))
        .collect()
}

fn assert_refused(files: &[(&str, &str)], code: &str, says: &str) {
    let got = found(files);
    assert!(
        got.iter().any(|(c, m)| c == code && m.contains(says)),
        "expected {code} saying {says:?}, got {got:#?}"
    );
}

fn assert_clean(files: &[(&str, &str)]) {
    let got = found(files);
    assert!(got.is_empty(), "expected no diagnostics, got {got:#?}");
}

/// `Notes.pw` with `from` written `to`.
fn notes(from: &str, to: &str) -> String {
    let src = fixture("Notes.pw");
    assert!(src.contains(from), "{from:?} is not in Notes.pw");
    src.replacen(from, to, 1)
}

fn units(files: &[(String, String)]) -> Vec<Unit> {
    files
        .iter()
        .map(|(path, src)| {
            let parsed = pw_syntax::parse_tree(src);
            assert!(parsed.ok(), "{path}: {:?}", parsed.errors);
            Unit {
                path: path.clone(),
                src: src.clone(),
                hir: pw_core::lower::lower_file(src, &parsed.green),
            }
        })
        .collect()
}

// --- the declaration --------------------------------------------------------

#[test]
fn the_fixture_checks_clean_and_reads_each_clause() {
    assert_clean(&[("app.pw", &fixture("app.pw"))]);
    let units = units(&[("Notes.pw".to_string(), fixture("Notes.pw"))]);
    let t = &pw_core::tables::declared(&units[0].hir)[0];
    assert_eq!(t.owner_field(), Some("author"));
    assert_eq!(t.sharers(), ["to"]);
    assert_eq!(t.private_fields(), ["draft"]);
    assert!(t.unread.is_empty(), "{:?}", t.unread);
}

#[test]
fn each_clause_is_read_as_its_grammar_says() {
    assert_refused(
        &[("Notes.pw", &notes("owned   by author", "owned   author"))],
        "PW0361",
        "`owned by <field>`",
    );
    assert_refused(
        &[("Notes.pw", &notes("shares  with to", "shares  to"))],
        "PW0361",
        "`shares with <fields>`",
    );
    assert_refused(
        &[("Notes.pw", &notes("private draft", "private draft, draft"))],
        "PW0361",
        "names `draft` twice",
    );
}

// --- what it gives ------------------------------------------------------------

/// Each generated declaration of `Notes`: its name and, for a function, its
/// signature as the checker resolves it, its effects and its import.
fn generated(src: &str) -> Vec<(String, String, Vec<String>, String)> {
    let mut files = platform();
    files.push(("Notes.pw".to_string(), src.to_string()));
    let units = units(&files);
    let hirs: Vec<&pw_core::hir::Hir> = units.iter().map(|u| &u.hir).collect();
    let ws = pw_core::resolve::Workspace::build(&hirs);
    let sigs = pw_core::signatures::Signatures::build(&ws, &hirs);
    let unit = units.len() - 1;
    let hir = &units[unit].hir;
    hir.generated
        .keys()
        .map(|id| {
            let d = hir.decl(*id);
            let Some(sig) = sigs.by_def(pw_core::resolve::DefId { unit, decl: id.0 }) else {
                let fields = d
                    .fields
                    .iter()
                    .flatten()
                    .map(|f| f.name.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                return (d.name.clone(), fields, Vec::new(), String::new());
            };
            let shown = |t: Option<&pw_core::resolved::TypeResolution>| {
                t.map_or("?".to_string(), ToString::to_string)
            };
            (
                d.name.clone(),
                format!(
                    "({}) -> {}",
                    sig.params
                        .iter()
                        .map(|p| shown(p.as_ref()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    shown(sig.returns.as_ref())
                ),
                d.declared_effects
                    .iter()
                    .flatten()
                    .map(|e| e.written.clone())
                    .collect(),
                d.policy("host")
                    .map(|p| p.value.clone())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn an_owned_table_gives_each_read_and_write_by_its_readers_handle() {
    let got = generated(&fixture("Notes.pw"));
    let read = vec!["database.read<Notes>".to_string()];
    let write = vec!["database.write<Notes>".to_string()];
    let none = Vec::new();
    let handle = "capability.User<UserId>";
    let want: Vec<(String, String, &Vec<String>, &str)> = vec![
        ("NotesAuthorId".into(), "author, id".into(), &none, ""),
        ("NotesAuthorIdCount".into(), "key, count".into(), &none, ""),
        ("NotesAfter".into(), "after".into(), &none, ""),
        ("NotesAuthorAfter".into(), "author, after".into(), &none, ""),
        (
            "NotesAuthorAfterCount".into(),
            "key, count".into(),
            &none,
            "",
        ),
        ("NotesIdAfter".into(), "id, after".into(), &none, ""),
        (
            "NotesAuthorIdAfter".into(),
            "author, id, after".into(),
            &none,
            "",
        ),
        (
            "NotesAuthorIdAfterCount".into(),
            "key, count".into(),
            &none,
            "",
        ),
        ("NotesToAfter".into(), "to, after".into(), &none, ""),
        ("NotesToAfterCount".into(), "key, count".into(), &none, ""),
        (
            "NoteSeen".into(),
            "author, id, to, text, added".into(),
            &none,
            "",
        ),
        (
            "get".into(),
            format!("({handle}, NoteId) -> Option<Note>"),
            &read,
            "\"pw:tables/notes#get\"",
        ),
        (
            "get_many".into(),
            format!("({handle}, List<NoteId>) -> List<Note>"),
            &read,
            "\"pw:tables/notes#get-many\"",
        ),
        (
            "of_author".into(),
            format!("({handle}) -> List<Note>"),
            &read,
            "\"pw:tables/notes#of-author\"",
        ),
        (
            "by_to".into(),
            format!("({handle}) -> List<NoteSeen>"),
            &read,
            "\"pw:tables/notes#by-to\"",
        ),
        (
            "first_by_author".into(),
            format!("({handle}, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#first-by-author\"",
        ),
        (
            "last_by_author".into(),
            format!("({handle}, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#last-by-author\"",
        ),
        (
            "count_after_by_author".into(),
            format!("({handle}, Int) -> Int"),
            &read,
            "\"pw:tables/notes#count-after-by-author\"",
        ),
        (
            "count_after_by_author_many".into(),
            format!("({handle}, List<NotesAfter>) -> List<NotesAuthorAfterCount>"),
            &read,
            "\"pw:tables/notes#count-after-by-author-many\"",
        ),
        (
            "count_by_author".into(),
            format!("({handle}) -> Int"),
            &read,
            "\"pw:tables/notes#count-by-author\"",
        ),
        (
            "first_by_author_id".into(),
            format!("({handle}, NoteId, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#first-by-author-id\"",
        ),
        (
            "first_by_author_id_many".into(),
            format!("({handle}, List<NoteId>, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#first-by-author-id-many\"",
        ),
        (
            "last_by_author_id".into(),
            format!("({handle}, NoteId, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#last-by-author-id\"",
        ),
        (
            "last_by_author_id_many".into(),
            format!("({handle}, List<NoteId>, Int) -> List<Note>"),
            &read,
            "\"pw:tables/notes#last-by-author-id-many\"",
        ),
        (
            "count_after_by_author_id".into(),
            format!("({handle}, NoteId, Int) -> Int"),
            &read,
            "\"pw:tables/notes#count-after-by-author-id\"",
        ),
        (
            "count_after_by_author_id_many".into(),
            format!("({handle}, List<NotesIdAfter>) -> List<NotesAuthorIdAfterCount>"),
            &read,
            "\"pw:tables/notes#count-after-by-author-id-many\"",
        ),
        (
            "count_by_author_id".into(),
            format!("({handle}, NoteId) -> Int"),
            &read,
            "\"pw:tables/notes#count-by-author-id\"",
        ),
        (
            "count_by_author_id_many".into(),
            format!("({handle}, List<NoteId>) -> List<NotesAuthorIdCount>"),
            &read,
            "\"pw:tables/notes#count-by-author-id-many\"",
        ),
        (
            "first_by_to".into(),
            format!("({handle}, Int) -> List<NoteSeen>"),
            &read,
            "\"pw:tables/notes#first-by-to\"",
        ),
        (
            "last_by_to".into(),
            format!("({handle}, Int) -> List<NoteSeen>"),
            &read,
            "\"pw:tables/notes#last-by-to\"",
        ),
        (
            "count_after_by_to".into(),
            format!("({handle}, Int) -> Int"),
            &read,
            "\"pw:tables/notes#count-after-by-to\"",
        ),
        (
            "count_after_by_to_many".into(),
            format!("({handle}, List<NotesAfter>) -> List<NotesToAfterCount>"),
            &read,
            "\"pw:tables/notes#count-after-by-to-many\"",
        ),
        (
            "count_by_to".into(),
            format!("({handle}) -> Int"),
            &read,
            "\"pw:tables/notes#count-by-to\"",
        ),
        (
            "insert".into(),
            format!("({handle}, Note) -> Result<(), Note>"),
            &write,
            "\"pw:tables/notes#insert\"",
        ),
        (
            "put".into(),
            format!("({handle}, Note) -> ()"),
            &write,
            "\"pw:tables/notes#put\"",
        ),
        (
            "delete".into(),
            format!("({handle}, NoteId) -> ()"),
            &write,
            "\"pw:tables/notes#delete\"",
        ),
        (
            "delete_of_author".into(),
            format!("({handle}) -> ()"),
            &write,
            "\"pw:tables/notes#delete-of-author\"",
        ),
    ];
    let want: Vec<(String, String, Vec<String>, String)> = want
        .into_iter()
        .map(|(n, s, e, h)| (n, s, e.clone(), h.to_string()))
        .collect();
    assert_eq!(got, want, "{got:#?}");
    // No set form where nothing follows the reader, and no `all`, though a
    // bound would give an unowned table one.
    let bounded = generated(&notes(
        "    private draft\n",
        "    private draft\n    bounded 50\n",
    ));
    for missing in ["of_author_many", "by_to_many", "all"] {
        assert!(
            !bounded.iter().any(|(n, ..)| n == missing),
            "`{missing}` is given: {bounded:#?}"
        );
    }
}

#[test]
fn a_set_form_takes_the_handle_and_a_list_of_what_follows_it() {
    // A key of three fields: the prefix read by the owner and the next
    // field has a set form over that field, the handle beside its list; an
    // index a sharer reads by two fields, a set form over the second.
    let src = notes(
        "type Note = Note { author: UserId, id: NoteId, to: UserId, text: Text, draft: Text, added: Int }",
        "type Note = Note { author: UserId, shelf: Int, id: NoteId, to: UserId, text: Text, draft: Text, added: Int }",
    )
    .replacen("key     author, id", "key     author, shelf, id", 1)
    .replacen("index   by_to on to", "index   by_to on to, shelf", 1);
    let got = generated(&src);
    let sig = |name: &str| {
        found_one(
            got.iter()
                .find(|(n, ..)| n == name)
                .map(|(_, s, ..)| s.clone()),
            &format!("`{name}` is not given: {got:#?}"),
        )
    };
    let handle = "capability.User<UserId>";
    assert_eq!(
        sig("get_many"),
        format!("({handle}, List<NotesShelfId>) -> List<Note>")
    );
    assert_eq!(
        sig("of_author_shelf_many"),
        format!("({handle}, List<Int>) -> List<Note>")
    );
    assert_eq!(
        sig("by_to_many"),
        format!("({handle}, List<Int>) -> List<NoteSeen>")
    );
    assert_eq!(
        sig("delete_of_author_shelf"),
        format!("({handle}, Int) -> ()")
    );
    // The tuple the key's set form holds is what follows the reader.
    assert_eq!(
        got.iter()
            .find(|(n, ..)| n == "NotesShelfId")
            .map(|(_, f, ..)| f.as_str()),
        Some("shelf, id")
    );
}

#[test]
fn without_a_private_field_a_sharer_is_answered_the_row() {
    let got = generated(&notes("    private draft\n", ""));
    assert!(!got.iter().any(|(n, ..)| n == "NoteSeen"), "{got:#?}");
    assert!(
        got.iter()
            .any(|(n, s, ..)| n == "by_to" && s.ends_with("-> List<Note>")),
        "{got:#?}"
    );
}

#[test]
fn an_unowned_table_gives_what_it_gave() {
    // The same table with no ownership is D1's, plain ids and `all`.
    let src = notes(
        "    owned   by author\n    shares  with to\n    private draft\n",
        "    bounded 50\n",
    );
    let got = generated(&src);
    let sig = |name: &str| {
        found_one(
            got.iter()
                .find(|(n, ..)| n == name)
                .map(|(_, s, ..)| s.clone()),
            &format!("`{name}` is not given: {got:#?}"),
        )
    };
    assert_eq!(sig("get"), "(UserId, NoteId) -> Option<Note>");
    assert_eq!(sig("by_to"), "(UserId) -> List<Note>");
    assert_eq!(sig("insert"), "(Note) -> Result<(), Note>");
    assert_eq!(sig("all"), "() -> List<Note>");
}

#[test]
fn tables_json_states_whose_rows_and_each_functions_reader() {
    let files = program(&[("app.pw", &fixture("app.pw"))]);
    let build = held(pw_core::build::build(&units(&files)), "the fixture builds");
    assert!(build.refusals().is_empty(), "{:?}", build.refusals());
    let json = &build.tables;
    let notes = json.tables.iter().find(|t| t.schema.name == "Notes");
    let notes = found_one(notes, "Notes");
    assert_eq!(notes.owner.as_deref(), Some("author"));
    assert_eq!(notes.shares, ["to"]);
    assert_eq!(notes.private, ["draft"]);
    let readers: Vec<(&str, Option<&str>)> = notes
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.reader.as_deref()))
        .collect();
    assert_eq!(
        readers,
        [
            ("get", Some("author")),
            ("get_many", Some("author")),
            ("of_author", Some("author")),
            ("by_to", Some("to")),
            ("first_by_author", Some("author")),
            ("last_by_author", Some("author")),
            ("count_after_by_author", Some("author")),
            ("count_after_by_author_many", Some("author")),
            ("count_by_author", Some("author")),
            ("first_by_author_id", Some("author")),
            ("first_by_author_id_many", Some("author")),
            ("last_by_author_id", Some("author")),
            ("last_by_author_id_many", Some("author")),
            ("count_after_by_author_id", Some("author")),
            ("count_after_by_author_id_many", Some("author")),
            ("count_by_author_id", Some("author")),
            ("count_by_author_id_many", Some("author")),
            ("first_by_to", Some("to")),
            ("last_by_to", Some("to")),
            ("count_after_by_to", Some("to")),
            ("count_after_by_to_many", Some("to")),
            ("count_by_to", Some("to")),
            ("insert", Some("author")),
            ("put", Some("author")),
            ("delete", Some("author")),
            ("delete_of_author", Some("author")),
        ]
    );
    // Who reads a row is no part of what is stored: the schema, and so its
    // hash and `schema.lock`, are a plain table's.
    let text = serde_json::to_string(&notes.schema).expect("schema");
    for word in ["owner", "shares", "private", "reader"] {
        assert!(!text.contains(word), "the schema holds `{word}`: {text}");
    }
    // Every component the fixture's queries and commands make builds, each
    // import a table's.
    for c in [
        "owned.app.Mine",
        "owned.app.One",
        "owned.app.ToMe",
        "owned.app.write",
        "owned.app.keep",
        "owned.app.remove",
        "owned.app.forget",
    ] {
        assert!(
            build.components.iter().any(|(id, b)| id == c
                && matches!(b, pw_core::backend::component::Built::Component { .. })),
            "{c} is not built"
        );
    }
    // A handle crosses as its user's id (ADR-0270), in the owner's place.
    assert!(
        build
            .wit
            .contains("of-author: func(arg0: capability-user-id) -> list<notes-note>;"),
        "{}",
        build.wit
    );
    assert!(
        build
            .wit
            .contains("by-to: func(arg0: capability-user-id) -> list<notes-note-seen>;"),
        "{}",
        build.wit
    );
}

// --- what no program can do -----------------------------------------------------

const PROBE: &str = "module probe\n\nimport capability.{ User, UserId }\nimport context.{ current_user }\nimport Notes.{ Note }\nimport Notes\n\n";

fn probe(body: &str) -> String {
    format!("{PROBE}{body}")
}

#[test]
fn no_program_reads_anothers_rows_by_naming_an_id() {
    // A plain id where the reader's handle goes: a type the read does not
    // take (PW0605).
    assert_refused(
        &[(
            "probe.pw",
            &probe(
                "query ById() -> List<Note>\n    consistency strong\n{\n    Notes.of_author(UserId(\"bob\"))\n}\n",
            ),
        )],
        "PW0605",
        "argument 1 of `Notes.of_author` is declared `capability.User<capability.UserId>`",
    );
    // A handle the program makes: the platform's alone (PW5037).
    assert_refused(
        &[(
            "probe.pw",
            &probe(
                "query Forged() -> List<Note>\n    consistency strong\n{\n    Notes.of_author(User(\"bob\"))\n}\n",
            ),
        )],
        "PW5037",
        "a user's handle is the platform's to make",
    );
    // A sharer's read by an id: the same.
    assert_refused(
        &[(
            "probe.pw",
            &probe(
                "query Sent() -> List<Notes.NoteSeen>\n    consistency strong\n{\n    Notes.by_to(UserId(\"bob\"))\n}\n",
            ),
        )],
        "PW0605",
        "argument 1 of `Notes.by_to`",
    );
    // A write of another's key: the handle in the owner's place.
    assert_refused(
        &[(
            "probe.pw",
            &probe(
                "command drop(id: Notes.NoteId) -> ()\n    requires    Anyone\n    transaction serializable\n{\n    Notes.delete(UserId(\"bob\"), id)\n}\n",
            ),
        )],
        "PW0605",
        "argument 1 of `Notes.delete`",
    );
    // The neighbour: the reader's own, by the platform's handle.
    assert_clean(&[(
        "probe.pw",
        &probe(
            "user query Own(reader: User<UserId>) -> List<Note>\n    freshness 0.seconds\n    consistency read_your_writes\n    cache private\n    key reader\n    concurrency one_per_key\n    on_key_change cancel\n    timeout 2.seconds\n{\n    Notes.of_author(reader)\n}\n",
        ),
    )]);
}

#[test]
fn an_owned_read_in_a_shared_cache_is_pw5001() {
    // ADR-0384's PW6902 is PW5001 for a table: the handle labels the read
    // its reader's (ADR-0129), so one defect is told once.
    let shared = probe(
        "query Shared() -> List<Note>\n    consistency strong\n    cache       shared\n{\n    Notes.of_author(current_user())\n}\n",
    );
    assert_refused(
        &[("probe.pw", &shared)],
        "PW5001",
        "`Shared` is User<UserId> and declares a shared cache",
    );
    assert!(
        !found(&[("probe.pw", &shared)])
            .iter()
            .any(|(c, _)| c.starts_with("PW69")),
        "told twice"
    );
    assert_clean(&[(
        "probe.pw",
        &shared.replace("cache       shared", "cache       private"),
    )]);
}

#[test]
fn pw0368_an_owned_table_is_never_read_whole() {
    let bounded = notes("    private draft\n", "    private draft\n    bounded 50\n");
    assert_refused(
        &[
            ("Notes.pw", &bounded),
            (
                "probe.pw",
                &probe(
                    "query Whole() -> List<Note>\n    consistency strong\n{\n    Notes.all()\n}\n",
                ),
            ),
        ],
        "PW0368",
        "`Notes.all()` reads every row of `Notes`, whose rows are each their owner's",
    );
}

#[test]
fn pw0368_an_owned_table_states_no_bound_across_its_owners() {
    // The review of the track, finding 2 (probe B): `bounded 3` on votes
    // owned by their voter counted every voter's, so eve's three refused
    // alice's first and told her how many there were.
    let bounded = notes("    private draft\n", "    private draft\n    bounded 50\n");
    assert_refused(
        &[("Notes.pw", &bounded)],
        "PW0368",
        "`bounded 50` counts every owner's rows of `Notes`: one owner's rows would refuse \
         another's write",
    );
    let got = found(&[("Notes.pw", &bounded)]);
    assert_eq!(got.len(), 1, "one defect, told once: {got:#?}");
    // The neighbours: the owned table with no bound, and a bound of a table
    // no one owns (D1's).
    assert_clean(&[("Notes.pw", &fixture("Notes.pw"))]);
    assert_clean(&[(
        "Notes.pw",
        &notes(
            "    owned   by author\n    shares  with to\n    private draft\n",
            "    bounded 50\n",
        ),
    )]);
}

// --- PW6924: a reference stays within one owner's rows ----------------------------

/// An owned table keyed by its owner alone: what a reference may name.
const PREMIUMS: &str = "module Premiums\n\nimport capability.{ UserId }\n\ntype Premium = Premium { user: UserId, tier: Int }\n\ntable Premiums\n    row     Premium\n    key     user\n    owned   by user\n";

/// A table no one owns, keyed by its id.
const TOPICS: &str = "module Topics\n\nopaque type TopicId = String\n\ntype Topic = Topic { id: TopicId, title: String }\n\ntable Topics\n    row     Topic\n    key     id\n";

/// Crushes, owned by `from`, with `clauses` after its key.
fn crushes(clauses: &str) -> String {
    format!(
        "module Crushes\n\nimport capability.{{ UserId }}\nimport Premiums\n\ntype Crush = Crush {{ from: UserId, target: UserId, added: Int }}\n\ntable Crushes\n    row     Crush\n    key     from, target\n{clauses}"
    )
}

/// The diagnostics PW6924 told, by message.
fn within_one_owner(files: &[(&str, &str)]) -> Vec<String> {
    found(files)
        .into_iter()
        .filter(|(c, _)| c == "PW6924")
        .map(|(_, m)| m)
        .collect()
}

#[test]
fn pw6924_a_reference_into_an_owned_table_is_made_from_its_owners_field() {
    // The review's finding 1 (probe A): eve's crush naming bob's premium
    // row committed only where bob had one, and bob could not delete his
    // while it named him.
    let refused = crushes("    owned   by from\n    refers  target to Premiums\n");
    let told = within_one_owner(&[("Premiums.pw", PREMIUMS), ("Crushes.pw", &refused)]);
    assert_eq!(told.len(), 1, "{told:#?}");
    assert!(
        told[0].contains(
            "`refers target to Premiums`: `Premiums`'s rows are each owned by their `user`, \
             and `target` is not `Crushes`'s owner, `from`"
        ),
        "{told:#?}"
    );
    // A table no one owns, referring into an owned one.
    let public = crushes("    refers  target to Premiums\n");
    let told = within_one_owner(&[("Premiums.pw", PREMIUMS), ("Crushes.pw", &public)]);
    assert_eq!(told.len(), 1, "{told:#?}");
    assert!(
        told[0].contains("and `Crushes`'s rows are no one's"),
        "{told:#?}"
    );
    // The neighbour: the reference from the owner's own field names the
    // owner's own row, and checks clean.
    let within = crushes("    owned   by from\n    refers  from to Premiums\n");
    assert_clean(&[("Premiums.pw", PREMIUMS), ("Crushes.pw", &within)]);
}

#[test]
fn pw6924_an_owned_table_refers_to_no_table_no_one_owns() {
    // Deleting a topic would be refused while a private note names it,
    // which tells whoever deletes it that the note exists.
    let jottings = |clauses: &str| {
        format!(
            "module Jottings\n\nimport capability.{{ UserId }}\nimport Topics.{{ TopicId }}\nimport Topics\n\nopaque type JottingId = String\n\ntype Jotting = Jotting {{ author: UserId, id: JottingId, topic: TopicId }}\n\ntable Jottings\n    row     Jotting\n    key     author, id\n{clauses}    refers  topic to Topics\n"
        )
    };
    let owned = jottings("    owned   by author\n");
    let told = within_one_owner(&[("Topics.pw", TOPICS), ("Jottings.pw", &owned)]);
    assert_eq!(told.len(), 1, "{told:#?}");
    assert!(
        told[0].contains(
            "`Jottings`'s rows are each owned by their `author`, and `Topics`'s are no one's: \
             deleting a row of `Topics` would be refused while an owner's private row names it"
        ),
        "{told:#?}"
    );
    // The neighbour: a table no one owns referring to one no one owns is
    // D1's reference, held by the database.
    assert_clean(&[("Topics.pw", TOPICS), ("Jottings.pw", &jottings(""))]);
}

#[test]
fn pw0362_a_binding_by_hand_reaches_no_owned_row() {
    assert_refused(
        &[(
            "probe.pw",
            &probe(
                "fn raw(author: UserId) -> List<Note> !{ database.read<Notes> }\n    host \"pw:tables/notes#of-author\"\n",
            ),
        )],
        "PW0362",
        "binds `pw:tables/notes#of-author` by hand",
    );
}

// --- PW0370: whose its rows are ------------------------------------------------

#[test]
fn pw0370_owned_by_names_a_field_holding_a_principals_id() {
    assert_refused(
        &[("Notes.pw", &notes("owned   by author", "owned   by writer"))],
        "PW0370",
        "`owned by writer`: `writer` is no field of `Note`",
    );
    assert_refused(
        &[(
            "Notes.pw",
            &notes("owned   by author", "owned   by text").replacen(
                "key     author, id",
                "key     text, id",
                1,
            ),
        )],
        "PW0370",
        "`text` is a `Text`, and a principal is named by its id",
    );
}

#[test]
fn pw0370_shares_with_names_others_fields_holding_principals_ids() {
    assert_refused(
        &[("Notes.pw", &notes("shares  with to", "shares  with author"))],
        "PW0370",
        "names `author`, its owner",
    );
    assert_refused(
        &[("Notes.pw", &notes("shares  with to", "shares  with text"))],
        "PW0370",
        "`shares with text`: `text` is a `Text`",
    );
    // A predicate deciding who reads is H3's `shares when`: said, not built.
    assert_refused(
        &[(
            "Notes.pw",
            &notes("shares  with to", "shares  with Matched"),
        )],
        "PW0370",
        "ADR-0384's `shares when`, track H3",
    );
    // Shares, and no one owns its rows.
    assert_refused(
        &[(
            "Notes.pw",
            &notes("    owned   by author\n", "").replacen("    private draft\n", "", 1),
        )],
        "PW0370",
        "shares its rows and no one owns them",
    );
}

// --- PW0368: every read by its reader -------------------------------------------

#[test]
fn pw0368_every_read_of_an_owned_table_leads_with_a_reader() {
    assert_refused(
        &[(
            "Notes.pw",
            &notes("key     author, id", "key     id, author"),
        )],
        "PW0368",
        "`key id, author` leads with `id`",
    );
    assert_refused(
        &[(
            "Notes.pw",
            &notes(
                "index   by_to on to",
                "index   by_to on to\n    index   by_added on added",
            ),
        )],
        "PW0368",
        "`index by_added on added` leads with `added`",
    );
    assert_refused(
        &[(
            "Notes.pw",
            &notes(
                "index   by_to on to",
                "index   by_to on to\n    unique  by_text on to, text",
            ),
        )],
        "PW0368",
        "`unique by_text on to, text` holds no `author`",
    );
    // The neighbours: an index by the owner, one by a sharer, and a unique
    // index per owner.
    assert_clean(&[(
        "Notes.pw",
        &notes(
            "index   by_to on to",
            "index   by_to on to\n    index   by_author_added on author, added\n    unique  by_to_author_text on to, author, text",
        ),
    )]);
}

// --- PW0369: what its owner alone reads -----------------------------------------

#[test]
fn pw0369_a_private_field_is_one_no_other_reader_reads_rows_by() {
    for (private, says) in [
        ("author", "names its owner"),
        ("to", "names a field it shares with"),
        ("id", "names a field of its key"),
        ("added", "names its order"),
        ("nothing", "`private nothing` names no field of `Note`"),
    ] {
        assert_refused(
            &[(
                "Notes.pw",
                &notes("private draft", &format!("private draft, {private}")),
            )],
            "PW0369",
            says,
        );
    }
    // In an index a sharer reads by.
    assert_refused(
        &[(
            "Notes.pw",
            &notes(
                "index   by_to on to",
                "index   by_to on to\n    index   by_to_draft on to, draft",
            ),
        )],
        "PW0369",
        "`private draft` is in `by_to_draft`",
    );
    // Private, and no one owns its rows.
    assert_refused(
        &[(
            "Notes.pw",
            &notes("    owned   by author\n    shares  with to\n", ""),
        )],
        "PW0369",
        "keeps fields private and no one owns its rows",
    );
    // The neighbours: the order kept private where no one else reads the
    // rows, and a private field in an index its owner reads by.
    assert_clean(&[(
        "Notes.pw",
        &notes("    shares  with to\n", "")
            .replacen("    index   by_to on to\n", "", 1)
            .replacen("private draft", "private draft, added", 1),
    )]);
    assert_clean(&[(
        "Notes.pw",
        &notes(
            "index   by_to on to",
            "index   by_to on to\n    index   by_author_draft on author, draft",
        ),
    )]);
}

#[test]
fn pw0369_the_seen_row_is_the_compilers_to_declare() {
    assert_refused(
        &[(
            "Notes.pw",
            &notes(
                "table Notes",
                "type NoteSeen = NoteSeen { id: NoteId }\n\ntable Notes",
            ),
        )],
        "PW0369",
        "`NoteSeen` is the record a reader `Notes` shares with is answered",
    );
}

#[test]
fn private_is_still_a_declarations_visibility_after_a_table() {
    // `private` heads a table's clause only where a field's name follows
    // it; before a declaration's word it is that declaration's visibility.
    let src = format!(
        "{}\nprivate fn helper() -> Int !{{}} {{\n    1\n}}\n",
        fixture("Notes.pw")
    );
    let parsed = pw_syntax::parse_tree(&src);
    assert!(parsed.ok(), "{:?}", parsed.errors);
    let hir = pw_core::lower::lower_file(&src, &parsed.green);
    assert!(
        hir.all_decls()
            .any(|(_, d)| d.name == "helper" && d.kind == pw_core::hir::DeclKind::Fn),
        "`private fn helper` is no function"
    );
    let t = &pw_core::tables::declared(&hir)[0];
    assert_eq!(t.private_fields(), ["draft"]);
    assert!(t.unread.is_empty(), "{:?}", t.unread);
}

// --- L2 (ADR-0395): a public table, and who may write a table's rows ------------

/// A public table owned by its author: anyone reads its posts, by any key,
/// index or whole, and its author alone writes them (ruling 4).
const POSTS: &str = "module Posts\n\nimport capability.{ UserId }\n\nopaque type PostId = String\n\ntype Post = Post { author: UserId, id: PostId, day: Int, slug: String }\n\npublic table Posts\n    row     Post\n    key     author, id\n    order   day\n    index   by_day on day\n    unique  by_slug on slug\n    owned   by author\n    bounded 100\n";

const POST_DATA: &str = "module PostData\n\nimport Posts\n\nsource PostData\n    holds        Posts\n    transactions serializable\n    reads        strong\n    changes      none\n    sets         one_call\n";

/// `Posts.pw` with `from` written `to`.
fn posts(from: &str, to: &str) -> String {
    assert!(POSTS.contains(from), "{from:?} is not in Posts.pw");
    POSTS.replacen(from, to, 1)
}

/// Each generated declaration of a table declared in `src`, as [`generated`]
/// reads `Notes`'.
fn generated_in(src: &str) -> Vec<(String, String)> {
    let mut files = platform();
    files.push(("Table.pw".to_string(), src.to_string()));
    let units = units(&files);
    let hirs: Vec<&pw_core::hir::Hir> = units.iter().map(|u| &u.hir).collect();
    let ws = pw_core::resolve::Workspace::build(&hirs);
    let sigs = pw_core::signatures::Signatures::build(&ws, &hirs);
    let unit = units.len() - 1;
    let hir = &units[unit].hir;
    let shown = |t: Option<&pw_core::resolved::TypeResolution>| {
        t.map_or("?".to_string(), ToString::to_string)
    };
    hir.generated
        .keys()
        .filter_map(|id| {
            let sig = sigs.by_def(pw_core::resolve::DefId { unit, decl: id.0 })?;
            Some((
                hir.decl(*id).name.clone(),
                format!(
                    "({}) -> {}",
                    sig.params
                        .iter()
                        .map(|p| shown(p.as_ref()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    shown(sig.returns.as_ref())
                ),
            ))
        })
        .collect()
}

#[test]
fn a_public_owned_table_is_read_by_anyone_and_written_by_its_owner() {
    let got = generated_in(POSTS);
    let sig = |name: &str| {
        found_one(
            got.iter().find(|(n, _)| n == name).map(|(_, s)| s.clone()),
            &format!("`{name}` is not given: {got:#?}"),
        )
    };
    let handle = "capability.User<UserId>";
    // Every read by plain values, by the key, a prefix, an index, a unique
    // index or whole: its rows are every reader's.
    assert_eq!(sig("get"), "(UserId, PostId) -> Option<Post>");
    assert_eq!(sig("of_author"), "(UserId) -> List<Post>");
    assert_eq!(sig("by_day"), "(Int) -> List<Post>");
    assert_eq!(sig("by_slug"), "(String) -> Option<Post>");
    assert_eq!(sig("all"), "() -> List<Post>");
    // Every write by its owner's handle, a delete's in the owner's place.
    assert_eq!(
        sig("insert"),
        format!("({handle}, Post) -> Result<(), Post>")
    );
    assert_eq!(sig("put"), format!("({handle}, Post) -> Result<(), Post>"));
    assert_eq!(sig("delete"), format!("({handle}, PostId) -> ()"));
    assert_eq!(sig("delete_of_author"), format!("({handle}) -> ()"));
    let handed: Vec<&(String, String)> = got
        .iter()
        .filter(|(n, s)| {
            s.contains(handle)
                && !["insert", "put", "delete", "delete_of_author"].contains(&n.as_str())
        })
        .collect();
    assert!(handed.is_empty(), "a read takes a handle: {handed:#?}");
    // It checks clean: an index another field leads, a value unique across
    // owners and a bound are a public table's to state.
    assert_clean(&[("Posts.pw", POSTS), ("PostData.pw", POST_DATA)]);
}

#[test]
fn tables_json_states_a_public_tables_readers_and_writers() {
    let files = program(&[("Posts.pw", POSTS), ("PostData.pw", POST_DATA)]);
    let build = held(
        pw_core::program::build(&units(&files)),
        "the program builds",
    );
    let json = &build.tables;
    let posts = found_one(
        json.tables.iter().find(|t| t.schema.name == "Posts"),
        "Posts",
    );
    let stated = held(serde_json::to_value(posts), "tables.json's Posts");
    assert_eq!(stated["public"], serde_json::Value::Bool(true), "{stated}");
    assert_eq!(posts.owner.as_deref(), Some("author"));
    let readers: Vec<(&str, Option<&str>)> = posts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.reader.as_deref()))
        .collect();
    for (name, reader) in &readers {
        let writes = ["insert", "put", "delete", "delete_of_author"].contains(name);
        assert_eq!(
            *reader,
            writes.then_some("author"),
            "`{name}`'s handle: {readers:?}"
        );
    }
    // A table that is not public says nothing of it.
    let notes = found_one(
        json.tables.iter().find(|t| t.schema.name == "Notes"),
        "Notes",
    );
    let text = held(serde_json::to_string(notes), "tables.json's Notes");
    assert!(!text.contains("\"public\""), "{text}");
}

#[test]
fn pw0368_a_public_tables_key_still_leads_with_its_owner() {
    assert_refused(
        &[
            (
                "Posts.pw",
                &posts("key     author, id", "key     id, author"),
            ),
            ("PostData.pw", POST_DATA),
        ],
        "PW0368",
        "`key id, author` leads with `id`",
    );
}

#[test]
fn pw0370_a_public_table_shares_with_no_one() {
    let shared = posts(
        "type Post = Post { author: UserId, id: PostId, day: Int, slug: String }",
        "type Post = Post { author: UserId, id: PostId, to: UserId, day: Int, slug: String }",
    )
    .replacen(
        "    owned   by author\n",
        "    owned   by author\n    shares  with to\n",
        1,
    );
    assert_refused(
        &[("Posts.pw", &shared), ("PostData.pw", POST_DATA)],
        "PW0370",
        "`public table Posts` shares its rows with `to`",
    );
}

#[test]
fn pw0369_a_public_table_keeps_nothing_private() {
    assert_refused(
        &[
            (
                "Posts.pw",
                &posts(
                    "    owned   by author\n",
                    "    owned   by author\n    private slug\n",
                ),
            ),
            ("PostData.pw", POST_DATA),
        ],
        "PW0369",
        "`public table Posts` keeps `slug` private",
    );
}

#[test]
fn pw0370_public_is_the_one_word_a_table_takes() {
    for word in ["private", "user", "session"] {
        assert_refused(
            &[(
                "Notes.pw",
                &notes("table Notes\n", &format!("{word} table Notes\n")),
            )],
            "PW0370",
            &format!("`{word} table Notes`: `public` is the one word"),
        );
    }
    // The neighbour: `public`, read by every reader.
    assert_clean(&[("Posts.pw", POSTS), ("PostData.pw", POST_DATA)]);
}

#[test]
fn pw6924_a_public_table_refers_as_a_table_no_one_owns() {
    // A public table's rows are every reader's: it refers to a table no one
    // owns, as the guestbook's entries name their book.
    let topics_posts = posts(
        "type Post = Post { author: UserId, id: PostId, day: Int, slug: String }",
        "type Post = Post { author: UserId, id: PostId, day: Int, slug: String, topic: Topics.TopicId }",
    )
    .replacen("import capability.{ UserId }\n", "import capability.{ UserId }\nimport Topics\n", 1)
    .replacen("    owned   by author\n", "    owned   by author\n    refers  topic to Topics\n", 1);
    let data = POST_DATA
        .replacen("import Posts\n", "import Posts\nimport Topics\n", 1)
        .replacen("holds        Posts\n", "holds        Posts, Topics\n", 1);
    let files = [
        ("Posts.pw", topics_posts.as_str()),
        ("PostData.pw", data.as_str()),
        ("Topics.pw", TOPICS),
    ];
    assert_eq!(within_one_owner(&files), Vec::<String>::new());
    // And a public table refers to no table read by its reader alone, whose
    // rows it would tell of.
    let premium_posts = posts(
        "type Post = Post { author: UserId, id: PostId, day: Int, slug: String }",
        "type Post = Post { author: UserId, id: PostId, day: Int, slug: String, member: UserId }",
    )
    .replacen(
        "import capability.{ UserId }\n",
        "import capability.{ UserId }\nimport Premiums\n",
        1,
    )
    .replacen(
        "    owned   by author\n",
        "    owned   by author\n    refers  member to Premiums\n",
        1,
    );
    let data = POST_DATA
        .replacen("import Posts\n", "import Posts\nimport Premiums\n", 1)
        .replacen("holds        Posts\n", "holds        Posts, Premiums\n", 1);
    let refused = within_one_owner(&[
        ("Posts.pw", premium_posts.as_str()),
        ("PostData.pw", data.as_str()),
        ("Premiums.pw", PREMIUMS),
    ]);
    assert_eq!(refused.len(), 1, "{refused:#?}");
}

/// Topics, written by `command`, beside the source that holds it.
fn topics_written(clauses: &str, app: &str) -> Vec<(String, String)> {
    let topics = format!("{TOPICS}{clauses}");
    let data = "module TopicData\n\nimport Topics\n\nsource TopicData\n    holds        Topics\n    transactions serializable\n    reads        strong\n    changes      none\n    sets         one_call\n";
    found(&[
        ("Topics.pw", topics.as_str()),
        ("TopicData.pw", data),
        ("app.pw", app),
    ])
}

const TOPICS_APP: &str = "module topics.app\n\nimport Topics.{ Topic }\nimport Topics\n\ncommand add(topic: Topic) -> Result<(), Topic>\n    requires    Anyone\n    transaction serializable\n{\n    Topics.insert(topic)\n}\n";

#[test]
fn pw6920_a_table_a_readers_command_writes_says_who_may_write_its_rows() {
    let got = topics_written("", TOPICS_APP);
    assert!(
        got.iter().any(
            |(c, m)| c == "PW6920" && m.contains("`Topics` is written at any reader's request")
        ),
        "{got:#?}"
    );
    // Through a function it calls, too.
    let helper = TOPICS_APP.replacen(
        "command add(topic: Topic) -> Result<(), Topic>\n    requires    Anyone\n    transaction serializable\n{\n    Topics.insert(topic)\n}\n",
        "fn kept(topic: Topic) -> Result<(), Topic> !{ database.write<Topics> } {\n    Topics.insert(topic)\n}\n\ncommand add(topic: Topic) -> Result<(), Topic>\n    requires    Anyone\n    transaction serializable\n{\n    kept(topic)\n}\n",
        1,
    );
    let got = topics_written("", &helper);
    assert!(got.iter().any(|(c, _)| c == "PW6920"), "{got:#?}");
    // The neighbours: `written by anyone`, said on purpose; and `owned by`,
    // the fixture's notes, each written by its owner.
    assert_eq!(topics_written("    written by anyone\n", TOPICS_APP), []);
    assert_clean(&[("app.pw", &fixture("app.pw"))]);
}

#[test]
fn pw6920_a_table_a_command_the_clock_runs_for_a_reader_writes_says_who_may_write() {
    let scheduled = "module topics.app\n\nimport clock.{ minutes }\nimport Topics.{ Topic }\nimport Topics\n\nopaque type InteractionId = String\n\ncommand later(topic: Topic) -> ()\n    requires    Anyone\n    transaction serializable\n{\n    schedule add_later(topic) after minutes(1)\n}\n\ncommand add_later(topic: Topic) -> Result<(), Topic>\n    invoked_by    Clock\n    idempotent_by InteractionId\n    transaction   serializable\n{\n    Topics.insert(topic)\n}\n";
    let got = topics_written("", scheduled);
    let told = got
        .iter()
        .find(|(c, _)| c == "PW6920")
        .map(|(_, m)| m.clone());
    assert!(told.is_some(), "{got:#?}");
    let related: Vec<String> = diagnostics(&[
        ("Topics.pw", TOPICS),
        (
            "TopicData.pw",
            "module TopicData\n\nimport Topics\n\nsource TopicData\n    holds        Topics\n    transactions serializable\n    reads        strong\n    changes      none\n    sets         one_call\n",
        ),
        ("app.pw", scheduled),
    ])
    .into_iter()
    .filter(|d| d.code == "PW6920")
    .flat_map(|d| d.related.into_iter().map(|r| r.label))
    .collect();
    assert!(
        related
            .iter()
            .any(|m| m.contains("`later` schedules `add_later`, which writes it")),
        "{related:#?}"
    );
    // A clock command no reader's command schedules writes for no reader.
    let unscheduled = scheduled.replacen(
        "    schedule add_later(topic) after minutes(1)\n",
        "    ()\n",
        1,
    );
    let got = topics_written("", &unscheduled);
    assert!(!got.iter().any(|(c, _)| c == "PW6920"), "{got:#?}");
}

/// A program whose reader pays: `pay`'s body is `begins`, `paid`'s, which
/// answers the outcome, is `settles`; and `joined` runs as a reader signs in,
/// its body `joins`.
fn receipts(begins: &str, settles: &str, joins: &str) -> String {
    r#"module receipts.app

import clock.{ minutes }
import payments.{ begin, Settled }
import Receipts.{ Receipt }
import Receipts

opaque type InteractionId = String

fn asked(order: String) -> Bool !{ payments.begin } {
    match begin(order, 500) { Ok(_) => true, Err(_) => false }
}

command pay(order: String) -> Bool
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
{
    BEGINS
}

command pay_later(order: String) -> Bool
    invoked_by    Clock
    idempotent_by InteractionId
    transaction   serializable
{
    asked(order)
}

command record(order: String) -> ()
    invoked_by    Clock
    idempotent_by InteractionId
    transaction   serializable
{
    Receipts.put(Receipt { id: order, payment: "later" })
}

command again(order: String) -> ()
    invoked_by    Clock
    idempotent_by InteractionId
    transaction   serializable
{
    schedule again(order) after minutes(1)
    schedule record(order) after minutes(1)
}

command joined() -> Bool
    invoked_by    Identity
    idempotent_by InteractionId
    transaction   serializable
{
    JOINS
}

command paid(outcome: Settled) -> ()
    invoked_by    Payments
    idempotent_by InteractionId
    transaction   serializable
{
    SETTLES
}
"#
    .replace("BEGINS", begins)
    .replace("SETTLES", settles)
    .replace("JOINS", joins)
}

/// What the program `app` is told of `Receipts`, declared with `written`: each
/// refusal, with each note and the source it points at.
fn told_of_receipts(app: &str, written: &str) -> Vec<(String, Vec<(String, String)>)> {
    let table = format!(
        "module Receipts\n\ntype Receipt = Receipt {{ id: String, payment: String }}\n\ntable \
         Receipts\n    row     Receipt\n    key     id\n{written}"
    );
    let data = "module ReceiptData\n\nimport Receipts\n\nsource ReceiptData\n    holds        \
                Receipts\n    transactions serializable\n    reads        strong\n    changes      \
                none\n    sets         one_call\n";
    diagnostics(&[
        ("Receipts.pw", &table),
        ("ReceiptData.pw", data),
        ("app.pw", app),
    ])
    .into_iter()
    .map(|d| {
        let notes = d
            .related
            .into_iter()
            .map(|r| (r.label, app[r.span].to_string()));
        (format!("{} {}", d.code, d.message), notes.collect())
    })
    .collect()
}

const PUTS: &str = "Receipts.put(Receipt { id: outcome.order, payment: outcome.payment })";
const BEGINS: &str = "match begin(order, 500) { Ok(_) => true, Err(_) => false }";

/// **What a payment settles is written for who began it** (ADR-0451): the
/// command its outcome invokes runs as its payer, for the order their command
/// named, so a table it writes says who may write its rows, wherever the
/// payment was begun and however far on the write is; and the refusal names
/// each command on the way as what it does.
#[test]
fn pw6920_a_table_a_command_writes_for_a_payer_says_who_may_write() {
    let begun = "`pay` begins a payment, whose outcome `paid` answers,";
    let writes = "writes it on its reader's behalf, and runs for any reader's request";
    for (begins, settles, how, at) in [
        (
            BEGINS,
            PUTS,
            format!("{begun} which {writes}"),
            "begin(order, 500)",
        ),
        (
            "asked(order)",
            PUTS,
            format!("{begun} which {writes}"),
            "asked(order)",
        ),
        (
            "schedule pay_later(order) after minutes(1)\n    true",
            PUTS,
            format!("`pay` schedules `pay_later`, which leads to `paid`, which {writes}"),
            "schedule pay_later(order) after minutes(1)",
        ),
        (
            BEGINS,
            "schedule record(outcome.order) after minutes(1)",
            format!("{begun} which leads to `record`, which {writes}"),
            "begin(order, 500)",
        ),
        // Through one more, which schedules itself too.
        (
            BEGINS,
            "schedule again(outcome.order) after minutes(1)",
            format!("{begun} which leads to `record`, which {writes}"),
            "begin(order, 500)",
        ),
    ] {
        let app = receipts(begins, settles, "true");
        let got = told_of_receipts(&app, "");
        assert_eq!(got.len(), 1, "{begins}, {settles}: {got:#?}");
        let (refused, notes) = &got[0];
        assert!(
            refused.starts_with("PW6920 `Receipts` is written at any reader's request"),
            "{begins}, {settles}: {refused}"
        );
        assert_eq!(notes, &[(how, at.to_string())], "{begins}, {settles}");
        let said = told_of_receipts(&app, "    written by anyone\n");
        assert!(said.is_empty(), "{begins}, {settles}: {said:#?}");
    }
    // Where no reader's command begins one, its outcome is no reader's.
    let got = told_of_receipts(&receipts("order == \"\"", PUTS, "true"), "");
    assert!(got.is_empty(), "{got:#?}");
}

/// **What runs as a reader signs in runs for any reader** (ADR-0451): over
/// what they wrote as a guest, so a row they named then is named by it, itself
/// or by the payment it begins.
#[test]
fn pw6920_a_table_written_as_a_reader_signs_in_says_who_may_write() {
    let signs_in = "and runs for any reader who signs in";
    for (joins, how, at) in [
        (
            "Receipts.put(Receipt { id: \"kept\", payment: \"none\" })\n    true",
            format!("`joined` writes it, {signs_in}"),
            "Receipts.put(Receipt { id: \"kept\", payment: \"none\" })",
        ),
        (
            "match begin(\"kept\", 500) { Ok(_) => true, Err(_) => false }",
            format!(
                "`joined` begins a payment, whose outcome `paid` answers, which writes it on its \
                 reader's behalf, {signs_in}"
            ),
            "begin(\"kept\", 500)",
        ),
        (
            "schedule record(\"kept\") after minutes(1)\n    true",
            format!(
                "`joined` schedules `record`, which writes it on its reader's behalf, {signs_in}"
            ),
            "schedule record(\"kept\") after minutes(1)",
        ),
    ] {
        let app = receipts("true", PUTS, joins);
        let got = told_of_receipts(&app, "");
        assert_eq!(got.len(), 1, "{joins}: {got:#?}");
        let (refused, notes) = &got[0];
        assert!(refused.starts_with("PW6920 `Receipts` is"), "{refused}");
        assert_eq!(notes, &[(how, at.to_string())], "{joins}");
        let said = told_of_receipts(&app, "    written by anyone\n");
        assert!(said.is_empty(), "{joins}: {said:#?}");
    }
}

#[test]
fn pw6920_an_owned_table_is_not_written_by_anyone_too() {
    assert_refused(
        &[(
            "Notes.pw",
            &notes(
                "    owned   by author\n",
                "    owned   by author\n    written by anyone\n",
            ),
        )],
        "PW6920",
        "`Notes` is `owned by author` and `written by anyone`",
    );
}

/// `Topics` with a user in its row, `field` holding them, its head and its
/// clauses as given, written by a reader's command.
fn topics_naming(head: &str, types: &str, field: &str, clauses: &str) -> Vec<(String, String)> {
    topics_told(head, types, field, clauses)
        .into_iter()
        .map(|d| (d.code.to_string(), d.message))
        .collect()
}

/// The whole of what is said of [`topics_naming`]'s table, repairs too.
fn topics_told(head: &str, types: &str, field: &str, clauses: &str) -> Vec<Diagnostic> {
    let topics = format!(
        "module Topics\n\nimport capability.{{ UserId }}\nimport context.{{ Account }}\n\n{types}opaque type TopicId = String\n\ntype Topic = Topic {{ id: TopicId, {field}, title: String }}\n\n{head} Topics\n    row     Topic\n    key     id\n{clauses}"
    );
    diagnostics(&[
        ("Topics.pw", topics.as_str()),
        ("TopicData.pw", TOPIC_DATA),
        ("app.pw", TOPICS_APP),
    ])
}

const TOPIC_DATA: &str = "module TopicData\n\nimport Topics\n\nsource TopicData\n    holds        Topics\n    transactions serializable\n    reads        strong\n    changes      none\n    sets         one_call\n";

/// ADR-0462, found by a stranger's reading of pleris.dev: a table of notes
/// whose `owned by` was forgotten checked clean once it said `written by
/// anyone`, and showed every reader everyone's notes.
#[test]
fn pw6927_a_table_that_names_a_user_says_who_may_read_its_rows() {
    let anyone = "    written by anyone\n";
    let got = topics_naming("table", "", "author: UserId", anyone);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert!(
        got[0].0 == "PW6927"
            && got[0]
                .1
                .contains("`Topics` names a user in `author`, and does not say who may read it"),
        "{got:#?}"
    );
    // Both answers check clean: every reader reads it, said on purpose, and
    // each row its owner's, whose key its owner leads.
    assert_eq!(
        topics_naming("public table", "", "author: UserId", anyone),
        []
    );
    assert_clean(&[("app.pw", &fixture("app.pw"))]);
    // The neighbour: a table whose rows name no user is asked nothing.
    assert_eq!(topics_naming("table", "", "day: Int", anyone), []);
}

#[test]
fn pw6927_a_user_is_found_wherever_a_row_holds_them() {
    let anyone = "    written by anyone\n";
    for (types, field) in [
        ("", "seen: Option<UserId>"),
        ("", "likes: List<UserId>"),
        ("", "account: Account"),
        ("opaque type MemberId = UserId\n\n", "member: MemberId"),
        ("type By = Guest | Member(UserId)\n\n", "by: By"),
        (
            "type Stamp = Stamp { by: UserId, day: Int }\n\n",
            "stamp: Stamp",
        ),
        (
            "type Stamp = Stamp { by: UserId, day: Int }\ntype Kept = Kept { last: Option<Stamp> }\n\n",
            "kept: Kept",
        ),
    ] {
        let name = field.split(':').next().unwrap_or_default();
        let got = topics_naming("table", types, field, anyone);
        assert!(
            got.iter()
                .any(|(c, m)| c == "PW6927" && m.contains(&format!("names a user in `{name}`"))),
            "{field}: {got:#?}"
        );
        let said = topics_naming("public table", types, field, anyone);
        assert!(
            !said.iter().any(|(c, _)| c == "PW6927"),
            "{field}: {said:#?}"
        );
    }
}

/// What each repair says to write is what the table needs: the owner is a
/// field that holds one user, wherever it stands among the others that name
/// some, and an owned table states no bound (PW0368).
#[test]
fn pw6927_says_what_to_write_for_the_table_it_is_told_of() {
    let anyone = "    written by anyone\n";
    let repairs = |field: &str, clauses: &str| {
        let told = topics_told("table", "", field, clauses);
        assert_eq!(told.len(), 1, "{field}: {told:#?}");
        let d = &told[0];
        assert_eq!(d.code, "PW6927");
        (
            d.message.clone(),
            d.repairs
                .iter()
                .map(|r| r.description.clone())
                .collect::<Vec<_>>(),
        )
    };
    let (_, own) = repairs("author: UserId", anyone);
    assert_eq!(own.len(), 2, "{own:#?}");
    assert!(
        own[0].starts_with(
            "declare `owned by author` in the place of `written by anyone`, its key led by \
             `author`: "
        ),
        "{own:#?}"
    );
    assert!(
        own[1].starts_with("or write `public table Topics`"),
        "{own:#?}"
    );
    let (_, bounded) = repairs("author: UserId", &format!("    bounded 100\n{anyone}"));
    assert!(
        bounded[0].contains("its key led by `author` and its `bounded` left out: "),
        "{bounded:#?}"
    );
    // Which of two users owns a row is not known here, nor whether the other
    // may read it: a message's reader may, and one a report is about may not.
    // So both are asked, and neither is assumed.
    let (_, two) = repairs("approver: UserId, author: UserId", anyone);
    assert_eq!(
        two[0],
        "declare `owned by approver`, or by `author` if the row is that user's, in the place of \
         `written by anyone`, its key led by the same field: the owner alone reads and writes the \
         row, unless `shares with` another field lets the user it names read it too"
    );
    // A list's users are not shared with by their field (PW0370), so it says
    // how several users read one thing.
    let (_, group) = repairs("sender: UserId, to: List<UserId>", anyone);
    assert_eq!(
        group[0],
        "declare `owned by sender` in the place of `written by anyone`, its key led by `sender`: \
         each user reads and writes their own rows alone, and `shares with` takes a field that is \
         one user's id, so what several users read is a row for each of them"
    );
    // The author is found past a field that names a user and owns nothing.
    let (message, late) = repairs("done: Option<UserId>, author: UserId", anyone);
    assert!(message.contains("names a user in `author`"), "{message}");
    assert!(
        late[0].starts_with("declare `owned by author`"),
        "{late:#?}"
    );
    // Where no field is one user's id, the row needs one.
    let (message, nested) = repairs("done: Option<UserId>", anyone);
    assert!(message.contains("names a user in `done`"), "{message}");
    assert!(
        nested[0].starts_with("hold each row's owner in a field of its own"),
        "{nested:#?}"
    );
}

/// Reports a reader files and a moderator alone reads: no row is its
/// writer's alone, and not every reader is shown one. Nothing said of the
/// table may be false of it, and `public table` is its answer: the table
/// leaves it to its queries, and the query says `requires`.
#[test]
fn pw6927_says_nothing_untrue_of_a_table_a_guarded_query_reads() {
    let reports = |head: &str| {
        format!(
            "module Reports\n\nimport capability.{{ UserId, id_of }}\nimport context.{{ current_user }}\n\nopaque type ReportId = String\n\ntype Report = Report {{ id: ReportId, by: UserId, text: String }}\n\n{head} Reports\n    row     Report\n    key     id\n    bounded 100\n    written by anyone\n\nsource ReportData\n    holds        Reports\n    transactions serializable\n    reads        strong\n    changes      none\n\npredicate Moderator()\n    says \"Only a moderator reads the reports.\"\n\npublic query Filed() -> List<Report>\n    requires    Moderator\n    cache       private\n    freshness   60.seconds\n    consistency strong\n{{\n    Reports.all()\n}}\n\ncommand file(id: ReportId, text: String) -> ()\n    requires    Anyone\n    transaction serializable\n    invalidates Filed()\n{{\n    Reports.put(Report {{ id: id, by: id_of(current_user()), text: text }})\n}}\n"
        )
    };
    let told = diagnostics(&[("Reports.pw", &reports("table"))]);
    assert_eq!(told.len(), 1, "{told:#?}");
    let d = &told[0];
    assert_eq!(d.code, "PW6927");
    assert_eq!(
        d.message,
        "`Reports` names a user in `by`, and does not say who may read it: a query may show any \
         of its rows to any reader"
    );
    assert_eq!(
        d.repairs[1].description,
        "or write `public table Reports`, if its rows are not private to the users they name: a \
         query that should show them to some readers alone must limit them itself, by `requires` or by \
         which rows it answers"
    );
    for said in d.repairs.iter().map(|r| r.description.as_str()).chain([
        d.message.as_str(),
        d.explanation.as_deref().unwrap_or_default(),
    ]) {
        assert!(!said.contains("every reader may read every row"), "{said}");
        assert!(!said.contains("request reads every row"), "{said}");
    }
    assert_clean(&[("Reports.pw", &reports("public table"))]);
}

/// A direct message is no one user's alone and is private all the same: the
/// answer is an owner who shares it, and what is said must lead there.
#[test]
fn pw6927_leads_a_message_between_two_users_to_its_owner() {
    let messages = |table: &str, inbox: &str, send: &str| {
        format!(
            "module Messages\n\nimport capability.{{ User, UserId, id_of }}\nimport context.{{ current_user }}\n\nopaque type MessageId = String\n\ntype Message = Message {{ sender: UserId, id: MessageId, to: UserId, text: String }}\n\ntable Messages\n    row     Message\n{table}\nsource MessageData\n    holds        Messages\n    transactions serializable\n    reads        strong\n    changes      none\n{inbox}\ncommand send(id: MessageId, to: UserId, text: String) -> ()\n    requires    Anyone\n    transaction serializable\n{send}"
        )
    };
    let told = diagnostics(&[(
        "Messages.pw",
        &messages(
            "    key     id\n    written by anyone\n",
            "",
            "{\n    Messages.put(Message { sender: id_of(current_user()), id: id, to: to, text: text })\n}\n",
        ),
    )]);
    assert_eq!(told.len(), 1, "{told:#?}");
    let d = &told[0];
    assert_eq!(d.code, "PW6927");
    assert!(d.repairs[0].description.contains("`owned by sender`"));
    assert!(d.repairs[0].description.contains("`shares with`"));
    // As the first repair says to write it, each of the two reads it.
    assert_clean(&[(
        "Messages.pw",
        &messages(
            "    key     sender, id\n    index   by_to on to\n    owned   by sender\n    shares  with to\n",
            "\nuser query Inbox(me: User<UserId>) -> List<Message>\n    cache private\n    key   me\n{\n    Messages.by_to(me)\n}\n",
            "    invalidates Inbox(current_user())\n{\n    let me = current_user()\n    Messages.put(me, Message { sender: id_of(me), id: id, to: to, text: text })\n}\n",
        ),
    )]);
}

#[test]
fn pw6927_is_told_alone_where_another_rule_asks_the_same() {
    let codes = |got: Vec<(String, String)>| got.into_iter().map(|(c, _)| c).collect::<Vec<_>>();
    let anyone = "    written by anyone\n";
    // Nothing said of who writes it: PW6920 asks, and its first answer,
    // `owned by`, answers who reads it too.
    assert_eq!(
        codes(topics_naming("table", "", "author: UserId", "")),
        ["PW6920"]
    );
    // A handle in a row is PW6901's.
    let handle = topics_naming("table", "", "author: capability.User<UserId>", anyone);
    assert!(
        handle.iter().any(|(c, _)| c == "PW6901") && !handle.iter().any(|(c, _)| c == "PW6927"),
        "{handle:#?}"
    );
    // A word that is not `public` is PW0370's, whose repairs are the same two.
    assert_eq!(
        codes(topics_naming("private table", "", "author: UserId", anyone)),
        ["PW0370"]
    );
    // So is a table that shares its rows, or keeps a field of them private,
    // and forgets whose they are: each repair is its owner.
    for (clause, code) in [
        ("    shares with author\n", "PW0370"),
        ("    private title\n", "PW0369"),
    ] {
        let got = topics_naming("table", "", "author: UserId", &format!("{clause}{anyone}"));
        assert_eq!(codes(got), [code]);
    }
}

#[test]
fn pw6927_asks_nothing_of_a_table_only_the_platform_writes() {
    // Stated as a limit in ADR-0462: no reader writes it, so it cannot be
    // `owned by` anyone, and the one answer left would not always be true.
    let clocked = "module topics.app\n\nimport Topics.{ Topic }\nimport Topics\n\nopaque type InteractionId = String\n\ncommand add(topic: Topic) -> Result<(), Topic>\n    invoked_by    Clock\n    idempotent_by InteractionId\n    transaction   serializable\n{\n    Topics.insert(topic)\n}\n";
    let topics = TOPICS
        .replacen(
            "module Topics\n",
            "module Topics\n\nimport capability.{ UserId }\n",
            1,
        )
        .replacen("title: String", "author: UserId, title: String", 1);
    let got = found(&[
        ("Topics.pw", topics.as_str()),
        ("TopicData.pw", TOPIC_DATA),
        ("app.pw", clocked),
    ]);
    assert_eq!(got, []);
}

#[test]
fn a_public_table_no_one_owns_gives_what_a_table_does() {
    let plain = format!("{TOPICS}    bounded 100\n    written by anyone\n");
    let public = plain.replacen("\ntable Topics", "\npublic table Topics", 1);
    assert_ne!(plain, public);
    assert_eq!(generated_in(&plain), generated_in(&public));
}

#[test]
fn written_is_read_as_its_grammar_says() {
    for (clause, says) in [
        (
            "    written by everyone\n",
            "is written `written by anyone`",
        ),
        ("    written when Matched\n", "ADR-0384's `written when`"),
    ] {
        let got = topics_written(clause, TOPICS_APP);
        assert!(
            got.iter().any(|(c, m)| c == "PW0361" && m.contains(says)),
            "{clause}: {got:#?}"
        );
    }
}

#[test]
fn a_shared_sequence_requires_a_public_owner_and_is_opt_in() {
    assert!(!generated_in(POSTS).iter().any(|(n, _)| n == "allocate_id"));
    let opted = format!("{POSTS}    sequence shared\n");
    assert_clean(&[("Posts.pw", &opted), ("PostData.pw", POST_DATA)]);
    assert!(generated_in(&opted).contains(&(
        "allocate_id".to_string(),
        "(capability.User<UserId>) -> Int".to_string()
    )));
    let other = opted.replace("Posts", "Articles");
    assert_refused(
        &[("Posts.pw", &opted), ("Articles.pw", &other)],
        "PW0361",
        "more than one table",
    );
    let unowned = opted.replace("    owned   by author\n", "");
    assert_refused(
        &[("Posts.pw", &unowned), ("PostData.pw", POST_DATA)],
        "PW0361",
        "public owned table",
    );
    let private = opted.replace("public table Posts", "table Posts");
    assert_refused(
        &[("Posts.pw", &private), ("PostData.pw", POST_DATA)],
        "PW0361",
        "public owned table",
    );
}

#[test]
fn a_query_cannot_reserve_even_through_a_helper() {
    let posts = format!("{POSTS}    sequence shared\n");
    let reader = r#"module Reader

import Posts
import context.{ current_user }

fn next_id() -> Int {
    Posts.allocate_id(current_user())
}

query Next() -> Int
    consistency strong
{
    next_id()
}
"#;
    assert_refused(
        &[
            ("Posts.pw", &posts),
            ("PostData.pw", POST_DATA),
            ("Reader.pw", reader),
        ],
        "PW0401",
        "database.allocate",
    );
}
