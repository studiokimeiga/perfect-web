//! **What a typed value costs to cross a boundary, frozen before there is one
//! analysis answering it.**
//!
//! Architect ruling, 2026-08-07:
//!
//! > Remote-capable is not equivalent to resume-serializable. But they are two
//! > policies over the same underlying semantic fact: whether a typed value can
//! > safely cross a boundary. Don't build a second `is_remote_capable_type()`
//! > beside `is_serializable_capture()`.
//!
//! ```text
//!                   boundary-transfer analysis
//!                      /                 \
//!           resume-capture policy      remote-call policy
//! ```
//!
//! The resume-capture policy exists and decides today. The remote-call policy
//! does not. So the risk in building the shared analysis is the ordinary one:
//! the refactor quietly changes what the existing policy decides, and the only
//! witness is a corpus that still passes because both the old and the new
//! answer happen to be "reject this file".
//!
//! `docs/RISK_QUEUE.md`'s admissibility rule is what this file answers — the
//! instrument comes before the change it measures. Every row below is a
//! capture, a boundary, and the verdict as of the day the shared analysis was
//! built. `contract_matrix.rs` caught a live security hole on its first run for
//! exactly this reason.
//!
//! # Why the rows are captures rather than types
//!
//! Two questions are answered by two different machines, and a value can pass
//! one and fail the other:
//!
//! ```text
//! can this value be serialized at all?   its TYPE — is it a resource
//! may it cross THIS boundary?            its LABEL — is it private
//! ```
//!
//! A matrix over types alone would freeze half the analysis and would have
//! nothing to say about `R-030`, whose captured `Cart` is a perfectly ordinary
//! serializable record.

use std::collections::BTreeSet;

use pw_core::check::check_sources;

mod support;

/// The library every corpus program is checked against.
fn library() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in [
        "examples/lib",
        "packages/pw-std",
        "packages/pw-platform-web",
    ] {
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        files.sort();
        for p in files {
            out.push((
                p.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    let domain = root.join("examples/domain.pw");
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(&domain).expect("domain.pw"),
    ));
    out
}

/// The codes one rejected fixture produces, checked as its own program.
fn codes_for(fixture: &str) -> BTreeSet<&'static str> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("examples/rejected").join(fixture);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{fixture}: {e}"));
    let mut files = library();
    files.push((fixture.to_string(), src));
    check_sources(&files)
        .into_iter()
        .filter(|(n, _)| n == fixture)
        .flat_map(|(_, ds)| ds.into_iter().map(|d| d.code))
        .collect()
}

/// The codes a synthetic program produces, with the effect vocabulary in scope.
fn codes(src: &str) -> BTreeSet<&'static str> {
    check_sources(&[
        ("effects.pw".to_string(), support::VOCABULARY.to_string()),
        ("t.pw".to_string(), src.to_string()),
    ])
    .into_iter()
    .flat_map(|(_, ds)| ds.into_iter().map(|d| d.code))
    .collect()
}

// --- the corpus rows ---------------------------------------------------------

#[test]
fn the_resume_capture_verdicts_the_corpus_carries() {
    // The two fixtures the policy exists for, and the exact code each produces.
    // A refactor that moved either one to the other's code, or to no code at
    // all, would still leave both files rejected and the corpus green.
    assert!(
        codes_for("R-010-nonserializable-handler-capture.pw").contains("PW5008"),
        "R-010 captures a live connection: the value IS the open socket"
    );
    assert!(
        codes_for("R-030-private-data-in-resume-manifest.pw").contains("PW5007"),
        "R-030 captures a session-scoped value, which the manifest ships publicly"
    );

    // And the discrimination: neither fixture produces the OTHER's code. The
    // two rules answer different questions from different facts, and a shared
    // analysis that collapsed them would pass a test asserting only presence.
    assert!(
        !codes_for("R-010-nonserializable-handler-capture.pw").contains("PW5007"),
        "a resource is not a privacy failure"
    );
    assert!(
        !codes_for("R-030-private-data-in-resume-manifest.pw").contains("PW5008"),
        "a session-scoped record is perfectly serializable"
    );
}

// --- the synthetic neighbours ------------------------------------------------
//
// Each is one step from a rejected case, and each must stay on its own side of
// the line. Together they say the analysis discriminates rather than that it
// fires.

const DOMAIN: &str = "\
module boundary.domain

type Store = Store { id: Int, name: String }
type StoreError = StoreError { why: String }
opaque type StoreId = String
opaque type SessionId = String
type Cart = Cart { line_count: Int }
type CartError = CartError { why: String }
opaque type OpenTransaction = String

