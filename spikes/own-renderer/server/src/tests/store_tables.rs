//! **The store over tables it declares** (ADR-0457): what is its own of them, in memory
//! and on PostgreSQL alike. Its pages, and all that they show, are the store's browser
//! specs' to witness (`playwright.tables.config.mjs`).
use super::operators::Asked;
use super::tables::Asserted;
use super::*;
use serde_json::json;

const SOURCES: [&str; 4] = [
    "examples/domain.pw",
    "examples/lib/Events.pw",
    "examples/store",
    "examples/store-tables",
];

fn first_rows() -> Vec<serde_json::Value> {
    let rows = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../examples/store-tables/first-rows.json");
    let read = std::fs::read(rows).asserted("its first rows");
    serde_json::from_slice(&read).asserted("a list of rows")
}

/// The store as `store-tables.sh` builds it, beginning with `rows`.
fn on_each(schema: &str, rows: Vec<serde_json::Value>, witness: impl Fn(&Arc<Server>)) {
    let (dir, out) = super::tables::built(&SOURCES, &[]);
    let at = dir.path().join("rows.json");
    std::fs::write(&at, json!(rows).to_string()).asserted("written");
    let first = crate::first_rows::FirstRows::at(&at).asserted("its first rows");
    let served = |database: Option<&crate::tables_pg::Database>| {
        let tables = crate::first_rows::layer(&out, database, Some(&first)).asserted("a layer");
        let server = Server::from_build_served(out.clone(), out.clone(), None, None, tables);
        Arc::new(server.asserted("served"))
    };
    witness(&served(None));
    if let Some(url) = super::tables_pg::database() {
        let schema = super::tables_pg::Schema::new(&url, schema);
        witness(&served(Some(&schema.database())));
    }
}

/// `session` asks for `command`: whether it committed, and what it answered.
fn does(s: &Server, session: &str, command: &str, of: &[serde_json::Value]) -> (bool, String) {
    static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let asked = ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let command = format!("store.{command}");
    match s.command_answer(&command, session, of, Some(&format!("i-{asked}"))) {
        Ok(answered) => (answered.committed, format!("{answered:?}")),
        Err(why) => (false, why),
    }
}

fn did(s: &Server, session: &str, command: &str, of: &[serde_json::Value]) {
    let (committed, said) = does(s, session, command, of);
    assert!(committed, "{command}: {said}");
}

/// The page at `path`, as `session` is shown it.
fn shown(s: &Server, session: &str, path: &str) -> String {
    let answer: String = fetched_as(s, path, Some(session))
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    visible(&answer)
}

fn has(s: &Server, session: &str, path: &str, says: &[&str]) {
    let text = shown(s, session, path);
    for one in says {
        assert!(text.contains(one), "{path} says {one:?}: {text}");
    }
}

fn row<'a>(
    rows: &'a [serde_json::Value],
    table: &str,
    key: &str,
    is: &str,
) -> &'a serde_json::Value {
    let found = rows
        .iter()
        .find(|r| r["into"] == table && r["row"][key] == is)
        .map(|r| &r["row"]);
    assert!(found.is_some(), "{table} {is}");
    found.unwrap_or(&serde_json::Value::Null)
}

/// `dish` as the page of its store hands it to `add_to_cart`, `quantity` times.
fn adds(s: &Server, session: &str, dish: &str, quantity: i64) {
    let rows = first_rows();
    let d = row(&rows, "Dishes", "id", dish);
    let item = json!({
        "id": dish, "store_id": d["store"], "name": d["name"], "price": d["price"],
        "available": true, "description": d["description"],
        "category": { "id": d["category"], "name": d["category_name"] },
    });
    did(s, session, "page.add_to_cart", &[item, json!(quantity)]);
}

fn orders(s: &Server, session: &str, total: i64) -> (bool, String) {
    does(s, session, "page.place_order", &[json!(total)])
}

/// `dish` ordered of its store, once, at `total`.
fn ordered(s: &Server, session: &str, dish: &str, total: i64) {
    adds(s, session, dish, 1);
    let (committed, said) = orders(s, session, total);
    assert!(committed, "{said}");
}

fn user(s: &Server, session: &str) -> String {
    s.identity.principals().user_of(session)
}

/// A name for an asking, which no other has.
fn a_name() -> String {
    static NAMED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let named = NAMED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("named-{named}")
}

/// What the desk answers `command`: nothing where it committed, or why it did not.
fn desk_says(desk: &Asked, command: &str, of: serde_json::Value) -> serde_json::Value {
    let said = desk.ask(&format!("store.desk.{command}"), of, &a_name());
    if said["committed"] == true {
        return serde_json::Value::Null;
    }
    assert_eq!(said["answer"]["$case"], "err", "{command}: {said}");
    said["answer"]["value"].clone()
}

/// What the desk answers where it is to move `order` of who has `session`.
fn moves(desk: &Asked, s: &Server, session: &str, order: &str, to: &str) -> serde_json::Value {
    let of = json!([user(s, session), order, {"$case": to}]);
    desk_says(desk, "move_order", of)
}

/// A refusal that says no more than its name.
fn no(why: &str) -> serde_json::Value {
    json!({ "$case": why })
}

const MOVED: serde_json::Value = serde_json::Value::Null;

/// The references of a reader's orders, the latest first, as the desk is told them: by
/// asking after one that there is not.
fn references(desk: &Asked, s: &Server, session: &str) -> Vec<String> {
    let said = moves(desk, s, session, "none-such", "delivered");
    assert_eq!(said["$case"], "no-such-order", "{said}");
    let each = said["value"].as_array().into_iter().flatten();
    each.filter_map(|r| r.as_str().map(str::to_string))
        .collect()
}

/// The payments that no order awaited, as the desk is told them: by asking after one that
/// there is not. Each with the reference it was begun for.
fn strays(desk: &Asked) -> Vec<(String, String)> {
    let said = desk_says(desk, "payment_returned", json!(["none-such"]));
    assert_eq!(said["$case"], "no-such-payment", "{said}");
    let each = said["value"].as_array().into_iter().flatten();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    each.map(|p| (text(&p["payment"]), text(&p["order"])))
        .collect()
}

