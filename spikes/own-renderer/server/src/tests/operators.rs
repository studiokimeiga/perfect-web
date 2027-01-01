//! **An operator's commands** (ADR-0454), asked for as an operator asks: at the
//! host's socket, one line and its answer. On memory and on PostgreSQL.
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;

use super::tables::Asserted;
use super::*;

/// A shop: what is left of each thing, which its operator says, and each
/// reader's own orders, which its operator moves along.
const APP: &str = r#"module shop
import capability.{ User, UserId, id_of }
import context.{ current_user, user_named }
import Orders.{ Order }
import Orders
import Stock.{ Thing }
import Stock
opaque type InteractionId = String
event StockChanged(item: String)
event OrderChanged(owner: UserId)
public query Left(item: String) -> Int
    freshness      60.seconds
    consistency    strong
    key            item
    invalidates_on StockChanged(item)
{
    match Stock.get(item) { Some(thing) => thing.left, None => 0 }
}
user query Stands(reader: User<UserId>) -> String
    freshness      60.seconds
    consistency    read_your_writes
    cache          private
    key            reader
    invalidates_on OrderChanged(reader)
{
    match Orders.get(reader, "o-1") { Some(order) => order.stands, None => "NO_ORDER" }
}
command place(id: String) -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    Orders.put(current_user(), Order { owner: id_of(current_user()), id: id, stands: "placed" })
    Ok(1)
}
command restock(item: String, left: Int) -> Result<Int, String>
    invoked_by    Operator
    idempotent_by InteractionId
    transaction   serializable
    emits         StockChanged(item)
{
    if left < 0 {
        Err("fewer than none")
    } else {
        Stock.put(Thing { item: item, left: left })
        Ok(left)
    }
}
command sell(item: String) -> Result<Int, String>
    invoked_by    Operator
    idempotent_by InteractionId
    transaction   serializable
    emits         StockChanged(item)
{
    match Stock.get(item) {
        Some(thing) => {
            Stock.put(Thing { item: item, left: thing.left - 1 })
            Ok(thing.left - 1)
        },
        None => Err("there is no such thing"),
    }
}
command move_along(owner: UserId, id: String, stands: String) -> Result<Int, String>
    invoked_by    Operator
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(owner)
{
    match Orders.get(user_named(owner), id) {
        Some(order) => {
            Orders.put(user_named(owner), Order { owner: order.owner, id: id, stands: stands })
            Ok(1)
        },
        None => Err("they have no such order"),
    }
}
public page Shelf(item: String) {
    route     "/shelf/{item}"
    placement origin
    let left = query Left(item)
    view { <title>Shelf</title><main><p id="left">{left}</p></main> }
}
user page Mine() {
    route     "/"
    placement origin
    cache     private
    let stands = query Stands(current_user())
    view { <title>Mine</title><main><p id="stands">{stands}</p></main> }
}
"#;

/// One source holds both tables; an order is its reader's own.
const TABLES: [(&str, &str); 3] = [
    (
        "Orders.pw",
        r#"module Orders
import capability.{ UserId }
type Order = Order { owner: UserId, id: String, stands: String }
table Orders
    row     Order
    key     owner, id
    owned   by owner
"#,
    ),
    (
        "Stock.pw",
        r#"module Stock
type Thing = Thing { item: String, left: Int }
table Stock
    row     Thing
    key     item
"#,
    ),
    (
        "ShopData.pw",
        r#"module ShopData
import Orders
import Stock
source ShopData
    holds        Orders, Stock
    transactions serializable
    reads        strong
    changes      none
    sets         one_call
"#,
    ),
];

fn built() -> (tempfile::TempDir, std::path::PathBuf) {
    let mut sources = TABLES.to_vec();
    sources.push(("shop.pw", APP));
    super::tables::built(&[], &sources)
}

/// The socket of `server`, in a directory of its own. A socket's path may be no
/// longer than a hundred bytes, so not where a test's other files are.
pub(super) struct Asked {
    dir: tempfile::TempDir,
}

impl Asked {
    pub(super) fn of(server: &Arc<Server>) -> Asked {
        let asked = Asked { dir: a_directory() };
        let listener = operator::listen(&asked.at()).asserted("its socket");
        let server = server.clone();
        std::thread::spawn(move || operator::answer_each(&server, &listener));
        asked
    }

    fn at(&self) -> std::path::PathBuf {
        self.dir.path().join("operator.sock")
    }

    fn line(&self, line: &str) -> serde_json::Value {
        let mut stream = UnixStream::connect(self.at()).asserted("a connection");
        stream.write_all(line.as_bytes()).asserted("sent");
        let mut said = String::new();
        let read = BufReader::new(stream).read_line(&mut said);
        assert!(read.is_ok(), "{read:?}");
        serde_json::from_str(&said).asserted("one line of JSON")
    }