fn begin() -> OpenTransaction !{ resource.acquire<OpenTransaction> } { todo }
fn finish(t: OpenTransaction) -> Int !{ resource.release<OpenTransaction> } { 0 }
";

fn program(rest: &str) -> String {
    format!("{DOMAIN}\n{rest}")
}

#[test]
fn a_resource_capture_is_refused_and_a_key_capture_is_not() {
    // The distinction R-010 turns on, in both directions. The repair the
    // diagnostic suggests — capture the key, acquire again on the other side —
    // has to actually be accepted, or the rule is unactionable.
    let refused = codes(&program(
        "\
page Checkout() {
    let t = begin()
    view { <button on:press={resumable(captures = { t }) => finish(t)}>go</button> }
}
",
    ));
    assert!(refused.contains("PW5008"), "{refused:?}");

    let accepted = codes(&program(
        "\
page Checkout(id: StoreId) {
    view { <button on:press={resumable(captures = { id }) => 1}>go</button> }
}
",
    ));
    assert!(
        !accepted.contains("PW5008"),
        "an opaque key is exactly what the repair asks for: {accepted:?}"
    );
}

#[test]
fn a_scoped_producer_makes_its_type_private_and_an_unscoped_one_does_not() {
    // R-030's fact: `Cart` is not private in its own declaration. It is private
    // because only a `session query` produces one. The neighbour is the same
    // record produced by an ordinary query, and it must cross freely — or the
    // rule is "records may not be captured", which is not the rule.
    // R-030's shape: an annotated parameter, so the capture's type is nameable
    // and the only question left is whether the value may cross.
    let refused = codes(&program(
        "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

view Summary(cart: Cart) !{} {
    <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button>
}
",
    ));
    assert!(refused.contains("PW5007"), "{refused:?}");

    // The same record, the same capture, an unscoped producer. Everything
    // about the view is identical; only the declaration that makes a `Cart`
    // differs, and it is in the other half of the file.
    let accepted = codes(&program(
        "\
query Basket(id: StoreId) -> Result<Cart, CartError>
    cache shared
{
    todo
}

view Summary(cart: Cart) !{} {
    <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button>
}
",
    ));
    assert!(
        !accepted.contains("PW5007"),
        "the same record, produced by an unscoped query: {accepted:?}"
    );
}

#[test]
fn a_capture_with_no_nameable_type_is_its_own_verdict() {
    // The third answer, and the one a two-valued analysis cannot express: the
    // build cannot determine the type, so it has no schema, so there is no
    // decision to make — as distinct from deciding it may cross.
    let found = codes(&program(
        "\
page P() {
    let x = todo
    view { <button on:press={resumable(captures = { x }) => 1}>go</button> }
}
",
    ));
    assert!(found.contains("PW5016"), "{found:?}");
    assert!(
        !found.contains("PW5008") && !found.contains("PW5007"),
        "an undetermined type is not a resource and not private: {found:?}"
    );
}

#[test]
fn a_handler_that_captures_nothing_is_not_a_boundary_question() {
    // The control that keeps every assertion above meaningful. If the analysis
    // reported something for every handler, three of the four tests here would
    // pass for a reason unrelated to what they name.
    let found = codes(&program(
        "\
page P() {
    view { <button on:press={resumable() => 1}>go</button> }
}
",
    ));
    assert!(
        !found
            .iter()
            .any(|c| ["PW5007", "PW5008", "PW5016"].contains(c)),
        "{found:?}"
    );
}

// --- the destination scope, corrected 2026-08-08 -----------------------------
//
// Architect ruling:
//
// > A resume manifest *does* have a privacy destination: the privacy
// > scope/partition of the document or resumable region containing it. […] We
// > explicitly wanted private resumable regions to be possible. Otherwise any
// > session-private UI state becomes inherently non-resumable.
//
// The first version of `boundary.rs` said the manifest had no destination to
// check, which made every session value a violation. R-030 stayed caught — for
// a reason one step too strong.

#[test]
fn a_session_scoped_region_may_resume_a_session_scoped_value() {
    // **The capability the correction restored, as a program.** The view is
    // `session`, so its manifest is session-scoped, so a `Cart` may live in it.
    // Under the old rule this was refused and session-private UI state was
    // inherently non-resumable.
    let accepted = codes(&program(
        "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

session view Summary(cart: Cart) !{} {
    <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button>
}
",
    ));
    assert!(
        !accepted.contains("PW5007"),
        "a session region may hold a session value: {accepted:?}"
    );
}