/// The page that the reader's order is paid on, which their order's page frames.
fn payment_page(s: &Server, session: &str) -> String {
    let whole: String = fetched_as(s, "/order", Some(session))
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    let page = whole.split("<iframe").nth(1).unwrap_or_default();
    let page = page.split("src=\"").nth(1).unwrap_or_default();
    let page = page.split('"').next().unwrap_or_default();
    assert!(page.starts_with("http"), "{whole}");
    page.to_string()
}

fn pays(s: &Server, session: &str) {
    let paid = super::store_payments::pay(&payment_page(s, session), "4242424242424242");
    assert!(paid.contains("Paid."), "{paid}");
}

/// What the provider says of `payment`, begun by who has `session` for `order`.
fn settled(
    s: &Server,
    session: &str,
    payment: &str,
    order: &str,
    status: &str,
) -> crate::payments::Settled {
    crate::payments::Settled {
        intent: payment.into(),
        order: order.into(),
        owner: user(s, session),
        status: status.into(),
        amount: 1,
    }
}

/// A command that the clock runs, run now for `session`'s reader: whether it committed,
/// and what it answered.
fn clock_runs(s: &Server, session: &str, command: &str, order: &str) -> (bool, String) {
    let principals = s.identity.principals();
    let name = a_name();
    let behalf = principals.on_behalf("clock", &format!("test-{name}"), &user(s, session));
    let command = format!("store.page.{command}");
    let of = [json!(order)];
    match s.command_platform_answer(&command, behalf.session(), &of, Some(&name)) {
        Ok(answered) => (answered.committed, format!("{answered:?}")),
        Err(why) => (false, why),
    }
}

/// The commands that wait for their time, and when that is.
fn waiting(s: &Server) -> Vec<(String, i64)> {
    let runs = s.runs().all_runs().asserted("the runs");
    runs.into_iter().map(|r| (r.command, r.due_ms)).collect()
}

/// The host's clock set on by `ms`.
fn later(s: &Server, ms: i64) {
    let ms = u64::try_from(ms).asserted("forward");
    s.query_clock.0.leap(ms);
}

/// A minute of the store's fees on `subtotal` cents, as its rows have them.
fn total_of(subtotal: i64) -> i64 {
    let of = |rate: i64, n: i64| (n * rate + 500_000) / 1_000_000;
    let small = if subtotal < 1000 { 250 } else { 0 };
    subtotal + 299 + of(150_000, subtotal).clamp(300, 1200) + small + of(86_250, subtotal)
}

/// **Two hosts of one deployment**, on one PostgreSQL database; nothing where none is named.
fn on_two_hosts(schema: &str, witness: impl Fn(&Arc<Server>, &Arc<Server>)) {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (dir, out) = super::tables::built(&SOURCES, &[]);
    let at = dir.path().join("rows.json");
    std::fs::write(&at, json!(first_rows()).to_string()).asserted("written");
    let first = crate::first_rows::FirstRows::at(&at).asserted("its first rows");
    let schema = super::tables_pg::Schema::new(&url, schema);
    let database = schema.database();
    let served = || {
        let tables = crate::first_rows::layer(&out, Some(&database), Some(&first));
        let tables = tables.asserted("a layer");
        let server = Server::from_build_served(out.clone(), out.clone(), None, None, tables);
        let server = server.asserted("served");
        server.identity.use_provider(
            Arc::new(super::sign_in::TestProvider::default()),
            super::sign_in::REDIRECT,
        );
        Arc::new(server)
    };
    witness(&served(), &served());
}

/// `who` signed in twice, at each host once: the two sessions' names. They are apart, as a
/// session's own commands wait for one another, whichever host each is at.
fn signed_in_at_each(a: &Server, b: &Server, who: &str) -> (String, String) {
    let (at_a, at_b) = (format!("{who}-phone"), format!("{who}-laptop"));
    a.identity.signed_in_for_test(&at_a, who, who);
    b.identity.signed_in_for_test(&at_b, who, who);
    (at_a, at_b)
}

/// `one` and `other` begun at one moment, and what each came to.
fn at_once<T: Send>(one: impl FnOnce() -> T + Send, other: impl FnOnce() -> T + Send) -> (T, T) {
    let ready = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            ready.wait();
            one()
        });
        let second = scope.spawn(|| {
            ready.wait();
            other()
        });
        (
            first.join().expect("the first"),
            second.join().expect("the second"),
        )
    })
}

/// **How far each place is of each store is what the hand-written layer reckons**
/// (`places.rs`): the two stores deliver to the same places, in the same minutes.
#[test]
fn the_places_are_as_far_as_they_were() {
    let rows = first_rows();
    let far: Vec<_> = rows.iter().filter(|r| r["into"] == "Distances").collect();
    assert_eq!(far.len(), 22);
    for store in ["47", "48"] {
        let zone = &crate::store::zone_of(store);
        let radius = &row(&rows, "Shops", "id", store)["radius"];
        let radius = radius.as_i64().unwrap_or_default();
        for d in far.iter().filter(|d| d["row"]["store"] == store) {
            let id = d["row"]["place"].as_str().unwrap_or_default();
            let place = crate::places::place(id);
            assert!(place.is_some(), "{id}");
            let metres = d["row"]["metres"].as_i64().unwrap_or_default();
            if let Some(place) = place {
                assert_eq!(
                    metres <= radius,
                    crate::places::delivers_to(zone, place),
                    "{id}"
                );
                let minutes = (metres * 4).div_euclid(1000) + i64::from(metres * 4 % 1000 > 0);
                assert_eq!(
                    minutes.max(1),
                    crate::places::travel_minutes(zone, place),
                    "{id}"
                );
            }
        }
    }
}

