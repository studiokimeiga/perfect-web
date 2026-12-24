// One compiled, bounded program and one contract for both adapters.
const ROOT: &str = "pw:tables/roots#insert";
const REPLY: &str = "pw:tables/replies#insert";
const COPY: &str = "pw:tables/extensions#insert";

fn lifetime_units(link: &str) -> Vec<Unit> {
    lifetime_fixture(link, false)
}

fn lifetime_fixture(link: &str, images: bool) -> Vec<Unit> {
    let files = [
        (
            "Roots.pw",
            r#"module Roots
import capability.{ UserId }
type Root = Root { author: UserId, id: Int }
public table Roots
    row Root
    key author, id
    owned by author
    bounded 3
    dependents Replies
    sequence shared
"#,
        ),
        (
            "Replies.pw",
            r#"module Replies
import capability.{ UserId }
type Reply = Reply { author: UserId, id: Int, parent: UserId, post: Int }
public table Replies
    row Reply
    key author, id
    owned by author
    bounded 4
    index by_parent on parent, post
    lifetime parent, post in Roots
    dependents Extensions
"#,
        ),
        (
            "Extensions.pw",
            r#"module Extensions
import capability.{ UserId }
type Extra = Extra { author: UserId, id: Int }
public table Extensions
    row Extra
    key author, id
    owned by author
    bounded 4
    lifetime author, id in Replies
"#,
        ),
        (
            "FeedData.pw",
            r#"module FeedData
import Roots
import Replies
import Extensions
source FeedData
    holds Roots, Replies, Extensions
    transactions serializable
    reads strong
    changes none
    sets one_call
"#,
        ),
        (
            "app.pw",
            r#"module owned.app
import Roots
import Roots.{ Root }
import capability.{ id_of }
import context.{ current_user }

command create() -> Int
    requires Anyone
    transaction serializable
{
    let me = current_user()
    let id = Roots.allocate_id(me)
    let inserted = Roots.insert(me, Root { author: id_of(me), id: id })
    id
}

command supply(id: Int) -> Int
    requires Anyone
    transaction serializable
{
    let me = current_user()
    let inserted = Roots.insert(me, Root { author: id_of(me), id: id })
    id
}

predicate SignedIn
    says "Sign in first."

predicate OwnsRoot(id: Int)
    says "Only its author can remove a post."
{
    match Roots.get(id_of(current_user()), id) {
        Some(_) => true,
        None => false,
    }
}

fn erase(id: Int) -> () {
    Roots.delete_subtree(current_user(), id)
}

command Remove(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    let removed = erase(id)
    id
}

command Twice(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    let first = erase(id)
    let second = erase(id)
    id
}

predicate Negative(id: Int)
    says "Negative only."
{
    id < 0
}

command BySign(id: Int) -> Int
    requires SignedIn, Negative(id)
    transaction serializable
{
    let removed = erase(id)
    id
}

command WrongAnswer(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    let removed = erase(id)
    id - 1
}

command Skip(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    if id == 0 {
        let removed = erase(id)
        id
    } else {
        id
    }
}

command Redirect(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    let removed = erase(id - 1)
    id
}
"#,
        ),
    ];
    let mut files: Vec<_> = files
        .iter()
        .map(|(n, s)| (n.to_string(), s.replace("parent, post", link)))
        .collect();
    if images {
        for (name, text) in &mut files {
            if name == "Extensions.pw" {
                *text = text
                    .replace("type Extra", "import PostImage\ntype Extra")
                    .replace("id: Int }", "id: Int, image: Option<PostImage.Ref> }")
                    .replace(
                        "    lifetime",
                        "    asset image from PostImage\n    lifetime",
                    );
            } else if name == "FeedData.pw" {
                *text = text
                    .replace("source FeedData", "import PostImage\nsource FeedData")
                    .replace("Replies, Extensions", "Replies, Extensions, PostImage");
            }
        }
        files.push((
            "PostImage.pw".into(),
            r#"module PostImage
upload PostImage
    route "/uploads/post-image"
    serves "/images"
    max_bytes 5_000_000
    types png, jpeg
    max_width 4096
    max_height 4096
"#
            .into(),
        ));
    }
    units_of(files)
}

fn lifetime_program() -> Program {
    from_units_with(
        lifetime_units("parent, post"),
        pw_host::tables::Manifest::for_lifetime_tables,
    )
}

fn must_refuse<T, E: std::fmt::Debug>(result: Result<T, E>, expected: &str) {
    let actual = format!("{:?}", result.assert_err(expected));
    assert!(
        actual.contains(expected),
        "expected {expected}, got {actual}"
    );
}