#[test]
fn the_same_value_in_a_public_region_is_still_refused() {
    // R-030's shape, and the discriminating half of the test above. The only
    // difference between the two programs is the word `session` on the view.
    let refused = codes(&program(
        "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

view Summary(cart: Cart) !{} {
    <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button>
}
",
    ));
    assert!(refused.contains("PW5007"), "{refused:?}");
}

#[test]
fn a_private_region_that_names_no_principal_is_blocked_rather_than_guessed() {
    // **This asserted the opposite for one commit.** `cache private` was mapped
    // to `Session<SessionId>`, so a privately cached page accepted a session
    // value. Architect ruling, 2026-08-08:
    //
    // > `private` = not globally shareable; `Session<A>` = shareable
    // > specifically within session A; `User<U>` = shareable specifically with
    // > user U. A generic `private` flag doesn't contain enough information to
    // > invent a principal. […] If only "private" is known but no
    // > principal/partition can be established, the privacy decision should be
    // > Blocked, not guessed.
    //
    // The guess was wrong in both directions at once: a user-partitioned
    // document would have accepted a session value, and a session-partitioned
    // one a user value.
    let found = codes(&program(
        "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

page Checkout(cart: Cart) {
    cache private
    view { <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button> }
}
",
    ));
    assert!(
        found.contains("PW5018"),
        "a private page that names no principal cannot be checked against: {found:?}"
    );
    // And not reported as an ordinary privacy violation, which would send the
    // reader to remove the capture rather than to name the principal.
    assert!(!found.contains("PW5007"), "{found:?}");
}

#[test]
fn naming_the_principal_is_the_repair_and_it_works() {
    // The discriminating half. `session page` states the destination, so the
    // same capture crosses — which is what makes PW5018 a missing-information
    // diagnostic rather than a prohibition.
    let found = codes(&program(
        "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

session page Checkout(cart: Cart) {
    cache private
    view { <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button> }
}
",
    ));
    assert!(!found.contains("PW5018"), "{found:?}");
    assert!(!found.contains("PW5007"), "{found:?}");
}

#[test]
fn a_public_value_crosses_into_a_region_whose_scope_is_unstated() {
    // The control that keeps PW5018 narrow. A private region with no principal
    // blocks a RESTRICTED value; a public one flows anywhere, including into a
    // destination nobody has established. Without this the rule would be
    // "a private page may not resume", which is not the rule.
    let found = codes(&program(
        "\
page Checkout(id: StoreId) {
    cache private
    view { <button on:press={resumable(captures = { id }) => 1}>go</button> }
}
",
    ));
    assert!(!found.contains("PW5018"), "{found:?}");
    assert!(!found.contains("PW5007"), "{found:?}");
}

#[test]
fn a_user_querys_record_is_its_users_and_no_public_manifest_holds_it() {
    // R-064's fact (track `store-accounts`): a `user` query is a user's
    // (ADR-0318; written `private` until ADR-0324), so a record only it
    // produces is the user's, as a record only a `session query` produces is
    // the session's (R-030). Until 2026-10-09 the user's scope gave the type
    // none, and a view's parameter of it crossed into the public shell
    // unrefused.
    let refused = codes(&program(
        "\
user query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

view Summary(cart: Cart) !{} {
    <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button>
}
",
    ));
    assert!(refused.contains("PW5007"), "{refused:?}");
    // And a page that states the user's scope holds it.
    let accepted = codes(&program(
        "\
user query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

user page Checkout(cart: Cart) {
    cache private
    view { <button on:press={resumable(captures = { cart }) => cart.line_count}>go</button> }
}
",
    ));
    assert!(!accepted.contains("PW5007"), "{accepted:?}");
    assert!(!accepted.contains("PW5018"), "{accepted:?}");
}

/// The refusals of a page's manifest, with what each says.
fn of_the_manifest(src: &str) -> Vec<String> {
    let found = check_sources(&[
        ("effects.pw".to_string(), support::VOCABULARY.to_string()),
        ("t.pw".to_string(), program(src)),
    ]);
    // PW2005 is `program`'s own: its `finish` ends a transaction by its row alone. Any other
    // code is told, so a row that does not parse, or is wrong otherwise, fails.
    let mut told: Vec<String> = found
        .iter()
        .flat_map(|(_, ds)| ds)
        .filter(|d| d.code != "PW2005")
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    told.sort();
    told
}