    pub(super) fn ask(
        &self,
        command: &str,
        arguments: serde_json::Value,
        name: &str,
    ) -> serde_json::Value {
        let asked = serde_json::json!({ "command": command, "arguments": arguments, "name": name });
        self.line(&format!("{asked}\n"))
    }

    /// Whether it committed, and why not where it says so.
    pub(super) fn came_to(
        &self,
        command: &str,
        of: serde_json::Value,
        name: &str,
    ) -> (bool, String) {
        let said = self.ask(command, of, name);
        let why = said["why"].as_str().unwrap_or_default().to_string();
        (said["committed"] == true, why)
    }
}

fn a_directory() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("pw-op-")
        .tempdir_in("/tmp")
        .asserted("a directory");
    let own = std::fs::Permissions::from_mode(0o700);
    std::fs::set_permissions(dir.path(), own).asserted("its own user's alone");
    dir
}

pub(super) fn shows(server: &Server, path: &str, session: &str) -> String {
    let page: String = fetched_as(server, path, Some(session))
        .into_iter()
        .map(|(_, part)| part)
        .collect();
    let main = page.split("<main").nth(1).unwrap_or_default();
    let text = main.split_once("<p").map_or("", |(_, rest)| rest);
    let text = text.split_once('>').map_or("", |(_, rest)| rest);
    let text = text.split("</p>").next().unwrap_or_default();
    // What a value is marked with is no text of it.
    let mut shown = String::new();
    for part in text.split("<!--") {
        shown.push_str(part.split_once("-->").map_or(part, |(_, rest)| rest));
    }
    shown
}

/// The witness, on whichever layer `server` keeps its tables in.
fn operates(server: Server) {
    server.identity.use_provider(
        Arc::new(super::sign_in::TestProvider::default()),
        super::sign_in::REDIRECT,
    );
    for user in ["alice", "bob"] {
        server.identity.signed_in_for_test(user, user, user);
        let placed = server
            .command_answer("shop.place", user, &[serde_json::json!("o-1")], Some(user))
            .asserted("an order placed");
        assert!(placed.committed, "{placed:?}");
    }
    let server = Arc::new(server);
    let asked = Asked::of(&server);
    let tea = |left: i64| serde_json::json!(["tea", left]);
    let committed = (true, String::new());

    // What no reader may write is written.
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "0");
    let said = asked.ask("shop.restock", tea(3), "n-1");
    assert_eq!(
        said,
        serde_json::json!({ "committed": true, "answer": { "$case": "ok" }, "why": null })
    );
    let left = shows(&server, "/shelf/tea", "alice");
    assert_eq!(left, "3", "read again, though it was fresh");

    // Asked again under its name it is one asking; under another, another.
    assert_eq!(
        asked.came_to("shop.sell", serde_json::json!(["tea"]), "n-2"),
        committed
    );
    assert_eq!(
        asked.came_to("shop.sell", serde_json::json!(["tea"]), "n-2"),
        committed
    );
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "2");
    assert_eq!(
        asked.came_to("shop.sell", serde_json::json!(["tea"]), "n-3"),
        committed
    );
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "1");
    let (again, why) = asked.came_to("shop.sell", serde_json::json!(["milk"]), "n-3");
    assert!(
        !again && why.contains("first asked with other arguments"),
        "{why}"
    );

    // An error it declares is its answer, commits nothing, and is asked again.
    let cocoa = serde_json::json!(["cocoa"]);
    let said = asked.ask("shop.sell", cocoa.clone(), "n-4");
    assert_eq!(
        (&said["committed"], &said["answer"]["value"]),
        (
            &serde_json::json!(false),
            &serde_json::json!("there is no such thing")
        )
    );
    let more = serde_json::json!(["cocoa", 1]);
    assert_eq!(asked.came_to("shop.restock", more, "n-5"), committed);
    assert_eq!(
        asked.came_to("shop.sell", cocoa, "n-4"),
        committed,
        "it runs again"
    );

    // The reader it names is written for, and no other of the same order.
    let along = |owner: &str| serde_json::json!([owner, "o-1", "ready"]);
    assert_eq!(shows(&server, "/", "alice"), "placed");
    assert_eq!(
        asked.came_to("shop.move_along", along("alice"), "n-6"),
        committed
    );
    assert_eq!(shows(&server, "/", "alice"), "ready");
    assert_eq!(shows(&server, "/", "bob"), "placed");
    let said = asked.ask("shop.move_along", along("carol"), "n-7");
    assert_eq!(said["answer"]["value"], "they have no such order", "{said}");
    let (named, _) = asked.came_to("shop.move_along", along(""), "n-8");
    assert!(!named, "a reader of no name is no one");

    // No press runs one, whoever's; and no asking runs a reader's.
    for command in ["shop.restock", "shop.move_along"] {
        let pressed = super::sign_in::exchanged(
            &server,
            &format!(
                "POST /command/{command} HTTP/1.1\r\nHost: t\r\nCookie: pw-session=alice\r\n\
                 Sec-Fetch-Site: same-origin\r\nContent-Length: 2\r\n\r\n[]"
            ),
        );
        assert!(pressed.starts_with("HTTP/1.1 404"), "{pressed}");
    }
    let (readers, why) = asked.came_to("shop.place", serde_json::json!(["o-2"]), "n-9");
    assert!(!readers, "a reader's command");
    assert!(
        why.contains("no command of the operator's") && why.contains("shop.restock"),
        "{why}"
    );

    // What is no asking is told so, and the next is taken.
    for line in ["\n", "{}\n", "not json\n", "{\"command\":\"shop.sell\"}\n"] {
        assert_eq!(asked.line(line)["why"], "this is no asking", "{line}");
    }
    let long = asked.line(&format!("{}\n", "a".repeat(64 * 1024 + 10)));
    assert_eq!(long["why"], "an asking is 65536 bytes at most");
    let (_, why) = asked.came_to("shop.restock", serde_json::json!(["tea"]), "n-10");
    assert!(!why.is_empty(), "too few arguments are told");
    let (named, _) = asked.came_to("shop.restock", tea(9), "no name at all");
    assert!(!named, "a name is letters, digits, `-` and `_`");
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "1");
}