/// **A cart is its reader's**, and is an order's once: it is empty after, and no other
/// reader is shown either.
#[test]
fn an_order_takes_its_readers_cart() {
    on_each("storeorder", first_rows(), |s| {
        adds(s, "a", "espresso", 2);
        adds(s, "a", "espresso", 1);
        adds(s, "b", "cortado", 1);
        has(s, "a", "/cart", &["Espresso", "$10.50"]);
        has(s, "b", "/cart", &["Cortado", "$4.25"]);
        assert!(!shown(s, "b", "/cart").contains("Espresso"));

        let (committed, said) = orders(s, "a", 1);
        assert!(!committed && said.contains("total-changed"), "{said}");
        let (committed, said) = orders(s, "a", total_of(1050));
        assert!(committed, "{said}");
        has(s, "a", "/order", &["Placed: the store has your order."]);
        has(s, "a", "/cart", &["Your cart is empty."]);
        has(s, "b", "/order", &["You have no order yet."]);
        has(s, "b", "/cart", &["Cortado"]);
        let (committed, said) = orders(s, "a", 0);
        assert!(!committed && said.contains("nothing-to-order"), "{said}");
    });
}

/// **A press's answer names the version of the cart that includes it.** Its page keeps
/// what it showed at the press until that comes: with none named, the line went and came
/// back, and took the focus of whoever was on it.
#[test]
fn a_press_is_answered_with_the_cart_that_holds_it() {
    on_each("storecart", first_rows(), |s| {
        let page =
            s.serve_document_settled("a", "store.page.StorePage~ui", &store_params("47"), &[]);
        let (_, _, entries, _) = page.expect("served");
        let held = &entries["cart"];
        assert!(
            held["entry"].is_string(),
            "its page holds its cart: {entries}"
        );
        let before = held["version"].as_u64();
        adds(s, "a", "espresso", 1);
        let basis = s.committed_basis("a");
        let named = basis.as_array().into_iter().flatten();
        let mut its = named.filter(|b| b["entry"] == held["entry"]);
        let version = its.next().and_then(|b| b["version"].as_u64());
        assert!(version > before, "{basis}, and the page held {before:?}");
    });
}

/// **A code is used once**, and what was chosen at checkout goes with its order.
#[test]
fn a_code_is_used_once() {
    on_each("storecode", first_rows(), |s| {
        let applies = |who: &str| does(s, who, "page.apply_promo", &[json!(" WELCOME10 ")]);
        adds(s, "a", "cold-brew", 4);
        let (applied, said) = applies("a");
        assert!(applied, "{said}");
        did(s, "a", "page.choose_tip", &[json!({"$case": "twenty"})]);
        has(s, "a", "/cart", &["WELCOME10", "$1.90", "$3.80"]);
        // Who runs the store's site pays for the code, so all of it is taxed.
        let (committed, said) = orders(s, "a", total_of(1900) - 190 + 380);
        assert!(committed, "{said}");

        adds(s, "a", "cold-brew", 4);
        let text = shown(s, "a", "/cart");
        assert!(
            !text.contains("WELCOME10") && !text.contains("$3.80"),
            "{text}"
        );
        let (applied, said) = applies("a");
        assert!(!applied && said.contains("already-used"), "{said}");
        // Another reader's is theirs.
        adds(s, "b", "cold-brew", 4);
        let (applied, said) = applies("b");
        assert!(applied, "{said}");
    });
}

/// **A store is rated by who was brought its order, once**: not before it is delivered,
/// not another store, and not by anyone else.
#[test]
fn a_delivered_order_is_rated_once() {
    on_each("storerate", first_rows(), |s| {
        let desk = Asked::of(s);
        let rate = |who: &str, store: &str, stars: i64| {
            does(
                s,
                who,
                "rate.rate_order",
                &[json!(store), json!(stars), json!("Warm.")],
            )
        };
        // Refused before the command runs, by what the store says of who may.
        let refused = |who: &str, store: &str, why: &str| {
            let (committed, said) = rate(who, store, 5);
            assert!(!committed && said.contains("MayRate"), "{why}: {said}");
        };
        ordered(s, "a", "espresso", total_of(350));
        refused("a", "47", "before it is delivered");
        let order = references(&desk, s, "a").remove(0);
        for to in ["preparing", "on-the-way", "delivered"] {
            assert_eq!(moves(&desk, s, "a", &order, to), MOVED, "{to}");
        }
        has(s, "a", "/order", &["Delivered."]);
        // These come with more than a word for how it stands.
        for to in ["awaiting", "scheduled", "canceled"] {
            let to_it = json!([user(s, "a"), order, {"$case": to}]);
            assert!(!desk.came_to("store.desk.move_order", to_it, to).0, "{to}");
        }
        has(s, "a", "/order", &["Delivered."]);
        refused("a", "48", "a store it was not of");
        refused("b", "47", "whose order it is not");
        assert!(rate("a", "47", 4).0);
        refused("a", "47", "twice");
        has(s, "b", "/stores/47", &["Warm.", "1 rating"]);
    });
}

/// **The desk moves the order it names, and forward alone**: with one on its way and
/// another placed since, `delivered` is the first one's. The reader is shown their latest.
#[test]
fn the_desk_moves_the_order_it_names() {
    on_each("storemoves", first_rows(), |s| {
        let desk = Asked::of(s);
        assert!(references(&desk, s, "a").is_empty(), "who has no order");
        ordered(s, "a", "espresso", total_of(350));
        let first = references(&desk, s, "a").remove(0);
        assert_eq!(moves(&desk, s, "a", &first, "on-the-way"), MOVED);
        has(s, "a", "/order", &["On its way to you."]);
        ordered(s, "a", "cortado", total_of(425));
        let both = references(&desk, s, "a");
        assert_eq!(both.len(), 2);
        assert_eq!(both[1], first, "the latest is named first");

        assert_eq!(moves(&desk, s, "a", &first, "delivered"), MOVED);
        has(s, "a", "/order", &["Placed: the store has your order."]);
        for to in ["preparing", "on-the-way", "delivered"] {
            let again = moves(&desk, s, "a", &first, to);
            assert_eq!(again, no("not-forward"), "{to}");
        }
        assert_eq!(moves(&desk, s, "a", &both[0], "preparing"), MOVED);
        has(s, "a", "/order", &["Preparing"]);

        // Another reader's is none of theirs.
        ordered(s, "b", "espresso", total_of(350));
        let theirs = moves(&desk, s, "b", &both[0], "delivered");
        assert_eq!(theirs["$case"], "no-such-order", "{theirs}");
        has(s, "a", "/order", &["Preparing"]);
        has(s, "b", "/order", &["Placed: the store has your order."]);
    });
}