/// **What the language declares is no one's** (ADR-0483): a text is not a user's because
/// some user's query answers a text. A type the program declares is, since it is made of
/// what that query answers (ADR-0318).
#[test]
fn a_text_is_no_ones_whatever_query_answers_one() {
    // A page that reads no query: its rows are its own signal's.
    let page = |of: &str, one: &str| {
        format!(
            "\npage Days() {{\n    cache private\n    signal all: List<{of}> = [{one}]\n    \
             signal last: {of} = {one}\n    view {{\n        <ul>{{#each all as d (d)}}\n            \
             <li><button type=\"button\" on:press={{() => last = d}}>go</button></li>\n        \
             {{/each}}</ul>\n    }}\n}}\n"
        )
    };
    let answers = [
        "String",
        "Int",
        "Bool",
        "Option<String>",
        "List<Int>",
        "Result<String, CartError>",
        "Result<List<String>, CartError>",
        "Option<List<Bool>>",
        "Map<String, Int>",
    ];
    for owner in ["user", "session"] {
        for answer in answers {
            let query = format!(
                "\n{owner} query Mine(s: SessionId) -> {answer}\n    cache private\n{{\n    todo\n}}\n"
            );
            for (of, one) in [("String", "\"a\""), ("Int", "1"), ("Bool", "true")] {
                let told = of_the_manifest(&(query.clone() + &page(of, one)));
                assert_eq!(told, Vec::<String>::new(), "{owner} {answer}, rows of {of}");
            }
        }
    }
}

/// And what such a query does answer is still its owner's, read in the page or given to a
/// view whose handler captures it, however the view passes it on.
#[test]
fn a_text_a_users_query_answers_is_the_users() {
    let given = |markup: &str| {
        format!(
            "\nuser query Note(s: SessionId) -> Result<String, CartError>\n    cache private\n{{\n    \
             todo\n}}\n\nview Kept(text: String) !{{}} {{\n    signal last: String = \"\"\n    \
             <button type=\"button\" on:press={{() => last = text}}>go</button>\n}}\n\n\
             view Around(it: String) !{{}} {{\n    <p><Kept text={{it}} /></p>\n}}\n\n\
             page Shell(s: SessionId) {{\n    let note = query Note(s)\n    \
             signal last: String = \"\"\n    view {{ {markup} }}\n}}\n"
        )
    };
    for markup in [
        "<button type=\"button\" on:press={() => last = note}>go</button>",
        "<Kept text={note} />",
        "<Around it={note} />",
    ] {
        let told = of_the_manifest(&given(markup));
        assert!(
            matches!(told.as_slice(), [one] if one.contains("User<UserId>")),
            "{markup}: {told:?}"
        );
    }
}

/// **A type that a query kept for everyone answers too is no one's by its type**: a user's
/// favourites are of the same `Shop` as everyone's list. Until 2026-12-30 one `user query` of
/// a `Shop` made each `Shop` a user's, and a view that is given one was refused.
#[test]
fn a_type_everyones_query_answers_too_is_no_ones() {
    let shops = |all: &str, mine: &str, body: &str| {
        format!(
            "\ntype Shop = Shop {{ id: String, name: String }}\ntype City = City {{ name: String, \
             shops: List<Shop> }}\ntype Found =\n    | Nothing\n    | One(Shop)\n\n\
             query All() -> {all}\n{{\n    todo\n}}\n\n\
             user query Mine() -> {mine}\n    cache private\n{{\n    todo\n}}\n\n\
             view Pick(shop: Shop) !{{}} {{\n    signal last: String = \"\"\n    \
             <button type=\"button\" on:press={{() => last = shop.name}}>go</button>\n}}\n{body}"
        )
    };
    let mine = ["Shop", "List<Shop>", "Result<List<Shop>, CartError>"];
    // Itself, inside a type of the language's, in a record's field, or in a case.
    let all = [
        "Shop",
        "List<Shop>",
        "Result<List<Shop>, CartError>",
        "City",
        "List<Found>",
    ];
    for mine in mine {
        for all in all {
            let shared = shops(&format!("{all}\n    cache shared"), mine, "");
            assert_eq!(
                of_the_manifest(&shared),
                Vec::<String>::new(),
                "{all}, {mine}"
            );
        }
        // One that says nothing of who it is kept for is no such query.
        for all in ["Shop\n    cache private", "Shop"] {
            let told = of_the_manifest(&shops(all, mine, ""));
            assert_eq!(told.len(), 1, "{all}, {mine}: {told:?}");
        }
    }
    // So is the error that it may hold, and what that is made of: everyone may read both.
    for mine in [
        "CartError",
        "List<CartError>",
        "Result<CartError, StoreError>",
    ] {
        for all in [
            "Result<Shop, CartError>",
            "List<Result<Shop, CartError>>",
            "Result<Shop, Result<Shop, CartError>>",
        ] {
            let why = "\nview Why(why: CartError) !{} {\n    signal last: String = \"\"\n    \
                       <button type=\"button\" on:press={() => last = why.why}>go</button>\n}\n";
            let told = of_the_manifest(&shops(&format!("{all}\n    cache shared"), mine, why));
            assert_eq!(told, Vec::<String>::new(), "{all}, {mine}");
            let told = of_the_manifest(&shops(all, mine, why));
            assert_eq!(told.len(), 1, "{all}, {mine}: {told:?}");
        }
    }
    // And what the user's query answers is still the user's, where it is read.
    let page = "\npage Shell() {\n    let one = query Mine()\n    \
                view { <Pick shop={one} /> }\n}\n";
    let told = of_the_manifest(&shops("Shop\n    cache shared", "Shop", page));
    assert!(
        matches!(told.as_slice(), [one] if one.contains("User<UserId>")),
        "{told:?}"
    );
}