#[test]
fn an_operators_commands_are_asked_at_the_hosts_socket_in_memory() {
    let (_dir, out) = built();
    operates(Server::from_build(out.clone(), out).asserted("served"));
}

#[test]
fn an_operators_commands_are_asked_at_the_hosts_socket_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "operators");
    let (_dir, out) = built();
    operates(super::tables_pg::serve(&out, &schema));
    assert_eq!(
        schema.texts("SELECT left(convert_from(stands, 'UTF8'), 6) FROM \"Orders\" ORDER BY 1"),
        ["placed", "ready"]
    );
}

/// **An operator's command runs in the operator's session alone**: not in a
/// reader's, nor in one that the platform runs a payment's command in.
#[test]
fn an_operators_command_runs_in_no_others_session() {
    let (_dir, out) = built();
    let server = Server::from_build(out.clone(), out).asserted("served");
    let of = [serde_json::json!("tea"), serde_json::json!(7)];
    let principals = server.identity.principals();
    let payment = principals.on_payers_behalf("pay-1", "alice");
    for session in ["alice", payment.session()] {
        let ran = server.command_platform_answer("shop.restock", session, &of, Some("i-1"));
        assert!(!ran.as_ref().is_ok_and(|a| a.committed), "{ran:?}");
    }
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "0");
}

/// **The socket is where no other user can come**: in a directory that is this
/// user's alone, at a path said whole, and in the place of nothing else.
#[test]
fn a_socket_is_listened_at_where_its_own_user_alone_may_come() {
    let dir = a_directory();
    let at = dir.path().join("operator.sock");
    assert_eq!(operator::may_listen(&at), Ok(()));
    let open_to = |mode: u32| {
        let set = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(dir.path(), set).asserted("its mode");
        operator::may_listen(&at)
    };
    for mode in [0o755, 0o750, 0o701, 0o777] {
        assert!(open_to(mode).is_err(), "{mode:o}");
        assert!(operator::listen(&at).is_err(), "{mode:o}");
    }
    assert_eq!(open_to(0o700), Ok(()));
    for elsewhere in ["./operator.sock", "/no-such-directory/operator.sock"] {
        assert!(operator::may_listen(std::path::Path::new(elsewhere)).is_err());
    }
    let here = operator::may_listen(std::path::Path::new("operator.sock"));
    assert!(
        here.as_ref()
            .is_err_and(|why| why.contains("no absolute path")),
        "{here:?}"
    );
    std::fs::write(&at, "a file").asserted("a file");
    assert!(operator::listen(&at).is_err(), "it takes no file's place");
    std::fs::remove_file(&at).asserted("gone");

    // One that a host answers at is left to it, and one that was left is not.
    let first = operator::listen(&at).asserted("listened at");
    assert!(operator::listen(&at).is_err(), "another host is there");
    drop(first);
    assert!(at.exists(), "a socket outlives who listened");
    assert!(operator::listen(&at).is_ok(), "and is taken");
}