/// **What the store's people change is what its pages show**, and what they name that
/// is not there, or is another store's, is refused.
#[test]
fn the_desk_keeps_the_menu_and_the_hours() {
    on_each("storedesk", first_rows(), |s| {
        let desk = Asked::of(s);
        let ask = |command: &str, of: serde_json::Value| {
            let name = format!("{command}-{of}").replace(|c: char| !c.is_ascii_alphanumeric(), "-");
            desk.came_to(&format!("store.desk.{command}"), of, &name).0
        };
        let menu = |says: &[&str]| {
            let text = shown(s, "a", "/stores/47");
            let at: Vec<_> = says.iter().map(|one| text.find(one)).collect();
            assert!(
                at.iter().all(Option::is_some) && at.is_sorted(),
                "{says:?}: {text}"
            );
        };
        menu(&["Espresso", "Cortado", "Cold Brew"]);
        assert!(ask(
            "list_dish",
            json!(["47", "flat-white", "Flat White", 400, "espresso"])
        ));
        menu(&["Espresso", "Flat White", "$4.00", "Cortado", "Cold Brew"]);
        assert!(!ask(
            "list_dish",
            json!(["47", "flat-white", "Again", 1, "espresso"])
        ));
        assert!(!ask(
            "list_dish",
            json!(["48", "mocha", "Mocha", 1, "espresso"])
        ));
        let owed = json!(["47", "owed", "Owed", -1, "espresso"]);
        assert_eq!(desk_says(&desk, "list_dish", owed), no("negative-price"));
        assert!(!shown(s, "a", "/stores/47").contains("Owed"));
        let free = json!(["47", "water", "Water", 0, "cold-brew"]);
        assert!(
            desk_says(&desk, "list_dish", free).is_null(),
            "nothing is a price"
        );
        menu(&["Cold Brew", "Water", "$0.00"]);
        assert!(ask(
            "rename_dish",
            json!(["47", "flat-white", "Flatter White"])
        ));
        menu(&["Espresso", "Flatter White", "Cortado"]);
        assert!(ask("stock", json!(["47", "cortado", false])));
        menu(&["Cortado", "Sold out"]);
        assert!(!ask("stock", json!(["48", "cortado", true])));
        assert!(!ask("stock", json!(["47", "tea", true])));
        assert!(!ask("rename_dish", json!(["48", "cortado", "Theirs"])));
        assert!(!ask("unlist_dish", json!(["48", "cortado"])));
        menu(&["Cortado", "Sold out"]);
        assert!(ask("unlist_dish", json!(["47", "flat-white"])));
        assert!(!shown(s, "a", "/stores/47").contains("White"));

        assert!(ask("keep_hours", json!(["47", 0, 0])));
        assert!(!ask("keep_hours", json!(["47", 0, 1441])));
        assert!(!ask("keep_hours", json!(["49", 0, 0])));
    });
}

/// **An order's address is one its stores deliver to**, and an address is its reader's.
#[test]
fn a_store_delivers_as_far_as_it_says() {
    on_each("storereach", first_rows(), |s| {
        let at = |place: &str| did(s, "a", "page.add_address", &[json!("Home"), json!(place)]);
        adds(s, "a", "drip", 1);
        at("the-castro");
        has(s, "a", "/stores/47/address", &["Home"]);
        assert!(!shown(s, "b", "/stores/47/address").contains("Home"));
        // Within four kilometres of store 47, and not two of store 48.
        let (committed, said) = orders(s, "a", total_of(300));
        assert!(!committed && said.contains("no-coverage"), "{said}");
        at("ferry-building");
        let (committed, said) = orders(s, "a", total_of(300));
        assert!(committed, "{said}");
    });
}

/// **A search finds by name, then by what it is, then by what is said of it**, and one
/// that says nothing, or too much, is told so.
#[test]
fn a_search_finds_the_nearest_name_first() {
    let mut rows = first_rows();
    for r in &mut rows {
        if r["row"]["id"] == "matcha" {
            r["row"]["description"] = json!("Not a cortado.");
            r["row"]["said"] = json!("not a cortado.");
        }
    }
    on_each("storesearch", rows, |s| {
        let order = |asked: &str, says: &[&str]| {
            let text = shown(s, "a", &format!("/search?q={asked}"));
            let at: Vec<_> = says.iter().map(|one| text.find(one)).collect();
            assert!(
                at.iter().all(Option::is_some) && at.is_sorted(),
                "{asked}: {text}"
            );
        };
        // 47 has a dish of that name; 48 one that is said of.
        order(
            "CORTADO",
            &[
                "2 stores match",
                "Blue Bottle",
                "Cortado",
                "Harbor Coffee",
                "Matcha",
            ],
        );
        // By its name before by its cuisine.
        order("coffee", &["Harbor Coffee", "Blue Bottle"]);
        order(
            "caf%C3%89%E2%80%89bakery",
            &["1 store matches", "Harbor Coffee"],
        );
        // By a word that is written with a capital in what is said, and nowhere else.
        order("steeped", &["1 store matches", "Blue Bottle", "Cold Brew"]);
        order("tofu", &["No stores or dishes match"]);
        order(&"x".repeat(100), &["No stores or dishes match"]);
        // Said before it is read: five thousand would not fit in one call.
        for long in [101, 5000] {
            order(&"x".repeat(long), &["That search is too long"]);
        }
        // A word that another has says no more, and the seventh is not asked.
        order("cortado%20cort%20co", &["2 stores match"]);
        // Nor does it take the place of one that does.
        order(
            "cortado%20cort%20co%20orta%20rta%20ta%20zz",
            &["No stores or dishes match"],
        );
        order("c%20o%20r%20t%20a%20d%20zz", &["2 stores match"]);
        order("c%20o%20r%20t%20a%20zz", &["No stores or dishes match"]);
    });
}

/// What the dishes of the fullest store say last, and before it.
const SAID_LAST: &str = "double shots, roasted twice, poured slowly";
const SAID_FIRST: &str = "Freshly made. ";