/// **Whatever kind of declaration answers it**, with a body or a host's, and through another
/// that calls it: whose an answer is was asked of queries alone when this rule was first
/// written, and a `user fn` that answers a text then wrote it into a public page.
#[test]
fn a_text_any_readers_declaration_answers_is_the_readers() {
    let page = |declared: &str, read: &str| {
        format!(
            "\ntype Box = Box {{ t: String }}\n{declared}\n\nview Kept(text: String) !{{}} {{\n    \
             signal last: String = \"\"\n    \
             <button type=\"button\" on:press={{() => last = text}}>go</button>\n}}\n\n\
             page Shell() {{\n    signal last: String = \"\"\n    let n = {read}\n    view {{\n        \
             <button type=\"button\" on:press={{() => last = n}}>go</button>\n        \
             <Kept text={{n}} />\n    }}\n}}\n"
        )
    };
    for (reader, whose) in [("user", "User<UserId>"), ("session", "Session<SessionId>")] {
        for (declared, read) in [
            (" fn mine() -> String !{} { \"x\" }", "mine()"),
            (" fn mine() -> String !{}", "mine()"),
            (" resource Mine() -> String !{} { \"x\" }", "Mine()"),
            (" query Mine() -> String !{} { \"x\" }", "query Mine()"),
            (" query Mine() -> String !{}", "query Mine()"),
            (" subscription Mine() -> String !{}", "subscription Mine()"),
            (" fn mine() -> Box !{} { Box { t: \"x\" } }", "mine().t"),
            (
                " fn mine() -> String !{} { \"x\" }\n\nfn on() -> String !{} { mine() }",
                "on()",
            ),
            (
                " fn mine() -> String !{} { \"x\" }\n\nquery On() -> String !{} { mine() }",
                "query On()",
            ),
        ] {
            let told = of_the_manifest(&page(&format!("\n{reader}{declared}"), read));
            assert!(
                told.len() == 2
                    && told
                        .iter()
                        .all(|t| t.starts_with("PW5007") && t.contains(whose)),
                "{reader}{declared}: {told:?}"
            );
            // The control: the same declaration, whose keyword names no reader.
            let told = of_the_manifest(&page(&format!("\n{}", declared.trim_start()), read));
            assert_eq!(told, Vec::<String>::new(), "{declared}");
        }
    }
}

/// So a public log, which asks no type, is told whose what a query answers is (ADR-0483).
/// Until 2026-12-30 it was told nothing of `log.public(query Note())`.
#[test]
fn a_public_log_takes_no_readers_answer() {
    let logged = |line: &str| {
        let mut files = library();
        let src = format!(
            "module t\n\nimport log\nimport capability.{{ Public }}\n\n\
             user query Mine() -> String !{{}}\n    cache private\n{{\n    \"x\"\n}}\n\n\
             session query Here() -> Int !{{}}\n    cache private\n{{\n    1\n}}\n\n\
             query Anyones() -> String !{{}} {{\n    \"x\"\n}}\n\n\
             fn mine() -> String !{{}} {{ query Mine() }}\n\n\
             command c() -> Result<Int, String> !{{ log<Public> }}\n    requires Anyone\n{{\n    \
             {line}\n    Ok(1)\n}}\n"
        );
        files.push(("t.pw".to_string(), src));
        let mut told = Vec::new();
        for (_, ds) in check_sources(&files).iter().filter(|(n, _)| n == "t.pw") {
            told.extend(ds.iter().map(|d| format!("{} {}", d.code, d.message)));
        }
        told
    };
    let refused = |whose: &str| {
        vec![format!(
            "PW5006 cannot log a `{whose}` value at privacy level `Public`"
        )]
    };
    assert_eq!(logged("log.public(query Mine())"), refused("User<UserId>"));
    assert_eq!(
        logged("let n = query Here()\n    log.public(\"at {n}\")"),
        refused("Session<SessionId>")
    );
    assert_eq!(logged("log.public(mine())"), refused("User<UserId>"));
    assert_eq!(logged("log.public(query Anyones())"), Vec::<String>::new());
}