fn row(owner: &str, id: i64) -> serde_json::Value {
    json!({"author":owner,"id":id})
}

fn reply(id: i64, owner: &str, post: i64) -> serde_json::Value {
    json!({"author":"grace","id":id,"parent":owner,"post":post})
}

fn contract(program: &Program, db: &Db) {
    let read = |table: &str, owner: &str, id: i64| {
        db.read(
            &format!("pw:tables/{table}#get"),
            &[json!(owner), json!(id)],
        )
        .assert_ok("read committed key")
    };
    let empty = || {
        assert!(read("roots", "ada", -1).is_null());
    };
    // A duplicate identity across authors, a forged seed and an orphan
    // must all roll back the initial rows and their completion flag.
    for invalid in [row("grace", -1), row("grace", 1), row("grace", 0)] {
        must_refuse(
            db.seed_once(&[(ROOT, row("ada", -1)), (ROOT, invalid)]),
            "distinct negative lifetime ID",
        );
        empty();
    }
    let strict = db.seed_once(&[(ROOT, row("ada", -1)), (REPLY, reply(-2, "other", -1))]);
    assert!(
        format!("{:?}", strict.assert_err("wrong parent owner"))
            .contains("references a missing Roots")
    );
    empty();
    let seed = [
        (COPY, row("grace", -2)),
        (REPLY, reply(-2, "ada", -1)),
        (ROOT, row("ada", -1)),
    ];
    assert!(db.seed_once(&seed).assert_ok("forward references"));
    assert!(!db.seed_once(&seed).assert_ok("seeded once"));
    assert_eq!(read("extensions", "grace", -2), row("grace", -2));

    let mut tx = db.begin().assert_ok("begin");
    let spent = tx.allocate_id().assert_ok("reserve");
    assert_eq!(spent, 1);
    tx.write(ROOT, &[row("ada", spent)])
        .assert_ok("bind fresh id");
    must_refuse(tx.write(ROOT, &[row("grace", spent)]), "fresh lifetime ID");
    must_refuse(tx.commit(), "fresh lifetime ID");
    assert!(read("roots", "ada", spent).is_null());
    for forged in [spent, 0, -3, 999] {
        let mut tx = db.begin().assert_ok("forgery");
        must_refuse(tx.write(ROOT, &[row("grace", forged)]), "fresh lifetime ID");
        must_refuse(tx.commit(), "fresh lifetime ID");
    }

    let mut tx = db.begin().assert_ok("insert");
    let id = tx.allocate_id().assert_ok("reserve parent");
    let child = tx.allocate_id().assert_ok("reserve child");
    tx.write(REPLY, &[reply(child, "ada", id)])
        .assert_ok("reply first");
    tx.write(ROOT, &[row("ada", id)]).assert_ok("insert parent");
    tx.commit().assert_ok("publish both");
    assert_eq!(read("replies", "grace", child), reply(child, "ada", id));
    let mut tx = db.begin().assert_ok("wrong extension owner");
    tx.write(COPY, &[row("ada", child)])
        .assert_ok("deferred check");
    must_refuse(tx.prepare(), "references a missing Replies");
    assert!(read("extensions", "ada", child).is_null());
    let mut tx = db.begin().assert_ok("new extension");
    tx.write(COPY, &[row("grace", child)])
        .assert_ok("inherited identity");
    tx.commit().assert_ok("extension published");

    for (op, args) in [
        ("pw:tables/replies#put", vec![reply(child, "ada", -1)]),
        ("pw:tables/roots#delete", vec![json!("ada"), json!(id)]),
        ("pw:tables/roots#delete-of-author", vec![json!("ada")]),
        (
            "pw:tables/roots#delete-subtree",
            vec![json!("ada"), json!(id)],
        ),
    ] {
        let mut tx = db.begin().assert_ok("no bypass");
        must_refuse(
            tx.write(op, &args),
            &format!("undeclared table operation {op}"),
        );
        tx.commit().assert_ok("unknown operation staged nothing");
        assert_eq!(read("roots", "ada", id), row("ada", id));
        assert_eq!(read("roots", "ada", -1), row("ada", -1));
        assert_eq!(read("replies", "grace", child), reply(child, "ada", id));
    }
    // Exercise the Wasm callbacks as well as the trusted direct API.
    let call = |name, args: &[Val]| {
        let tx = db.begin().assert_ok("compiled insert");
        let result = authorized(
            program,
            name,
            "lin",
            &tx,
            &pw_host::Limits::unbounded(),
            args,
            true,
            &AtomicUsize::new(0),
        );
        (tx, result)
    };
    let (tx, refusal) = call("supply", &[Val::S64(id)]);
    let why = refusal.assert_err("a component cannot choose an issued ID");
    assert!(why.contains("fresh lifetime ID"), "{why}");
    must_refuse(tx.commit(), "fresh lifetime ID");
    let (tx, created) = call("create", &[]);
    assert_eq!(created, Ok(vec![Val::S64(4)]));
    tx.commit().assert_ok("at capacity");
    assert_eq!(read("roots", "lin", 4), row("lin", 4));
    let mut tx = db.begin().assert_ok("over bound");
    let fourth = tx.allocate_id().assert_ok("reserve fourth");
    must_refuse(
        tx.write(ROOT, &[row("lin", fourth)]),
        "cannot grow past its declared bound of 3",
    );
    tx.commit().assert_ok("no extra row");
    assert!(read("roots", "lin", fourth).is_null());
}