/// **What the log says of an asking is its command and whether it committed**:
/// never its arguments, nor its name.
#[test]
fn an_askings_arguments_are_not_logged() {
    let (_dir, out) = built();
    let mut server = Server::from_build(out.clone(), out).asserted("served");
    server.production = true;
    let of = [serde_json::json!("a-secret-thing"), serde_json::json!(1)];
    let said = server.operate("shop.restock", &of, "a-secret-name");
    assert_eq!(said.committed, Some(true), "{said:?}");
    let sold = server.operate("shop.sell", &of[..1], "a-secret-name");
    assert_eq!(sold.committed, Some(true), "{sold:?}");
    let logged = production::logged().join("\n");
    assert!(logged.contains("the operator's `shop.restock` committed"));
    assert!(!logged.contains("a-secret"), "{logged}");
}

/// Alice and bob each place an order, and leave their page of it open.
fn both_look(server: &Server) {
    for user in ["alice", "bob"] {
        server.identity.signed_in_for_test(user, user, user);
        let of = [Val::String("o-1".into())];
        let placed = server.command_answered("shop.place", user, &of, Some(user));
        assert!(placed.as_ref().is_ok_and(|a| a.committed), "{placed:?}");
    }
    server.tell_waiting();
    for user in ["alice", "bob"] {
        let served = server.serve_document_settled(user, "shop.Mine~ui", &Params::new(), &[]);
        assert!(served.is_ok(), "{user} looks");
    }
}

/// **An open page is told of what an operator did**, and no page that does not
/// show it; whoever asked is answered before any is, so one that cannot be told
/// takes neither the answer nor the next asking with it.
#[test]
fn an_open_page_is_told_of_what_an_operator_did() {
    let (_dir, out) = built();
    let server = Arc::new(Server::from_build(out.clone(), out).asserted("served"));
    both_look(&server);
    let asked = Asked::of(&server);
    let along = |stands: &str| serde_json::json!(["alice", "o-1", stands]);
    let committed = (true, String::new());
    // The next asking is taken once the pages have been told of the last.
    let told = |session: &str| {
        asked.line("\n");
        format!("{:?}", patch_sets(&server, session))
    };
    let bobs = told("bob");
    assert_eq!(
        asked.came_to("shop.move_along", along("ready"), "n-1"),
        committed
    );
    let alices = told("alice");
    assert!(alices.contains("ready"), "{alices}");
    assert_eq!(
        told("bob"),
        bobs,
        "bob's page shows his own, and is told nothing"
    );

    *server.told_rendered.lock().asserted("a hook") = Some(Box::new(|_: &Server| {
        std::panic::resume_unwind(Box::new("a page that cannot be told"))
    }));
    assert_eq!(
        asked.came_to("shop.move_along", along("gone"), "n-2"),
        committed
    );
    assert_eq!(
        asked.came_to("shop.move_along", along("back"), "n-3"),
        committed
    );
    assert!(server.told_rendered.lock().asserted("a hook").is_none());
}

/// **A host that takes no more readers takes its operator's askings.**
#[test]
fn an_operator_is_answered_where_the_host_is_full() {
    let (_dir, out) = built();
    let mut server = Server::from_build(out.clone(), out).asserted("served");
    server.connections = Arc::new(connections::Connections::new(0));
    let server = Arc::new(server);
    assert!(server.connections.enter().is_none(), "it is full");
    let asked = Asked::of(&server);
    let of = serde_json::json!(["tea", 3]);
    assert_eq!(
        asked.came_to("shop.restock", of, "n-1"),
        (true, String::new())
    );
}

/// **What is not known to have committed is not said to have failed**: asked
/// again under its name while its record cannot be read, one that committed is
/// told to be unknown; and once it can, it is answered, and has run once.
#[test]
fn an_asking_whose_record_cannot_be_read_is_not_said_to_have_failed_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "operator_unknown");
    let (_dir, out) = built();
    let server = super::tables_pg::serve(&out, &schema);
    let of = [serde_json::json!("tea"), serde_json::json!(5)];
    let stocked = server.operate("shop.restock", &of, "n-1");
    assert_eq!(stocked.committed, Some(true), "{stocked:?}");
    let sell = || server.operate("shop.sell", &of[..1], "n-2");
    assert_eq!(sell().committed, Some(true));
    schema
        .sql("ALTER TABLE pw_interactions RENAME TO away")
        .asserted("its records away");
    let unknown = sell();
    assert_eq!(unknown.committed, None, "{unknown:?}");
    assert!(
        unknown.answer.is_none() && unknown.why.is_some(),
        "{unknown:?}"
    );
    schema
        .sql("ALTER TABLE away RENAME TO pw_interactions")
        .asserted("its records back");
    assert_eq!(sell().committed, Some(true));
    assert_eq!(shows(&server, "/shelf/tea", "alice"), "4");
}
