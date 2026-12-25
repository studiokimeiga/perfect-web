//! **A program that reads no data layer is given none of the store's**
//! (ADR-0220, amended 2026-12-24): a page over a query that computes its
//! answer, in a program that declares no table. The store's layer had served
//! it: its style in the page's head, and its cart, which the page has not,
//! read as its stream opened, so the page was told to reload for ever.
//!
//! And so was a page of any program the store's layer serves that reads no
//! cart, or shows no count of it.

use super::*;

const APP: &str = r#"module app

type Greeting = Greeting { id: Int, words: String }

query Greetings() -> List<Greeting>
    freshness   30.seconds
    consistency snapshot
    cache       shared
    concurrency one_per_key
    timeout     2.seconds
{
    [Greeting { id: 1, words: "Hello" }]
}

page Hello() {
    route "/hello"
    cache private

    let greetings = query Greetings()

    view {
        <title>Hello</title>
        <main>
            <ul>{#each greetings as g (g.id)}<li>{g.words}</li>{/each}</ul>
        </main>
    }
}
"#;

fn served_greeting() -> Served {
    let (dir, out) = super::tables::built(&[], &[("app.pw", APP)]);
    Served {
        server: Server::from_build(out.clone(), out).expect("served"),
        _dir: dir,
    }
}

fn answered(s: &Server, path: &str) -> String {
    fetched_as(s, path, Some("a"))
        .into_iter()
        .map(|(_, c)| c)
        .collect()
}

/// `path`'s document opens its stream, both ways, and is told nothing: one
/// told to reload would be for ever, as the next opens its own.
#[track_caller]
fn told_nothing(s: &Server, path: &str, shows: &str) {
    let page = answered(s, path);
    assert!(page.contains(shows), "{page}");
    let doc = latest(&s.pending.lock().expect("pending"), "a");
    for mode in ["", "&mode=stream"] {
        let told = answered(s, &format!("/stream?doc={}&since={}{mode}", doc.1, doc.1));
        assert!(told.starts_with("HTTP/1.1 200"), "{told}");
        assert!(!told.contains("reload"), "{told}");
    }
}

#[test]
fn a_page_over_no_data_opening_its_stream_is_not_told_to_reload() {
    let s = served_greeting();
    told_nothing(&s, "/hello", "-->Hello<!--");
    // Nor is one made for it: one a session would be held for no page.
    assert!(s.materializer.entry(&s.cart_key("a")).is_none());
}

/// The store's stores, read by a program with no cart.
#[test]
fn a_page_of_the_stores_data_and_no_cart_is_not_told_to_reload() {
    let (_dir, out) = super::tables::built(
        &[
            "examples/domain.pw",
            "examples/lib",
            "examples/accepted/A-038-a-loop-over-a-querys-value.pw",
        ],
        &[],
    );
    let s = Server::from_build(out.clone(), out).expect("served");
    told_nothing(&s, "/directory", "<h1>Stores</h1>");
}

/// The store, whose first page shows its cart and no count of it: told
/// nothing as it opens, and of a change to the cart after.
#[test]
fn a_store_that_shows_no_count_is_not_told_to_reload_and_hears_its_cart() {
    let s = served_from_patches_in(
        "examples",
        |app| {
            let count = "                <p aria-live=\"polite\" aria-atomic=\"true\">\
                         Items in cart: <span id=\"cart-count\">{cart.line_count}</span></p>\n";
            assert_eq!(app.matches(count).count(), 1);
            app.replace(count, "")
        },
        &[],
    );
    told_nothing(&s, "/StorePage.html", "id=\"cart-lines\"");
    let doc = latest(&s.pending.lock().expect("pending"), "a");
    s.command(ADD, "a", &add_shown("espresso", 1), false)
        .expect("added");
    let told = answered(&s, &format!("/stream?doc={}&since={}", doc.1, doc.1));
    assert!(
        told.contains("Espresso") && !told.contains("reload"),
        "{told}"
    );
    // As of the entry's version now: the browser takes one that is newer than
    // its own.
    let basis = serde_json::json!({
        "entry": s.cart_entry("a").to_string(),
        "version": s.version("a").0,
    });
    assert!(told.contains(&basis.to_string()), "{basis}: {told}");
}

/// The store's stores, on a page beside one that reads a cart: `query`'s.
fn beside_a_cart(query: &str, read: &str) -> Served {
    let app = format!(
        r#"module store.page

import Stores
import domain.{{ CartError, Store }}
import capability.{{ User, UserId }}
import context.{{ current_user }}

public query StoreList() -> List<Store> {{
    Stores.list()
}}

{query}

page Listing() {{
    route "/listing"
    cache private

    let stores = query StoreList()

    view {{
        <title>Stores</title>
        <main><ul>{{#each stores as store (store.id)}}<li>{{store.name}}</li>{{/each}}</ul></main>
    }}
}}

page Basket(id: String) {{
    route "/basket/{{id}}"
    cache private

    let cart = query {read}

    view {{
        <title>Basket</title>
        <main><ul>{{#each cart as store (store.id)}}<li>{{store.name}}</li>{{/each}}</ul></main>
    }}
}}
"#
    );
    let (dir, out) =
        super::tables::built(&["examples/domain.pw", "examples/lib"], &[("app.pw", &app)]);
    Served {
        server: Server::from_build(out.clone(), out).expect("served"),
        _dir: dir,
    }
}

/// A cart its query answers no cart for: the page that shows it is refused,
/// and the one beside it is not told to reload.
#[test]
fn a_page_beside_a_cart_that_cannot_be_read_is_not_told_to_reload() {
    let s = beside_a_cart(
        "user query Cart(reader: User<UserId>) -> Result<List<Store>, CartError>
    cache private
    key   reader
{
    Err(CartError.CartExpired)
}",
        "Cart(current_user())",
    );
    assert!(answered(&s, "/basket/1").starts_with("HTTP/1.1 503"));
    told_nothing(&s, "/listing", "<li>");
}

/// A cart read by more than whom it is: the host makes no key for it.
#[test]
fn a_page_of_a_cart_read_by_more_than_its_owner_is_not_told_to_reload() {
    let s = beside_a_cart(
        "user query Cart(id: String, reader: User<UserId>) -> List<Store>
    cache private
    key   id, reader
{
    Stores.list()
}",
        "Cart(id, current_user())",
    );
    assert!(!s.session_entry());
    told_nothing(&s, "/basket/1", "<li>");
    told_nothing(&s, "/listing", "<li>");
}

/// Whose the program's cart is, and that it has an entry, is asked of each of
/// its pages: the first of these reads none.
#[test]
fn a_cart_that_the_first_page_does_not_read_is_its_readers() {
    let s = beside_a_cart(
        "user query Cart(reader: User<UserId>) -> List<Store>
    cache private
    key   reader
{
    Stores.list()
}",
        "Cart(current_user())",
    );
    assert_eq!(s.cart_event(), "Events.UserCartChanged");
    assert_eq!(s.order_event(), "Events.UserOrderChanged");
    assert!(s.session_entry());
}

#[test]
fn a_page_over_no_data_carries_no_style_of_the_stores() {
    let page = answered(&served_greeting(), "/hello");
    assert!(page.contains("<title>Hello</title>"), "{page}");
    assert!(!page.contains("<style>"), "{page}");
}

const REMINDERS: &str = r#"module reminders

import domain.{ InteractionId }
import clock.{ minutes }

command remind(order: String) -> Result<Int, String>
    invoked_by    Clock
    idempotent_by InteractionId
{
    Ok(1)
}

command remind_later(order: String) -> Result<Int, String> !{ clock.schedule }
    requires      Anyone
    idempotent_by InteractionId
{
    schedule remind(order) after minutes(30)
    Ok(1)
}
"#;

/// **What the platform keeps for a program with no data outlives its host**,
/// where the deployment names a database: a run scheduled on one is the
/// next's to run, and an interaction sent again is answered, not made again.
#[test]
fn a_program_over_no_data_keeps_its_runs_and_interactions_in_the_database() {
    let Ok(url) = std::env::var("PW_STORE_DATABASE_URL") else {
        eprintln!("skipped: PW_STORE_DATABASE_URL is not set");
        return;
    };
    let (_dir, out) = super::tables::built(&["examples/domain.pw"], &[("reminders.pw", REMINDERS)]);
    let layer = Arc::new(crate::store_pg::StorePg::for_test(&url).expect("the database"));
    let host = || {
        Server::from_build_layers(out.clone(), out.clone(), None, Some(layer.clone()))
            .expect("served")
    };
    let runs = |s: &Server| s.runs().all_runs().expect("the runs read");
    let later = |s: &Server| {
        s.command_answer(
            "reminders.remind_later",
            "a",
            &[serde_json::json!("o-1")],
            Some("i-1"),
        )
        .expect("a well-formed request")
        .committed
    };
    let first = host();
    assert!(later(&first));
    assert_eq!(runs(&first).len(), 1);
    drop(first);
    let next = host();
    let kept = runs(&next);
    assert_eq!(kept.len(), 1, "the run outlived its host");
    assert!(later(&next));
    assert_eq!(runs(&next), kept, "the same interaction schedules no other");
    assert!(next.data.sessions().is_some() && next.data.tail().is_some());
    next.query_clock.0.advance(31 * 60 * 1000);
    assert_eq!(next.run_due().0, 1);
    assert!(runs(&next).is_empty());
}

/// The database that keeps it has the store's writes, which this program
/// imports none of: a route of the host's own is refused them too.
#[test]
fn a_program_over_no_data_is_handed_none_of_the_stores_writes() {
    let Ok(url) = std::env::var("PW_STORE_DATABASE_URL") else {
        eprintln!("skipped: PW_STORE_DATABASE_URL is not set");
        return;
    };
    let (_dir, out) = super::tables::built(&[], &[("app.pw", APP)]);
    let layer = Arc::new(crate::store_pg::StorePg::for_test(&url).expect("the database"));
    let s = Server::from_build_layers(out.clone(), out, None, Some(layer)).expect("served");
    let told = posted(
        &s,
        "/bench/stock?item=espresso&available=false",
        "a",
        "",
        "",
    );
    assert!(told.starts_with("HTTP/1.1 409"), "{told}");
    assert!(
        told.contains("the data layer has no `store:host/menus#stock`"),
        "{told}"
    );
}