/// A record inside what a query answers is its owner's, however deep: `Result<List<Cart>, E>`
/// gave the list an owner, and a cart of it none.
#[test]
fn a_record_deep_in_what_a_users_query_answers_is_the_users() {
    for answer in [
        "Cart",
        "List<Cart>",
        "Result<Cart, CartError>",
        "Result<List<Cart>, CartError>",
        "Option<List<Cart>>",
        "Map<String, Cart>",
        "Result<Map<String, List<Cart>>, CartError>",
    ] {
        let told = of_the_manifest(&format!(
            "\nuser query Baskets(s: SessionId) -> {answer}\n    cache private\n{{\n    todo\n}}\n\n\
             view Summary(cart: Cart) !{{}} {{\n    <button type=\"button\" \
             on:press={{resumable(captures = {{ cart }}) => cart.line_count}}>go</button>\n}}\n"
        ));
        assert!(
            matches!(told.as_slice(), [one] if one.contains("User<UserId>")),
            "{answer}: {told:?}"
        );
    }
    // What it fails with is no one's, wherever its `Result` is: every query of the program may
    // fail with it. What another answers beside a cart is the user's.
    for (answer, whose) in [
        ("Result<Cart, CartError>", 0),
        ("Option<Result<Cart, CartError>>", 0),
        ("List<Result<Cart, CartError>>", 0),
        ("Map<String, Result<Cart, CartError>>", 0),
        ("Result<List<Result<Cart, CartError>>, StoreError>", 0),
        ("Result<Result<Cart, CartError>, CartError>", 0),
        ("Result<CartError, StoreError>", 1),
        ("Option<Result<CartError, StoreError>>", 1),
        ("List<CartError>", 1),
    ] {
        let told = of_the_manifest(&format!(
            "\nuser query Basket(s: SessionId) -> {answer}\n    cache private\n{{\n    todo\n}}\n\n\
             view Failed(why: CartError) !{{}} {{\n    signal last: Option<CartError> = None\n    \
             <button type=\"button\" on:press={{() => last = Some(why)}}>go</button>\n}}\n"
        ));
        assert_eq!(told.len(), whose, "{answer}: {told:?}");
    }
}

#[test]
fn a_record_a_sessions_and_a_users_query_both_produce_holds_both_scopes() {
    // Track `store-accounts`: the scopes of a type's producers are joined.
    // Until 2026-10-09 the last producer written kept its scope alone, so
    // which page could hold the record depended on the order of the units.
    // Joined, neither a session's page nor a user's holds it, where each
    // holds a record its own scope's query alone produces.
    let session = "\
session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}
";
    let user = "\
user query Mine(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}
";
    let page = |scope: &str| {
        format!(
            "{scope} page Checkout(cart: Cart) {{\n    cache private\n    view {{ <button on:press={{resumable(captures = {{ cart }}) => cart.line_count}}>go</button> }}\n}}\n"
        )
    };
    for scope in ["session", "user"] {
        // In either order: the join does not depend on which is written first.
        for producers in [format!("{session}\n{user}"), format!("{user}\n{session}")] {
            let found = codes(&program(&format!("{producers}\n{}", page(scope))));
            assert!(
                found.contains("PW5007"),
                "a {scope} page holds a record both scopes' queries produce: {found:?}"
            );
        }
    }
    // The controls: each scope's page holds the record its own query alone
    // produces.
    let found = codes(&program(&format!("{session}\n{}", page("session"))));
    assert!(!found.contains("PW5007"), "{found:?}");
    let found = codes(&program(&format!("{user}\n{}", page("user"))));
    assert!(!found.contains("PW5007"), "{found:?}");
}
