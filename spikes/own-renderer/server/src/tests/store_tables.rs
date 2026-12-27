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

/// A minute of the store's fees on `subtotal` cents, as its rows have them.
fn total_of(subtotal: i64) -> i64 {
    let of = |rate: i64, n: i64| (n * rate + 500_000) / 1_000_000;
    let small = if subtotal < 1000 { 250 } else { 0 };
    subtotal + 299 + of(150_000, subtotal).clamp(300, 1200) + small + of(86_250, subtotal)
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
        for to in ["preparing", "on-the-way", "delivered"] {
            let moved = desk.came_to(
                "store.desk.move_order",
                json!([user(s, "a"), {"$case": to}]),
                to,
            );
            assert_eq!(moved, (true, String::new()), "{to}");
        }
        has(s, "a", "/order", &["Delivered."]);
        // These come with more than a word for how it stands.
        for to in ["awaiting", "scheduled", "canceled"] {
            let to_it = json!([user(s, "a"), {"$case": to}]);
            assert!(!desk.came_to("store.desk.move_order", to_it, to).0, "{to}");
        }
        has(s, "a", "/order", &["Delivered."]);
        refused("a", "48", "a store it was not of");
        refused("b", "47", "whose order it is not");
        assert!(rate("a", "47", 4).0);
        refused("a", "47", "twice");
        has(s, "b", "/stores/47", &["Warm.", "1 rating"]);
        let (moved, _) = desk.came_to(
            "store.desk.move_order",
            json!([user(s, "b"), {"$case": "delivered"}]),
            "none",
        );
        assert!(!moved, "who has no order");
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

/// What the dishes of the fullest store say last.
const SAID_LAST: &str = "double shots, roasted twice, poured slowly";

/// **As many stores and dishes as the tables take are still listed and searched**, and a
/// reader's hundredth order is as good as their first.
#[test]
fn the_most_the_store_holds_is_shown() {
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
    for n in 0..994 {
        let mut more = dish.clone();
        more["id"] = json!(format!("d{n}"));
        more["at"] = json!(n + 7);
        let said = format!("{}{SAID_LAST}", "Freshly made. ".repeat(20));
        more["description"] = json!(said);
        // Half of them one store's, and the rest among the others.
        more["store"] = if n < 500 {
            json!("47")
        } else {
            json!(format!("s{}", n % 198))
        };
        rows.push(json!({ "into": "Dishes", "row": more }));
    }
    on_each("storemost", rows, |s| {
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
        // As much as one may ask: six words, each the last thing said, and more that
        // are not looked for.
        let most = format!("{} {}", SAID_LAST.replace(',', ""), "q w y j k v");
        assert!(most.len() <= 100);
        let most = format!("/search?q={}", most.replace(' ', "%20"));
        has(s, "a", &most, &["199 stores match", "Espresso"]);
        has(s, "a", "/stores/47", &["Espresso", "Cortado"]);
        for _ in 0..100 {
            ordered(s, "b", "espresso", total_of(350));
        }
        has(s, "b", "/order", &["Placed: the store has your order."]);
    });
}

/// **One order at a time awaits its payment, and it is settled by that payment alone.**
/// The provider may hold another, begun for a press whose answer was lost.
#[test]
fn an_order_is_settled_by_the_payment_it_awaits() {
    on_each("storepays", first_rows(), |s| {
        super::store_payments::paying_at(s, |_| {
            adds(s, "a", "espresso", 1);
            let (committed, said) = orders(s, "a", total_of(350));
            assert!(committed, "{said}");
            has(s, "a", "/order", &["Awaiting your payment"]);
            adds(s, "a", "cortado", 1);
            let (again, said) = orders(s, "a", total_of(425));
            assert!(!again && said.contains("awaiting-payment"), "{said}");

            let owner = user(s, "a");
            let stray = crate::payments::Settled {
                intent: "pi_stray".into(),
                order: format!("o-{owner}-1"),
                owner,
                status: "canceled".into(),
                amount: total_of(350),
            };
            let sweeps = || s.runs().all_runs().asserted("the runs").len();
            assert_eq!(sweeps(), 1);
            s.settle_payment(&stray).asserted("heard");
            assert_eq!(sweeps(), 1, "it is still swept");
            has(s, "a", "/order", &["Awaiting your payment"]);
            // Its own, on the page that the provider was asked for.
            let whole: String = fetched_as(s, "/order", Some("a"))
                .into_iter()
                .map(|(_, c)| c)
                .collect();
            let page = whole.split("<iframe").nth(1).unwrap_or_default();
            let page = page.split("src=\"").nth(1).unwrap_or_default();
            let page = page.split('"').next().unwrap_or_default();
            assert!(page.starts_with("http"), "{whole}");
            super::store_payments::pay(page, "4242424242424242");
            has(s, "a", "/order", &["Placed: the store has your order."]);
        });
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
            let to = json!([user(s, who), {"$case": "delivered"}]);
            assert!(desk.came_to("store.desk.move_order", to, who).0);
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
