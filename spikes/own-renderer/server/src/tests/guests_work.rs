//! **What a guest set going follows them to their account** (L7's G13,
//! ADR-0453): the payments they began and the runs their commands scheduled
//! are their account's once they sign in, in the transaction that moves
//! their rows; settled, run and canceled as the account from then on, and
//! never as both; on memory and on PostgreSQL. The payments are begun by the
//! program and paid at the development provider, which goes on saying that
//! the guest began them.
use super::owned_payer::ORDERS;
use super::sign_in::{TestProvider, signed_in};
use super::store_payments::{pay, paying_at, payment_of};
use super::tables::Asserted;
use super::*;

const APP: &str = r#"module guest.shop
import capability.{ User, UserId, id_of }
import context.{ current_user, previous_user, account_of }
import payments.{ begin, cancel, Settled, PaymentStatus }
import clock.{ minutes }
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
fn who() -> String {
    match account_of(current_user()) { Some(account) => account.handle, None => "A_GUEST" }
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
command stand(id: String, stands: String) -> ()
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    Orders.put(current_user(), Order { owner: id_of(current_user()), id: id, stands: stands })
}
command begin_alone() -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
{
    match begin("order-1", 1250) {
        Ok(first) => match begin("order-1", 1250) {
            Ok(again) => if first.id == again.id { Ok(1) } else { Err("another was begun") },
            Err(_) => Err("no payment was begun"),
        },
        Err(_) => Err("no payment was begun"),
    }
}
command give_up(payment: String) -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
{
    match cancel(payment) { Ok(_) => Ok(1), Err(_) => Err("not canceled") }
}
command settled(outcome: Settled) -> Result<Int, String>
    invoked_by    Payments
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    match outcome.status {
        PaymentStatus.Succeeded => match Orders.get(current_user(), outcome.order) {
            Some(order) => {
                let parts = if order.stands == "JAMMED" { 0 } else { 1 }
                let whole = 1 / parts
                Orders.put(current_user(), Order { owner: order.owner, id: order.id, stands: "PAID {whole} {who()}" })
                Ok(1)
            },
            None => Err("the payer has no such order"),
        },
        _ => Ok(0),
    }
}
command remind() -> Result<Int, String>
    invoked_by    Clock
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    match Orders.get(current_user(), "order-1") {
        Some(order) => {
            Orders.put(current_user(), Order { owner: order.owner, id: order.id, stands: "REMINDED {who()}" })
            Ok(1)
        },
        None => Err("no order to remind of"),
    }
}
command later(after: Int) -> ()
    requires Anyone
{
    schedule remind() after minutes(after)
}
command joined() -> ()
    invoked_by    Identity
    idempotent_by InteractionId
    transaction   serializable
    emits         OrderChanged(id_of(current_user()))
{
    match previous_user() {
        Some(guest) => match Orders.get(guest, "order-1") {
            Some(order) => {
                AS_IT_JOINS
                Orders.put(current_user(), Order { owner: id_of(current_user()), id: order.id, stands: order.stands })
                Orders.delete(guest, order.id)
            },
            None => (),
        },
        None => (),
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

/// The program, `as_it_joins` run by the command that signs a guest in,
/// before it moves their order.
fn built(as_it_joins: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let app = APP.replace("AS_IT_JOINS", as_it_joins);
    super::tables::built(&[], &[("Orders.pw", ORDERS), ("shop.pw", &app)])
}

/// `contract`, on the program served from memory and from PostgreSQL.
fn on_both(as_it_joins: &str, schema: &str, contract: impl Fn(&Served)) {
    let (_dir, out) = built(as_it_joins);
    let memory = Server::from_build(out.clone(), out.clone()).asserted("the memory server");
    contract(&Served::on(memory));
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, schema);
    contract(&Served::on(super::tables_pg::serve(&out, &schema)));
}

struct Served {
    server: Server,
    provider: Arc<TestProvider>,
}

impl Served {
    fn on(server: Server) -> Served {
        let provider = Arc::new(TestProvider::default());
        server
            .identity
            .use_provider(provider.clone(), super::sign_in::REDIRECT);
        Served { server, provider }
    }

    fn told(&self, session: &str, command: &str, args: &[serde_json::Value]) -> Answered {
        static PRESSES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let press = PRESSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.server
            .command_answer(
                &format!("guest.shop.{command}"),
                session,
                args,
                Some(&format!("press-{press}")),
            )
            .asserted(command)
    }

    /// `session` presses `command`, which commits.
    fn presses(&self, session: &str, command: &str, args: &[serde_json::Value]) {
        let answered = self.told(session, command, args);
        assert!(answered.committed, "{command}: {answered:?}");
    }

    /// Where `session`'s order stands, as its page says it.
    fn stands(&self, session: &str) -> String {
        let page: String = fetched_as(&self.server, "/", Some(session))
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        let (_, order) = page.split_once("<p id=\"order\"").unwrap_or(("", &page));
        let (_, order) = order.split_once('>').unwrap_or(("", order));
        order.split("</p>").next().unwrap_or_default().to_string()
    }

    /// `session` places `order-1`: the provider's page it is paid on.
    fn places(&self, session: &str) -> String {
        self.presses(session, "place", &[serde_json::json!("order-1")]);
        let stands = self.stands(session);
        let at = stands.find("http://127.0.0.1").unwrap_or(stands.len());
        let url: String = stands[at..].chars().take_while(|c| *c != '<').collect();
        assert!(url.contains("/pay/"), "the payment's page: {stands}");
        url
    }

    fn signs_in(&self, came_with: &str) -> String {
        signed_in(&self.server, &self.provider, came_with, "ada")
    }

    /// What the provider said and the host acted on.
    fn heard(&self) -> Vec<payments::Settled> {
        let payments = self.server.payments.get().expect("payments");
        payments.settled.lock().expect("settled").clone()
    }

    /// The runs pending, each by its user and how many minutes from now.
    fn runs(&self) -> Vec<(String, i64)> {
        let runs = self.server.runs().all_runs().asserted("the runs");
        let minutes = |due: i64| (due - self.server.now() + 30_000).div_euclid(60_000);
        runs.into_iter()
            .map(|r| (r.user, minutes(r.due_ms)))
            .collect()
    }

    fn user(&self, session: &str) -> String {
        self.server.identity.principals().user_of(session)
    }

    fn passes(&self, minutes: u64) {
        self.server.query_clock.0.advance(minutes * 60 * 1000);
    }
}

/// **A payment begun as a guest and paid once signed in is the account's**,
/// as the provider goes on saying whose it was; and heard again it is the
/// same outcome.
#[test]
fn a_payment_a_guest_began_is_settled_as_the_account_they_signed_in_to() {
    on_both("", "guests_payment", |s| {
        paying_at(&s.server, |_| {
            let begun = s.places("came-with");
            let account = s.signs_in("came-with");
            assert!(s.stands(&account).contains(&begun), "the order is theirs");
            assert!(pay(&begun, "4242424242424242").contains("Paid."));
            assert!(
                s.stands(&account).contains("PAID 1 @ada"),
                "{}",
                s.stands(&account)
            );
            let heard = s.heard();
            let owners: Vec<_> = heard.iter().map(|s| s.owner.clone()).collect();
            assert_eq!(owners, [identity::guest_user("came-with")]);
            // Another session's order of the same id is its own.
            let others = s.places("no-ones-session");
            assert!(s.server.settle_payment(&heard[0]).is_ok());
            assert!(s.stands("no-ones-session").contains(&others));
        });
    });
}

/// **A payment paid as a guest and heard again once they signed in is the
/// same outcome**, acted on once: not another request under its name, which
/// the host refused for as long as the provider sent it.
#[test]
fn a_payment_settled_as_a_guest_is_the_same_outcome_heard_again_as_their_account() {
    on_both("", "guests_replay", |s| {
        paying_at(&s.server, |_| {
            let begun = s.places("came-with");
            assert!(pay(&begun, "4242424242424242").contains("Paid."));
            assert!(s.stands("came-with").contains("PAID 1 A_GUEST"));
            let account = s.signs_in("came-with");
            s.presses(&account, "stand", &["order-1", "SENT"].map(Into::into));
            let again = s.server.settle_payment(&s.heard()[0]);
            assert!(again.is_ok(), "{again:?}");
            assert!(s.stands(&account).contains("SENT"), "settled twice");
        });
    });
}

/// **A guest who signs in as their payment is settled** has it settled as
/// their account: the command holds the payment to whose it is before it
/// reads anything, and the host asks again.
#[test]
fn a_guest_who_signs_in_as_their_payment_is_settled_has_it_settled_as_their_account() {
    on_both("", "guests_race", |s| {
        paying_at(&s.server, |_| {
            let begun = s.places("came-with");
            let (session, provider) = (Arc::new(Mutex::new(None)), s.provider.clone());
            let kept = session.clone();
            *s.server.before_command_authority.lock().expect("hook") =
                Some(Box::new(move |server| {
                    let account = signed_in(server, &provider, "came-with", "ada");
                    *kept.lock().expect("session") = Some(account);
                }));
            assert!(pay(&begun, "4242424242424242").contains("Paid."));
            let account = session.lock().expect("session").take();
            let account = account.expect("signed in as it was settled");
            assert!(
                s.stands(&account).contains("PAID 1 @ada"),
                "{}",
                s.stands(&account)
            );
            assert_eq!(s.heard().len(), 1, "the provider was answered at once");
        });
    });
}

/// **A settlement that kept nothing runs again when the provider says it
/// again.** Its failure had been the answer for as long as the host ran.
#[test]
fn a_settlement_that_failed_is_run_again_when_the_provider_says_it_again() {
    on_both("", "guests_again", |s| {
        paying_at(&s.server, |_| {
            let begun = s.places("ada-session");
            s.presses(
                "ada-session",
                "stand",
                &["order-1", "JAMMED"].map(Into::into),
            );
            assert!(pay(&begun, "4242424242424242").contains("Paid."));
            assert_eq!(s.heard(), [], "it could not be settled");
            let settled = payments::Settled {
                intent: payment_of(&begun),
                order: "order-1".into(),
                owner: s.user("ada-session"),
                amount: 1250,
                status: "succeeded".into(),
            };
            assert!(s.server.settle_payment(&settled).is_err(), "still jammed");
            s.presses("ada-session", "stand", &["order-1", "FREE"].map(Into::into));
            let again = s.server.settle_payment(&settled);
            assert!(again.is_ok(), "{again:?}");
            assert!(s.stands("ada-session").contains("PAID 1 A_GUEST"));
        });
    });
}

/// **A payment is canceled by whose it is**: the account once it signed in,
/// and no one else; and a payment a command began is kept though the command
/// wrote nothing, and once though it began it twice.
#[test]
fn a_payment_a_guest_began_is_canceled_by_their_account_alone() {
    on_both("", "guests_cancel", |s| {
        paying_at(&s.server, |origin| {
            s.presses("came-with", "begin_alone", &[]);
            let payment = origin.last_intent().expect("a payment begun");
            let payment = [serde_json::json!(payment)];
            let account = s.signs_in("came-with");
            for other in ["no-ones-session", "came-with"] {
                let refused = s.told(other, "give_up", &payment);
                assert!(!refused.committed, "{other}: {refused:?}");
                let why = refused.why.unwrap_or_default();
                assert!(why.contains("is not this reader's to cancel"), "{why}");
            }
            s.presses(&account, "give_up", &payment);
        });
    });
}

/// **The command that signs a guest in may cancel their payment**, whose
/// rows it holds.
#[test]
fn the_command_that_signs_a_guest_in_may_cancel_their_payment() {
    let cancels = r#"let _ = match cancel(order.stands) { Ok(_) => 1, Err(_) => 0 }"#;
    on_both(cancels, "guests_join_cancel", |s| {
        paying_at(&s.server, |origin| {
            let begun = s.places("came-with");
            let payment = payment_of(&begun);
            s.presses(
                "came-with",
                "stand",
                &["order-1", payment.as_str()].map(Into::into),
            );
            let account = s.signs_in("came-with");
            assert!(s.stands(&account).contains(&payment), "the order moved");
            assert_eq!(origin.stands(&payment).as_deref(), Some("canceled"));
        });
    });
}

/// **A run a guest scheduled is their account's once they sign in**, though
/// they had no rows to move: run as the account, and the guest's no more. One
/// the host had selected as the guest's writes nothing.
#[test]
fn a_run_a_guest_scheduled_is_run_as_the_account_they_signed_in_to() {
    on_both("", "guests_run", |s| {
        s.presses("came-with", "later", &[serde_json::json!(30)]);
        let guest = identity::guest_user("came-with");
        assert_eq!(s.runs().iter().map(|r| &r.0).collect::<Vec<_>>(), [&guest]);
        let commands = s.server.clock_commands();
        let selected = schedules::select(
            s.server.runs(),
            &commands,
            s.server.now() + 31 * 60 * 1000,
            16,
        )
        .asserted("the guest's run");
        let account = s.signs_in("came-with");
        assert_eq!(
            s.runs().iter().map(|r| &r.0).collect::<Vec<_>>(),
            [&s.user(&account)]
        );
        s.presses(&account, "stand", &["order-1", "PLACED"].map(Into::into));
        s.passes(31);
        s.server.run_scheduled(&selected[0]);
        assert!(s.stands(&account).contains("PLACED"), "run as the guest");
        assert_eq!(s.server.run_due().0, 1);
        assert!(
            s.stands(&account).contains("REMINDED @ada"),
            "{}",
            s.stands(&account)
        );
        assert_eq!(s.runs(), []);
    });
}

/// **Of a guest's run and their account's that would be one, the later
/// scheduled stays**, whichever scheduled it; and scheduled again by the
/// account it is replaced, under the key it has as theirs.
#[test]
fn of_a_guests_run_and_their_accounts_the_later_scheduled_stays() {
    on_both("", "guests_two_runs", |s| {
        let account = s.signs_in("first-visit");
        let user = s.user(&account);
        let scheduled = |session: &str, after: i64| {
            s.presses(session, "later", &[serde_json::json!(after)]);
            after
        };
        scheduled(&account, 50);
        let guests = scheduled("second-visit", 40);
        assert_eq!(s.runs().len(), 2);
        let account = s.signs_in("second-visit");
        assert_eq!(
            s.runs(),
            [(user.clone(), guests)],
            "the guest's was the later"
        );
        scheduled("third-visit", 20);
        let own = scheduled(&account, 60);
        let account = s.signs_in("third-visit");
        assert_eq!(
            s.runs(),
            [(user.clone(), own)],
            "the account's was the later"
        );
        let again = scheduled(&account, 10);
        assert_eq!(s.runs(), [(user, again)], "replaced as the account's own");
    });
}

/// **What the command that signs a guest in cancels stays cancelled**: their
/// run is their account's before the command's own schedulings are written.
#[test]
fn the_command_that_signs_a_guest_in_may_cancel_their_run() {
    on_both("unschedule remind()", "guests_join_unschedule", |s| {
        s.presses("came-with", "stand", &["order-1", "PLACED"].map(Into::into));
        s.presses("came-with", "later", &[serde_json::json!(30)]);
        assert_eq!(s.runs().len(), 1);
        let account = s.signs_in("came-with");
        assert!(s.stands(&account).contains("PLACED"), "the order moved");
        assert_eq!(s.runs(), []);
    });
}

/// **A run still to run stays over one that failed for good**, whoever
/// scheduled which, and whichever was the later: at least one is run, as
/// where a command is scheduled again.
#[test]
fn a_guests_or_their_accounts_run_still_to_run_stays_over_a_failed_one() {
    on_both("", "guests_failed_run", |s| {
        let fails = |user: &str| {
            let runs = s.server.runs().all_runs().asserted("the runs");
            let run = runs.iter().find(|r| r.user == user).expect("the run");
            let failed = Some("it failed for good");
            (s.server.runs().retry(run.id, 5, run.due_ms, failed)).asserted("failed");
        };
        let account = s.signs_in("first-visit");
        let user = s.user(&account);
        s.presses(&account, "later", &[serde_json::json!(50)]);
        s.presses("second-visit", "later", &[serde_json::json!(40)]);
        fails(&s.user("second-visit"));
        let account = s.signs_in("second-visit");
        assert_eq!(s.runs(), [(user.clone(), 50)], "the guest's had failed");
        fails(&user);
        s.presses("third-visit", "later", &[serde_json::json!(20)]);
        s.signs_in("third-visit");
        assert_eq!(s.runs(), [(user, 20)], "the account's had failed");
        assert!(s.stands(&account).contains("NO_ORDER"));
    });
}

/// **A guest who signs in at one host while another settles their payment
/// waits for it**, past what one attempt waits for a lock: the settlement
/// holds the payment, the sign-in asks for it before it writes anything, and
/// the order that moves to their account is the one it settled.
#[test]
fn a_guest_who_signs_in_at_another_host_waits_for_their_payment_to_be_settled() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "guests_beside");
    let (_dir, out) = built("");
    let s = Served::on(super::tables_pg::serve(&out, &schema));
    let other = Served::on(super::tables_pg::serve(&out, &schema));
    paying_at(&s.server, |_| {
        let begun = s.places("came-with");
        let (settling, held) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        *s.server.after_command_authority.lock().expect("hook") = Some(Box::new(move |_, _, _| {
            settling.send(()).expect("the test waits");
            let _ = released.recv_timeout(std::time::Duration::from_secs(60));
        }));
        let account = std::thread::scope(|scope| {
            // Dropped with this, so that a test that failed ends.
            let release = release;
            let paid = scope.spawn(|| pay(&begun, "4242424242424242"));
            held.recv().expect("the settlement began");
            let joining = scope.spawn(|| other.signs_in("came-with"));
            while !joining.is_finished() && !schema.waits_for_a_row() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            // From when it waits: past the five seconds a lock is waited
            // for, and the one after which the database looks for a
            // deadlock. Had the sign-in the order by then, the settlement
            // would be refused for it.
            if !joining.is_finished() {
                std::thread::sleep(std::time::Duration::from_millis(6500));
            }
            assert!(!joining.is_finished(), "signed in beside the settlement");
            let _ = release.send(());
            assert!(paid.join().expect("paid").contains("Paid."));
            (joining.join()).unwrap_or_else(|failed| std::panic::resume_unwind(failed))
        });
        let stands = other.stands(&account);
        assert!(stands.contains("PAID 1 A_GUEST"), "{stands}");
        assert_eq!(s.heard().len(), 1);
    });
}