fn invocation(
    program: &Program,
    db: &Db,
    wire: &str,
    command: &str,
    caller: Caller,
    signed_in: bool,
    id: i64,
) -> Result<(Removal, Vec<Val>), String> {
    with_request(program, wire, command, caller, signed_in, id, |request| {
        prepare_deletion(db, request)
    })
}

fn with_request<T>(
    program: &Program,
    wire: &str,
    command: &str,
    caller: Caller,
    signed_in: bool,
    id: i64,
    run: impl FnOnce(&pw_host::engine::Subtree<'_>) -> T,
) -> T {
    let c = program.component(command);
    let request = pw_host::engine::Subtree {
        event: None,
        approved: wire,
        candidate: wire,
        uploads: &program.uploads,
        command: &pw_host::engine::Prepared::compile(&c.bytes).assert_ok("compile"),
        contract: &c.contract,
        granted: &c.granted(),
        predicates: &program.predicates(),
        limits: &pw_host::Limits::unbounded(),
        caller: &caller,
        signed_in,
        id,
    };
    run(&request)
}

fn event_program(events: &str) -> (Program, String) {
    event_fixture(events, false)
}

fn event_fixture(events: &str, images: bool) -> (Program, String) {
    let mut units = lifetime_fixture("parent, post", images);
    let app = units
        .iter_mut()
        .find(|u| u.src.starts_with("module owned.app"))
        .assert_ok("app");
    app.src = app.src.replace(
        "command Remove(id: Int) -> Int",
        &format!("event Deleted(post: Int)\n\ncommand Remove(id: Int) -> Int\n    emits {events}"),
    );
    app.hir = pw_core::lower::lower_file(&app.src, &pw_syntax::parse_tree(&app.src).green);
    let wire = pw_core::build::build(&units)
        .assert_ok("build")
        .tables_artifact()
        .assert_ok("wire");
    (
        from_units_with(units, pw_host::tables::Manifest::for_lifetime_tables),
        wire,
    )
}

fn deletion_wire() -> String {
    pw_core::build::build(&lifetime_units("parent, post"))
        .assert_ok("compile deletion")
        .tables_artifact()
        .assert_ok("plan")
}

fn subtree_contract(program: &Program, db: &Db) {
    let wire = deletion_wire();
    let run = |name, caller, signed, id| invocation(program, db, &wire, name, caller, signed, id);
    let remove = || run("Remove", as_user("ada"), true, -1);
    let read = |table: &str, owner: &str, id: i64| {
        db.read(
            &format!("pw:tables/{table}#get"),
            &[json!(owner), json!(id)],
        )
        .assert_ok("committed")
    };
    let unchanged = || {
        assert_eq!(read("roots", "ada", -1), row("ada", -1));
        assert_eq!(read("replies", "grace", -3), reply(-3, "ada", -1));
        assert_eq!(read("extensions", "grace", -3), row("grace", -3));
    };
    assert!(
        db.seed_once(&[
            (ROOT, row("ada", -1)),
            (ROOT, row("ada", -2)),
            (REPLY, reply(-3, "ada", -1)),
            (COPY, row("grace", -3)),
            (REPLY, reply(-4, "ada", -2)),
            (COPY, row("grace", -4)),
            (
                REPLY,
                json!({"author":"bob","id":-5,"parent":"ada","post":-1})
            ),
            (COPY, row("bob", -5)),
        ])
        .assert_ok("seed two trees")
    );
    let mut stale: serde_json::Value = serde_json::from_str(&wire).expect("plan");
    stale["manifest"]["hash"] = json!("an older adapter schema");
    must_refuse(
        invocation(
            program,
            db,
            &stale.to_string(),
            "Remove",
            as_user("ada"),
            true,
            -1,
        ),
        "differs from the open adapter",
    );
    let missing = run("Remove", as_user("ada"), true, -99).assert_err("missing");
    let foreign = run("Remove", as_user("grace"), true, -1).assert_err("foreign");
    assert!(missing.contains("denied the invocation"), "{missing}");
    assert_eq!(missing, foreign);
    // This predicate accepts both IDs. The adapter itself still checks
    // the complete owner key before discovering even one child.
    must_refuse(
        run("BySign", as_user("ada"), true, -99),
        "subtree root denied",
    );
    must_refuse(
        run("BySign", as_user("grace"), true, -1),
        "subtree root denied",
    );
    let mut seed = db.begin().assert_ok("another root");
    let positive = seed.allocate_id().assert_ok("reserve");
    seed.write(ROOT, &[row("ada", positive)])
        .assert_ok("positive root");
    seed.commit().assert_ok("publish positive root");
    must_refuse(
        run("BySign", as_user("ada"), true, positive),
        "denied the invocation",
    );
    assert_eq!(read("roots", "ada", positive), row("ada", positive));
    must_refuse(run("Remove", as_user("ada"), false, -1), "signed-in user");
    must_refuse(run("Remove", Caller::Nobody, true, -1), "signed-in user");
    must_refuse(
        run(
            "Remove",
            Caller::IdentityTransition {
                previous_guest: "old".into(),
                current: "ada".into(),
            },
            true,
            -1,
        ),
        "signed-in user",
    );
    must_refuse(
        run("Twice", as_user("ada"), true, -1),
        "exactly one subtree request",
    );
    must_refuse(run("Redirect", as_user("ada"), true, -1), "authorized root");
    must_refuse(
        run("Skip", as_user("ada"), true, -1),
        "exactly one subtree request",
    );
    must_refuse(
        run("WrongAnswer", as_user("ada"), true, -1),
        "answer must be the selected ID",
    );
    unchanged();
    let (tx, result) = remove().assert_ok("authorized root");
    assert_eq!(result, [Val::S64(-1)]);
    assert_eq!(
        tx.written().keys().map(String::as_str).collect::<Vec<_>>(),
        ["Extensions", "Replies", "Roots"]
    );
    drop(tx);
    unchanged();
    remove().assert_ok("retry").0.publish().assert_ok("publish");
    assert!(read("roots", "ada", -1).is_null());
    assert!(read("replies", "grace", -3).is_null());
    assert!(read("extensions", "grace", -3).is_null());
    assert!(read("replies", "bob", -5).is_null());
    assert!(read("extensions", "bob", -5).is_null());
    assert_eq!(read("roots", "ada", -2), row("ada", -2));
    assert_eq!(read("replies", "grace", -4), reply(-4, "ada", -2));
    assert_eq!(read("extensions", "grace", -4), row("grace", -4));
    assert_eq!(remove().assert_err("already deleted"), missing);
    let (empty, _) =
        run("Remove", as_user("ada"), true, positive).assert_ok("root with no children");
    assert_eq!(
        empty
            .written()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["Roots"]
    );
    empty.publish().assert_ok("root only");
    assert!(read("roots", "ada", positive).is_null());
}

// The only references are two hops below the non-asset root. Two different
// trees keep the same generation. A table-only turn cannot pass this test.
fn image_program() -> (Program, String) {
    let build = pw_core::build::build(&lifetime_fixture("parent, post", true)).assert_ok("build");
    let wire = build.tables_artifact().assert_ok("image plan");
    let program = from_units_with(
        lifetime_fixture("parent, post", true),
        pw_host::tables::Manifest::for_lifetime_tables,
    );
    (program, wire)
}

fn seed_images(tx: &mut Tx, image: &Reference) -> [i64; 2] {
    let mut ids = [0; 2];
    for id in &mut ids {
        *id = tx.allocate_id().assert_ok("root id");
        let child = tx.allocate_id().assert_ok("reply id");
        tx.write(ROOT, &[row("ada", *id)]).assert_ok("post");
        tx.write(REPLY, &[reply(child, "ada", *id)])
            .assert_ok("reply");
        tx.write(COPY, &[json!({"author":"grace","id":child,"image":image})])
            .assert_ok("image");
    }
    ids
}

fn image_removal(program: &Program, db: &Db, wire: &str, id: i64, last: bool) -> Removal {
    let (change, answer) = invocation(program, db, wire, "Remove", as_user("ada"), true, id)
        .assert_ok("remove through the compiled command");
    assert_eq!(answer, [Val::S64(id)]);
    let plans = change.asset_plans().assert_ok("asset delta");
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].collect, last);
    if !last {
        assert_eq!(plans[0].generation.references.get("PostImage"), Some(&1));
    }
    change
}
