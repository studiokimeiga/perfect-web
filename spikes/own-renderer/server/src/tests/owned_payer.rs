//! **What a payment settles is written as the reader who began it** (G6,
//! ADR-0451): the command the program declares `invoked_by Payments` reads
//! and writes the owned rows of that reader, after their browser signed out,
//! and no other reader's row with the same key; once, however often the
//! provider says so; on memory and on PostgreSQL. The payment is begun by the
//! program and paid at the development provider, whose signed word the
//! server is told over its own webhook.
use super::store_payments::{pay, paying_at};
use super::tables::Asserted;
use super::*;

const ORDERS: &str = r#"module Orders
import capability.{ UserId }
type Order = Order { owner: UserId, id: String, stands: String }
table Orders
    row     Order
    key     owner, id
    owned   by owner
source OrderData
    holds        Orders
    transactions serializable
    reads        strong
    changes      none
    sets         one_call
"#;

const APP: &str = r#"module owned.shop
import capability.{ User, UserId, id_of }
import context.{ current_user, account_of }
import payments.{ begin, Settled, PaymentStatus }
import Orders.{ Order }
import Orders
opaque type InteractionId = String
event OrderChanged(owner: UserId)
user query Stands(reader: User<UserId>) -> String
    freshness      0.seconds
    consistency    read_your_writes
    cache          private
    key            reader
    invalidates_on OrderChanged(reader)
    concurrency    one_per_key
    on_key_change  cancel
    timeout        2.seconds
{
    match Orders.get(reader, "order-1") { Some(order) => order.stands, None => "NO_ORDER" }
}
command place(id: String) -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    match begin(id, 1250) {
        Ok(payment) => {
            Orders.put(current_user(), Order { owner: id_of(current_user()), id: id, stands: payment.page })
            Ok(1)
        },
        Err(_) => Err("no payment was begun"),
    }
}
command settled(outcome: Settled) -> Result<Int, String>
    invoked_by    Payments
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    let who = match account_of(current_user()) { Some(account) => account.handle, None => "A_GUEST" }
    match outcome.status {
        PaymentStatus.Succeeded => match Orders.get(current_user(), outcome.order) {
            Some(order) => {
                Orders.put(current_user(), Order { owner: order.owner, id: order.id, stands: who })
                Ok(1)
            },
            None => Err("the payer has no such order"),
        },
        _ => Ok(0),
    }
}
user page OrderPage() {
    route     "/"
    placement origin
    cache     private
    let order = query Stands(current_user())
    view { <title>Order</title><main><p id="order">{order}</p></main> }
}
"#;

fn built() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(&[], &[("Orders.pw", ORDERS), ("shop.pw", APP)])
}

fn page(server: &Server, session: &str) -> String {
    fetched_as(server, "/", Some(session))
        .into_iter()
        .map(|(_, s)| s)
        .collect()
}

/// `session` places `order-1`, which stands at the provider's page its
/// payment is paid on, as the session's own page says it.
fn placed(server: &Server, session: &str) -> String {
    let answered = server
        .command_answer(
            "owned.shop.place",
            session,
            &[serde_json::json!("order-1")],
            Some(session),
        )
        .asserted("an order placed");
    assert!(answered.committed, "{answered:?}");
    let page = page(server, session);
    let at = page.find("http://127.0.0.1").unwrap_or(page.len());
    let url: String = page[at..].chars().take_while(|c| *c != '<').collect();
    assert!(url.contains("/pay/"), "the payment's page: {page}");
    url
}