/// The same, as long, in letters that are no ASCII: the script, what a dish is called, and
/// what is said of it first and last.
const OTHER_SCRIPTS: [[&str; 4]; 4] = [
    [
        "Cyrillic",
        "Эспрессо",
        "Готовим сами. ",
        "двойная порция, обжарена дважды, налита медленно",
    ],
    [
        "Greek",
        "Εσπρέσο",
        "Το φτιάχνουμε. ",
        "διπλή δόση, καβουρδισμένος δυο φορές, σερβίρεται αργά",
    ],
    [
        "Vietnamese",
        "Cà phê",
        "Được pha ở đây. ",
        "hai phần đậm đặc, được rang hai lần, rót thật chậm",
    ],
    [
        "Japanese",
        "エスプレッソ",
        "毎朝お店でいれています。",
        "二杯分の濃さ, 豆を二度に分けて 深煎りにして, 時間をかけて ゆっくりと 丁寧に注ぎます。香りもお楽しみください。毎日お待ちしております。ぜひどうぞお越しください。",
    ],
];

/// As a program puts a text in lower case: each letter by itself (ADR-0056).
fn in_lower_case(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// **What is said of a dish is kept in lower case too**, which is what a search reads: one
/// whose row says something else is not found by its own words.
#[test]
fn what_is_said_of_a_dish_is_kept_in_lower_case() {
    let rows = first_rows();
    let dishes: Vec<_> = rows.iter().filter(|r| r["into"] == "Dishes").collect();
    assert!(!dishes.is_empty());
    for dish in dishes {
        let [description, said] = ["description", "said"].map(|of| &dish["row"][of]);
        let lower = in_lower_case(description.as_str().unwrap_or_default());
        assert_eq!(said.as_str(), Some(&*lower), "{}", dish["row"]["id"]);
    }
}

/// As many stores and dishes as the tables take: 199 of the stores have a dish that says
/// `first` twenty times over, and then `last`.
fn the_most(first: &str, last: &str) -> Vec<serde_json::Value> {
    let mut rows = first_rows();
    let shop = row(&rows, "Shops", "id", "47").clone();
    let dish = row(&rows, "Dishes", "id", "espresso").clone();
    for n in 0..198 {
        let id = format!("s{n}");
        let mut more = shop.clone();
        more["id"] = json!(id);
        more["at"] = json!(n + 3);
        rows.push(json!({ "into": "Shops", "row": more }));
        for weekday in 1..8 {
            rows.push(json!({ "into": "OpenPeriods", "row": { "store": id, "weekday": weekday, "opens": 0, "closes": 0 } }));
        }
    }
    for n in 0..244 {
        let mut more = dish.clone();
        more["id"] = json!(format!("d{n}"));
        more["at"] = json!(n + 7);
        let said = format!("{}{last}", first.repeat(20));
        more["said"] = json!(in_lower_case(&said));
        more["description"] = json!(said);
        // One for each other store, and the rest one store's.
        more["store"] = if n < 198 {
            json!(format!("s{n}"))
        } else {
            json!("47")
        };
        rows.push(json!({ "into": "Dishes", "row": more }));
    }
    rows
}

/// A search for six words, each the last thing said, and for more that are not looked for:
/// as much as one may ask.
fn the_most_asked(last: &str) -> String {
    let most = format!("{} {}", last.replace(',', ""), "q w y j k v");
    assert!(most.chars().count() <= 100);
    let each = most.bytes().map(|b| format!("%{b:02X}"));
    format!("/search?q={}", each.collect::<String>())
}

/// **As many stores and dishes as the tables take are still listed and searched**, and a
/// reader's hundredth order is as good as their first.
#[test]
fn the_most_the_store_holds_is_shown() {
    on_each("storemost", the_most(SAID_FIRST, SAID_LAST), |s| {
        has(
            s,
            "a",
            "/",
            &["Blue Bottle", "Harbor Coffee", "Open 24 hours"],
        );
        has(
            s,
            "a",
            "/search?q=double%20shot",
            &["199 stores match", "Espresso"],
        );
        let most = the_most_asked(SAID_LAST);
        has(s, "a", &most, &["199 stores match", "Espresso"]);
        has(s, "a", "/stores/47", &["Espresso", "Cortado"]);
        for _ in 0..100 {
            ordered(s, "b", "espresso", total_of(350));
        }
        has(s, "b", "/order", &["Placed: the store has your order."]);
    });
}

/// **A full menu in another script is searched too**, with as many letters said of each
/// dish: letters of two bytes and of three, whose first byte nearly every one shares.
#[test]
fn a_full_menu_in_another_script_is_searched() {
    let ascii = SAID_FIRST.chars().count() * 20 + SAID_LAST.chars().count();
    for [script, name, first, last] in OTHER_SCRIPTS {
        let mut rows = the_most(first, last);
        let said = &rows[rows.len() - 1]["row"]["description"];
        let letters = said.as_str().unwrap_or_default().chars().count();
        assert!(letters >= ascii, "{script}: {letters}, and {ascii}");
        for r in rows.iter_mut().filter(|r| r["into"] == "Dishes") {
            if r["row"]["name"] == "Espresso" {
                r["row"]["name"] = json!(name);
            }
        }
        on_each("storescript", rows, |s| {
            let six: Vec<&str> = last.split(' ').take(6).collect();
            let most = the_most_asked(&six.join(" "));
            has(s, "a", &most, &["199 stores match", name]);
        });
    }
}

/// **The worst search there is of the most dishes is answered, with a fifth of its
/// instructions to spare** (ADR-0457): the worst that was found. What is said of each dish
/// has all but the middle letter of each of six words at every place, and the words
/// themselves only at its end. A quarter more is said than the 330 letters that the bound is
/// for, so that what is answered here is, of those, answered with a fifth to spare.
#[test]
fn the_worst_search_of_a_full_menu_is_answered() {
    const LETTERS: usize = 330 * 5 / 4;
    for (letter, others) in [
        ("a", "bcdefg"),
        ("ж", "абвгде"),
        ("人", "入以介从仕今"),
        ("𐐨", "𐐩𐐪𐐫𐐬𐐭𐐮"),
    ] {
        let words = |beside: usize| -> String {
            let beside = letter.repeat(beside);
            let each = others
                .chars()
                .map(|other| format!("{beside}{other}{beside}"));
            each.collect::<Vec<_>>().join(" ")
        };
        for last in [words(1), words(2)] {
            let mut rows = the_most("", "");
            let said = format!(
                "{} {last}",
                letter.repeat(LETTERS - last.chars().count() - 1)
            );
            assert_eq!(said.chars().count(), LETTERS);
            for r in rows.iter_mut().filter(|r| r["into"] == "Dishes") {
                r["row"]["description"] = json!(said);
                r["row"]["said"] = json!(said);
            }
            on_each("storeworst", rows, |s| {
                let each = last.bytes().map(|b| format!("%{b:02X}"));
                let search = format!("/search?q={}", each.collect::<String>());
                has(s, "a", &search, &["200 stores match", "Espresso"]);
            });
        }
    }
}

/// **An order is settled by the payment it awaits, and by no other**: neither one given up
/// nor one paid, though it was begun for the same reference. The provider may hold one,
/// begun for a press that kept nothing, or whose answer was lost. One that is paid is kept
/// for the store's people, until they say that they gave it back.
#[test]
fn an_order_is_settled_by_the_payment_it_awaits() {
    on_each("storepays", first_rows(), |s| {
        super::store_payments::paying_at(s, |origin| {
            let desk = Asked::of(s);
            let hears = |payment: &str, order: &str, status: &str| {
                let said = settled(s, "a", payment, order, status);
                s.settle_payment(&said).asserted("heard");
            };
            let order = format!("o-{}-1", user(s, "a"));
            // Paid before there is an order at all: its press kept nothing.
            hears("pi_early", &order, "succeeded");
            has(s, "a", "/order", &["You have no order yet."]);

            ordered(s, "a", "espresso", total_of(350));
            assert_eq!(
                references(&desk, s, "a"),
                std::slice::from_ref(&order),
                "the same reference"
            );
            has(s, "a", "/order", &["Awaiting your payment"]);
            assert_eq!(
                moves(&desk, s, "a", &order, "preparing"),
                no("awaits-its-payment")
            );
            adds(s, "a", "cortado", 1);
            let (again, said) = orders(s, "a", total_of(425));
            assert!(!again && said.contains("awaiting-payment"), "{said}");

            assert_eq!(waiting(s).len(), 1);
            hears("pi_given_up", &order, "canceled");
            hears("pi_paid", &order, "succeeded");
            assert_eq!(waiting(s).len(), 1, "it is still swept");
            has(s, "a", "/order", &["Awaiting your payment"]);
            has(s, "a", "/cart", &["Cortado"]);
            let kept = ["pi_early", "pi_paid"].map(|p| (p.to_string(), order.clone()));
            assert_eq!(strays(&desk), kept);

            pays(s, "a");
            has(s, "a", "/order", &["Placed: the store has your order."]);
            assert!(waiting(s).is_empty());
            // The one that paid for it, told once more and not by the same name, as after
            // its record was let go, is not one that no order awaited.
            let its = origin.last_intent().unwrap_or_default();
            let principals = s.identity.principals();
            let behalf = principals.on_payers_behalf(&its, &user(s, "a"));
            let told = json!({ "payment": its, "order": order, "status": {"$case": "succeeded"} });
            let command = "store.page.settle_payment";
            let told = s.command_platform_answer(command, behalf.session(), &[told], Some("again"));
            assert!(told.asserted("heard").committed);
            assert_eq!(strays(&desk), kept);

            assert!(desk_says(&desk, "payment_returned", json!(["pi_paid"])).is_null());
            assert_eq!(strays(&desk), kept[..1]);
        });
    });
}

/// **A payment that is paid, and that the store has no room to keep, is named in the log**
/// (ADR-0457): the provider is answered so that it says so again, and says it to no one
/// else. Once the store's people have given one back, it is kept.
#[test]
fn a_stray_payment_that_is_not_kept_is_logged() {
    let mut rows = first_rows();
    for n in 0..1000 {
        let row = json!({ "payment": format!("pi_{n:04}"), "order": "o-1-1" });
        rows.push(json!({ "into": "StrayPayments", "row": row }));
    }
    static HEARD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    on_each("storefull", rows, |s| {
        let desk = Asked::of(s);
        let of = HEARD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let payment = format!("pi_one_more_{of}");
        let hears = |status: &str| s.settle_payment(&settled(s, "a", &payment, "o-1-1", status));
        let logged = || -> Vec<String> {
            let lines = crate::production::logged();
            let its = lines.iter().filter(|line| line.contains(&payment));
            its.cloned().collect()
        };
        // One that is not paid is no one's to give back.
        hears("processing").asserted("heard");
        assert!(logged().is_empty());
        assert!(hears("succeeded").is_err(), "it is said again");
        let said = format!(
            "the payment {payment} is paid, and nothing is known to be kept of it: \
             its provider is to say so again"
        );
        assert_eq!(logged(), [said]);
        assert!(desk_says(&desk, "payment_returned", json!(["pi_0000"])).is_null());
        hears("succeeded").asserted("kept");
        assert!(strays(&desk).iter().any(|(kept, _)| *kept == payment));
        assert_eq!(logged().len(), 1);
    });
}

/// **An order taken back gives back its lines and its code**: beside what the cart holds by
/// then, and to be used again. What the provider says of the payment is held back, which
/// would take the order back too.
#[test]
fn an_order_taken_back_gives_back_its_cart_and_its_code() {
    on_each("storeback", first_rows(), |s| {
        super::store_payments::paying_at(s, |origin| {
            let desk = Asked::of(s);
            let applies = || does(s, "a", "page.apply_promo", &[json!("WELCOME10")]);
            adds(s, "a", "cold-brew", 4);
            assert!(applies().0);
            let (committed, said) = orders(s, "a", total_of(1900) - 190);
            assert!(committed, "{said}");
            adds(s, "a", "cold-brew", 1);
            adds(s, "a", "cortado", 1);
            origin.hold();
            did(s, "a", "page.cancel_order", &[]);
            has(
                s,
                "a",
                "/order",
                &["Canceled: its items are back in your cart."],
            );
            // Five at $4.75, and one at $4.25.
            has(s, "a", "/cart", &["Cold Brew", "Cortado", "$28.00"]);
            assert!(waiting(s).is_empty(), "it is swept no more");
            let (applied, said) = applies();
            assert!(applied, "{said}");
            let order = references(&desk, s, "a").remove(0);
            assert_eq!(moves(&desk, s, "a", &order, "preparing"), no("taken-back"));
            let (again, said) = does(s, "a", "page.cancel_order", &[]);
            assert!(!again && said.contains("not-awaiting-payment"), "{said}");
        });
    });
}

const MINUTE: i64 = 60_000;

/// **An order that no one pays is taken back thirty minutes on**, by a step that names it:
/// one that names another order takes nothing back.
#[test]
fn an_order_no_one_pays_is_taken_back() {
    on_each("storesweep", first_rows(), |s| {
        super::store_payments::paying_at(s, |origin| {
            let desk = Asked::of(s);
            origin.hold();
            ordered(s, "a", "espresso", total_of(350));
            let swept = |s: &Server| waiting(s).into_iter().map(|(command, _)| command);
            assert!(swept(s).eq(["store.page.expire_order".to_string()]));
            later(s, 29 * MINUTE);
            assert_eq!(s.run_due().0, 0, "a minute before");
            has(s, "a", "/order", &["Awaiting your payment"]);
            later(s, MINUTE);
            assert_eq!(s.run_due().0, 1, "at thirty minutes");
            has(
                s,
                "a",
                "/order",
                &["Canceled: its items are back in your cart."],
            );
            has(s, "a", "/cart", &["Espresso", "$3.50"]);
            assert!(waiting(s).is_empty());

            // Ordered again: the first one's step, were it run now, is not this one's.
            let first = references(&desk, s, "a").remove(0);
            let (committed, said) = orders(s, "a", total_of(350));
            assert!(committed, "{said}");
            let (ran, said) = clock_runs(s, "a", "expire_order", &first);
            assert!(!ran && said.contains("not-awaiting-payment"), "{said}");
            has(s, "a", "/order", &["Awaiting your payment"]);
        });
    });
}

/// **An order for a time is sent to its store when that is due**, once it is paid, and by a
/// step that names it. Until then no other is placed beside it, and no one moves it.
#[test]
fn an_order_for_a_time_is_sent_when_it_is_due() {
    on_each("storetimed", first_rows(), |s| {
        super::store_payments::paying_at(s, |_| {
            let desk = Asked::of(s);
            adds(s, "a", "espresso", 1);
            // A quarter of the hour: from an hour and three quarters on, to two hours.
            let quarter = 15 * MINUTE;
            let at = (s.now() / quarter + 8) * quarter;
            let when = json!({"$case": "some", "value": at});
            did(s, "a", "page.choose_time", &[when]);
            let (committed, said) = orders(s, "a", total_of(350));
            assert!(committed, "{said}");
            let order = references(&desk, s, "a").remove(0);
            // Sent before it is paid, it is not placed.
            assert!(clock_runs(s, "a", "send_to_store", &order).0);
            has(s, "a", "/order", &["Awaiting your payment"]);
            pays(s, "a");
            has(s, "a", "/order", &["Scheduled for"]);

            let steps = waiting(s);
            assert_eq!(steps.len(), 1, "{steps:?}");
            let (command, due) = &steps[0];
            assert_eq!(command, "store.page.send_to_store");
            assert!(*due > s.now() && *due < at, "{due}, for {at}");
            assert_eq!(
                moves(&desk, s, "a", &order, "preparing"),
                no("awaits-its-time")
            );
            adds(s, "a", "cortado", 1);
            let (again, said) = orders(s, "a", total_of(425));
            assert!(!again && said.contains("scheduled"), "{said}");
            assert!(clock_runs(s, "a", "send_to_store", "none-such").0);
            has(s, "a", "/order", &["Scheduled for"]);

            later(s, due - s.now() - MINUTE);
            assert_eq!(s.run_due().0, 0, "a minute before");
            has(s, "a", "/order", &["Scheduled for"]);
            later(s, MINUTE);
            assert_eq!(s.run_due().0, 1, "due");
            has(s, "a", "/order", &["Placed: the store has your order."]);
            assert!(waiting(s).is_empty());
            assert_eq!(moves(&desk, s, "a", &order, "preparing"), MOVED);
        });
    });
}

/// How often two hosts are asked at once. Nothing holds the two commands to overlap, only
/// that they begin together; what is asserted is so whether they do or not.
const ROUNDS: usize = 4;

/// **A cart ordered at two hosts at once is one order.**
#[test]
fn two_hosts_place_a_cart_once() {
    on_two_hosts("storetwoplace", |a, b| {
        let desk = Asked::of(a);
        for n in 0..ROUNDS {
            let (phone, laptop) = signed_in_at_each(a, b, &format!("placer{n}"));
            adds(a, &phone, "espresso", 1);
            let total = total_of(350);
            let (one, other) = at_once(|| orders(a, &phone, total), || orders(b, &laptop, total));
            assert!(one.0 != other.0, "one of them: {one:?}, {other:?}");
            assert_eq!(references(&desk, a, &phone).len(), 1);
            for (s, session) in [(a, &phone), (b, &laptop)] {
                s.hear();
                has(s, session, "/order", &["Placed: the store has your order."]);
                has(s, session, "/cart", &["Your cart is empty."]);
            }
        }
    });
}

/// **An order's outcome is one, whichever host hears of it**: its payment told to both at
/// once pays for it, and is not one that no order awaited; taken back at both at once, its
/// lines come back once; and paid at one as it is taken back at the other, it is one or
/// the other.
#[test]
fn two_hosts_settle_an_order_once() {
    on_two_hosts("storetwosettle", |a, b| {
        super::store_payments::paying_at(a, |origin| {
            let payments = a.payments.get().cloned().expect("payments");
            assert!(b.payments.set(payments).is_ok(), "set once");
            let desk = Asked::of(a);
            let awaiting = |who: String| {
                let sessions = signed_in_at_each(a, b, &who);
                ordered(a, &sessions.0, "espresso", total_of(350));
                b.hear();
                has(b, &sessions.1, "/order", &["Awaiting your payment"]);
                sessions
            };
            let hear = || {
                a.hear();
                b.hear();
            };
            for n in 0..ROUNDS {
                // Paid, and told to both by the test, not by the provider.
                origin.hold();
                let (phone, laptop) = awaiting(format!("payer{n}"));
                let page = payment_page(a, &phone);
                let payment = super::store_payments::payment_of(&page);
                let order = references(&desk, a, &phone).remove(0);
                assert!(super::store_payments::pay(&page, "4242424242424242").contains("Paid."));
                let told = settled(a, &phone, &payment, &order, "succeeded");
                let heard = at_once(|| a.settle_payment(&told), || b.settle_payment(&told));
                assert!(heard.0.is_ok() || heard.1.is_ok(), "{heard:?}");
                hear();
                has(b, &laptop, "/order", &["Placed: the store has your order."]);
                assert!(strays(&desk).is_empty());

                // Taken back at both, the provider's word still held.
                let (phone, laptop) = awaiting(format!("leaver{n}"));
                let gives_up =
                    |s: &Server, session: &str| does(s, session, "page.cancel_order", &[]);
                let (one, other) = at_once(|| gives_up(a, &phone), || gives_up(b, &laptop));
                assert!(one.0 != other.0, "one of them: {one:?}, {other:?}");
                hear();
                has(b, &laptop, "/order", &["Canceled"]);
                has(b, &laptop, "/cart", &["Espresso", "$3.50"]);
                origin.release_reversed();

                // Paid at one, and taken back at the other. The provider says which.
                let (phone, laptop) = awaiting(format!("waverer{n}"));
                let page = payment_page(a, &phone);
                let pays = || super::store_payments::pay(&page, "4242424242424242");
                let payment = super::store_payments::payment_of(&page);
                let order = references(&desk, a, &phone).remove(0);
                let (paid, left) = at_once(pays, || gives_up(b, &laptop).1);
                // Told again, as a provider does where a host did not take its word: the
                // two may have met, and the host that heard of it been refused.
                let is = match paid.contains("Paid.") {
                    true => "succeeded",
                    false => "canceled",
                };
                let told = settled(a, &phone, &payment, &order, is);
                a.settle_payment(&told).asserted("told again");
                hear();
                if paid.contains("Paid.") {
                    has(b, &laptop, "/order", &["Placed: the store has your order."]);
                    has(b, &laptop, "/cart", &["Your cart is empty."]);
                } else {
                    assert!(paid.starts_with("HTTP/1.1 409"), "{paid}, {left}");
                    has(b, &laptop, "/order", &["Canceled"]);
                    has(b, &laptop, "/cart", &["Espresso", "$3.50"]);
                }
                assert!(strays(&desk).is_empty());
            }
        });
    });
}

/// **A store rated at two hosts at once counts each rating that was taken.** They meet at
/// the one row that keeps its count, so one may be refused; asked again, it is counted.
#[test]
fn two_hosts_count_each_rating_they_take() {
    on_two_hosts("storetworate", |a, b| {
        let desk = Asked::of(a);
        for n in 0..ROUNDS {
            let raters = [(a, format!("one{n}")), (b, format!("other{n}"))];
            for (s, who) in &raters {
                s.identity.signed_in_for_test(who, who, who);
                ordered(s, who, "espresso", total_of(350));
                let order = references(&desk, s, who).remove(0);
                assert_eq!(moves(&desk, s, who, &order, "delivered"), MOVED);
            }
            let of = [json!("47"), json!(4), json!("Warm.")];
            let rates = |(s, who): &(&Arc<Server>, String)| does(s, who, "rate.rate_order", &of);
            let (one, other) = at_once(|| rates(&raters[0]), || rates(&raters[1]));
            assert!(one.0 || other.0, "{one:?}, {other:?}");
            for (rater, rated) in raters.iter().zip([one, other]) {
                if !rated.0 {
                    let again = rates(rater);
                    assert!(again.0, "{rated:?}, and then {again:?}");
                }
            }
            a.hear();
            let rated = format!("{} ratings", 2 * (n + 1));
            has(a, &raters[0].1, "/stores/47", &[&rated]);
        }
    });
}

/// **Two presses at once are one order, and ratings at once are all counted.**
#[test]
fn what_is_asked_at_once_is_counted_once() {
    on_each("storeonce", first_rows(), |s| {
        let desk = Asked::of(s);
        adds(s, "a", "espresso", 1);
        let total = total_of(350);
        let placed = std::thread::scope(|scope| {
            let presses = [(); 4].map(|()| scope.spawn(|| orders(s, "a", total).0));
            presses.map(|p| p.join().expect("pressed"))
        });
        assert_eq!(placed.iter().filter(|p| **p).count(), 1, "{placed:?}");

        let raters = ["r1", "r2", "r3", "r4"];
        for who in raters {
            ordered(s, who, "espresso", total);
            let order = references(&desk, s, who).remove(0);
            assert_eq!(moves(&desk, s, who, &order, "delivered"), MOVED);
        }
        let of = [json!("47"), json!(4), json!("Warm.")];
        let rated = std::thread::scope(|scope| {
            let rated = raters.map(|who| {
                let of = &of;
                scope.spawn(move || does(s, who, "rate.rate_order", of).0)
            });
            rated.map(|r| r.join().expect("rated"))
        });
        assert_eq!(rated, [true; 4]);
        has(s, "b", "/stores/47", &["4 ratings"]);
    });
}

/// **A guest's cart joins their account's as they sign in**: what both hold is summed,
/// and the guest keeps none of it.
#[test]
fn a_guests_cart_joins_their_accounts() {
    on_each("storejoins", first_rows(), |s| {
        let provider = Arc::new(super::sign_in::TestProvider::default());
        (s.identity).use_provider(provider.clone(), super::sign_in::REDIRECT);
        let signs_in = |came_with| super::sign_in::signed_in(s, &provider, came_with, "ada");
        let account = signs_in("first");
        adds(s, &account, "espresso", 1);
        adds(s, "later", "espresso", 2);
        adds(s, "later", "cortado", 1);
        let account = signs_in("later");
        // Three at $3.50 and one at $4.25.
        has(s, &account, "/cart", &["Espresso", "Cortado", "$14.75"]);
        assert!(!shown(s, "later", "/cart").contains("Espresso"));
    });
}