/// The witness, on whichever layer `server` serves its tables from.
fn owned_payer_contract(server: &Server) {
    server.identity.use_provider(
        Arc::new(super::sign_in::TestProvider::default()),
        super::sign_in::REDIRECT,
    );
    let signed_in = |session: &str, user: &str| {
        server.identity.signed_in_for_test(session, user, user);
    };
    paying_at(server, |_| {
        signed_in("alice-session", "alice");
        signed_in("bob-session", "bob");
        // Each places an order of theirs, and both are `order-1`.
        let alices = placed(server, "alice-session");
        let bobs = placed(server, "bob-session");
        assert_ne!(alices, bobs);
        // No request runs the command a payment's outcome invokes.
        let pressed = super::sign_in::exchanged(
            server,
            "POST /command/owned.shop.settled HTTP/1.1\r\nHost: t\r\nCookie: pw-session=bob-session\r\nSec-Fetch-Site: same-origin\r\nContent-Length: 2\r\n\r\n[]",
        );
        assert!(pressed.starts_with("HTTP/1.1 404"), "{pressed}");
        // Her browser signs out; the payment is still hers.
        let out = super::sign_in::exchanged(
            server,
            "POST /sign-out HTTP/1.1\r\nHost: t\r\nCookie: pw-session=alice-session\r\nSec-Fetch-Site: same-origin\r\nContent-Length: 0\r\n\r\n",
        );
        assert!(out.starts_with("HTTP/1.1 303"), "{out}");
        assert!(server.identity.principals().of("alice-session").is_none());
        let paid = pay(&alices, "4242424242424242");
        assert!(paid.contains("Paid."), "{paid}");
        // Another session of the payer's reads what the settling wrote, her
        // handle with it; bob's order of the same id awaits his own payment.
        signed_in("alice-new", "alice");
        let alice = page(server, "alice-new");
        assert!(alice.contains("@alice"), "{alice}");
        let bob = page(server, "bob-session");
        assert!(bob.contains(&bobs), "{bob}");
        // Heard again, it is settled no second time.
        let heard = server
            .payments
            .get()
            .map(|p| p.settled.lock().expect("settled").clone());
        let heard = heard.unwrap_or_default();
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert_eq!(
            (heard[0].owner.as_str(), heard[0].order.as_str()),
            ("alice", "order-1")
        );
        assert!(server.settle_payment(&heard[0]).is_ok());
        assert!(page(server, "alice-new").contains("@alice"));
        // One who signed in to no account pays for an order of their own.
        let guests = placed(server, "no-ones-session");
        assert!(pay(&guests, "4242424242424242").contains("Paid."));
        let guest = page(server, "no-ones-session");
        assert!(guest.contains("A_GUEST"), "{guest}");
        assert!(page(server, "bob-session").contains(&bobs));
    });
}

#[test]
fn a_payments_command_writes_its_payers_owned_rows_after_sign_out_in_memory() {
    let (_dir, out) = built();
    let server = Server::from_build(out.clone(), out).asserted("the generic memory server");
    owned_payer_contract(&server);
}

#[test]
fn a_payments_command_writes_its_payers_owned_rows_after_sign_out_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "owned_payer");
    let (_dir, out) = built();
    let server = super::tables_pg::serve(&out, &schema);
    owned_payer_contract(&server);
    let guest = format!("{}:A_GUES", identity::guest_user("no-ones-session"));
    assert_eq!(
        schema.texts(
            "SELECT convert_from(owner, 'UTF8') || ':' || left(convert_from(stands, 'UTF8'), 6) \
             FROM \"Orders\" ORDER BY stands"
        ),
        ["alice:@alice", guest.as_str(), "bob:http:/"]
    );
    assert_eq!(
        schema.count("pw_interactions"),
        "5",
        "three orders placed and two payments settled"
    );
}

/// The program, and what it does as a reader signs in: the order they placed
/// as a guest is their account's.
fn built_joining() -> (tempfile::TempDir, std::path::PathBuf) {
    let joined = r#"command joined() -> ()
    invoked_by    Identity
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    match previous_user() {
        Some(guest) => match Orders.get(guest, "order-1") {
            Some(order) => {
                Orders.put(current_user(), Order { owner: id_of(current_user()), id: order.id, stands: order.stands })
                Orders.delete(guest, order.id)
            },
            None => (),
        },
        None => (),
    }
}
user page OrderPage() {"#;
    let app = APP
        .replace(
            "current_user, account_of",
            "current_user, previous_user, account_of",
        )
        .replace("user page OrderPage() {", joined);
    super::tables::built(&[], &[("Orders.pw", ORDERS), ("shop.pw", &app)])
}

/// **A limit, held as it is** (ADR-0451, `docs/KNOWN_LIMITATIONS.md`): a
/// payment stays the one's who began it. One begun by a guest who signs in and
/// then pays is settled as the guest, whose order their account now holds, so
/// it is not told that it is paid. One begun once they signed in is.
#[test]
fn a_payment_a_guest_began_does_not_follow_them_to_their_account() {
    let (_dir, out) = built_joining();
    let server = Server::from_build(out.clone(), out).asserted("the generic memory server");
    let provider = Arc::new(super::sign_in::TestProvider::default());
    server
        .identity
        .use_provider(provider.clone(), super::sign_in::REDIRECT);
    paying_at(&server, |_| {
        let begun = placed(&server, "came-with");
        let account = super::sign_in::signed_in(&server, &provider, "came-with", "ada");
        assert!(
            page(&server, &account).contains(&begun),
            "the order is hers"
        );
        assert!(pay(&begun, "4242424242424242").contains("Paid."));
        let heard = server
            .payments
            .get()
            .map(|p| p.settled.lock().expect("settled").clone());
        let owners: Vec<_> = heard
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.owner)
            .collect();
        assert_eq!(owners, [identity::guest_user("came-with")]);
        let after = page(&server, &account);
        assert!(after.contains(&begun), "still to be paid: {after}");
        // Control: begun as herself, it is hers when it is paid.
        let hers = placed(&server, &account);
        assert!(pay(&hers, "4242424242424242").contains("Paid."));
        let after = page(&server, &account);
        assert!(after.contains("@ada"), "{after}");
    });
}
