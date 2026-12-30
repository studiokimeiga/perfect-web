//! **Signed in through an OpenID provider at its own origin** (ADR-0450), over
//! HTTP on both sides: the browser's requests to this host, and this host's to
//! the provider, a test's own over TLS (`oidc::fake`).

use super::sign_in::{get, location, set_cookie};
use super::*;
use crate::identity::{Provider, ReaderIdentity, parse_form};
use crate::oidc::fake::{Fake, REDIRECT, SECRET};

/// The feed, its readers signed in through `fake`.
fn feed_at(fake: &Fake) -> Served {
    let s = served_feed();
    s.identity.use_provider(fake.provider(), REDIRECT);
    s
}

/// A sign-in started: where the browser is sent, and the state's cookie.
fn started(s: &Server, path: &str) -> (String, String) {
    let answer = get(s, path, "pw-session=s-came-with");
    assert!(answer.starts_with("HTTP/1.1 303"), "{answer}");
    let (state, _) = set_cookie(&answer, "pw-sign-in").expect("the state's cookie");
    (location(&answer), state)
}

/// The browser sent back with `query`.
fn sent_back(s: &Server, query: &str, state: &str) -> String {
    let cookies = format!("pw-session=s-came-with; pw-sign-in={state}");
    get(s, &format!("/sign-in/callback?{query}"), &cookies)
}

/// `ada` signed in, or not: the host's answer.
fn ada(s: &Server, fake: &Fake) -> String {
    let (to, state) = started(s, "/sign-in");
    sent_back(s, &fake.authenticates(&to, "ada"), &state)
}

/// The answer refuses the sign-in: no session is anyone's by it.
fn is_refused(answer: &str) {
    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    assert!(answer.contains("Sign-in was not completed"), "{answer}");
}

/// The log has a line that is `line`.
fn is_logged(line: &str) {
    let lines = production::logged().clone();
    assert!(lines.iter().any(|said| said == line), "{line}");
}

/// **A reader signs in through the provider's own origin**, and is who it
/// says: by its issuer and its subject, and shown by the name it gives.
#[test]
fn a_reader_signs_in_at_the_providers_own_origin() {
    let fake = Fake::start();
    let s = feed_at(&fake);
    let answer = ada(&s, &fake);
    assert!(answer.starts_with("HTTP/1.1 303"), "{answer}");
    let (session, _) = set_cookie(&answer, "pw-session").expect("a session");
    assert!(session != "s-came-with", "a session of its own");
    let who = s.identity.principals().of(&session).expect("signed in");
    assert_eq!(who.user, identity::provider_user(&fake.issuer(), "ada"));
    assert_eq!(who.name, "Name of ada");
    // No name to sign in by was given, which Google gives none of: the
    // handle is the id's, and says nothing of the account. It is compared
    // whole: its ten hexadecimal digits may spell `ada` by themselves.
    assert_eq!(who.handle, format!("@{}", identity::shown(&who.user)));
    assert!(s.identity.principals().of("s-came-with").is_none());
}

/// **What asks for an account is asked of a provider that makes one so**; of
/// another, which may refuse what it does not know, its sign-in is.
#[test]
fn an_account_is_asked_for_where_the_provider_makes_one() {
    let fake = Fake::start();
    let (to, _) = started(&feed_at(&fake), "/sign-up");
    assert!(!to.contains("prompt="), "{to}");
    fake.does().description["prompt_values_supported"] = serde_json::json!(["login", "create"]);
    let s = feed_at(&fake);
    assert!(started(&s, "/sign-up").0.ends_with("&prompt=create"));
    assert!(!started(&s, "/sign-in").0.contains("prompt="));
}

/// **A token this sign-in did not ask for signs no one in**, whatever signed
/// it: another issuer's, one past its time, another sign-in's. The log says
/// which, and neither it nor the reader's page what the token said.
#[test]
fn a_token_that_is_not_this_sign_ins_signs_no_one_in() {
    let fake = Fake::start();
    let s = feed_at(&fake);
    type Forge = fn(&mut serde_json::Value, &mut serde_json::Value);
    let forged: [(Forge, &str); 6] = [
        (
            |_, claims| claims["iss"] = "https://id.example".into(),
            "sign-in's token was refused: the token is another issuer's",
        ),
        (
            |_, claims| claims["exp"] = (identity::now_secs() - 1).into(),
            "sign-in's token was refused: the token expired",
        ),
        (
            |_, claims| claims["nonce"] = identity::token().into(),
            "sign-in's token was refused: the token's nonce is not this sign-in's",
        ),
        (
            |_, claims| claims["nonce"] = serde_json::Value::Null,
            "sign-in's token was refused: the token's nonce is not this sign-in's",
        ),
        (
            |_, claims| claims["sub"] = "".into(),
            "sign-in's token was refused: the token names no subject",
        ),
        (
            |head, _| head["alg"] = "none".into(),
            "sign-in's code was not exchanged: a token was not signed by its provider's key",
        ),
    ];
    for (forge, why) in forged {
        fake.does().forge = forge;
        production::logged().retain(|line| !line.ends_with(why));
        let answer = ada(&s, &fake);
        is_refused(&answer);
        assert!(!answer.contains("id.example"), "{answer}");
        is_logged(&format!("a {why}"));
    }
    fake.does().forge = |_, _| {};
    assert!(ada(&s, &fake).starts_with("HTTP/1.1 303"));
}

/// **An answer that names another provider is another's** (RFC 9207), and so
/// is one that names none where this one says that it always does.
#[test]
fn an_answer_is_its_providers() {
    let fake = Fake::start();
    let mine = format!("&iss={}", identity::encode(&fake.issuer()));
    let another = "&iss=https%3A%2F%2Fid.example";
    let named = |s: &Server, by: &str| {
        let (to, state) = started(s, "/sign-in");
        let back = format!("{}{by}", fake.authenticates(&to, "ada"));
        let answer = sent_back(s, &back, &state);
        answer.starts_with("HTTP/1.1 303")
    };
    let s = feed_at(&fake);
    assert_eq!(
        [mine.as_str(), another, ""].map(|by| named(&s, by)),
        [true, false, true]
    );
    let says = "authorization_response_iss_parameter_supported";
    fake.does().description[says] = true.into();
    let s = feed_at(&fake);
    assert_eq!(
        [mine.as_str(), another, ""].map(|by| named(&s, by)),
        [true, false, false]
    );
}

/// **A callback is read by what the provider says of its answers**, though
/// this process has not read that yet, as one started again since has not; and
/// where it cannot be, the sign-in is kept for the page loaded again.
#[test]
fn an_answer_is_read_by_what_its_provider_says() {
    let fake = Fake::start();
    let says = "authorization_response_iss_parameter_supported";
    fake.does().description[says] = true.into();
    let provider = fake.provider();
    let s = served_feed();
    s.identity.use_provider(provider.clone(), REDIRECT);
    let (to, state) = started(&s, "/sign-in");
    provider.forget();
    is_refused(&sent_back(&s, &fake.authenticates(&to, "ada"), &state));

    let (to, state) = started(&s, "/sign-in");
    let mine = format!("&iss={}", identity::encode(&fake.issuer()));
    let back = format!("{}{mine}", fake.authenticates(&to, "ada"));
    provider.forget();
    fake.does().is_down = true;
    let answer = sent_back(&s, &back, &state);
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    assert!(answer.contains("could not be confirmed"), "{answer}");
    fake.does().is_down = false;
    provider.forget();

    // Nor is it taken where as many wait for the provider as may.
    let places = every_place(&*provider);
    let answer = sent_back(&s, &back, &state);
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    drop(places);
    let answer = sent_back(&s, &back, &state);
    assert!(answer.starts_with("HTTP/1.1 303"), "{answer}");
}

/// Each place there is with a provider, taken: few, or this says so.
fn every_place(provider: &dyn Provider) -> Vec<identity::Place<'_>> {
    let places: Vec<_> = std::iter::from_fn(|| provider.place().ok())
        .take(1000)
        .collect();
    assert!(
        (1..1000).contains(&places.len()),
        "{} may wait",
        places.len()
    );
    places
}

/// **One who comes back holds a place until the code is exchanged**: the one
/// that was there as the sign-in was taken, and no other.
#[test]
fn a_code_is_exchanged_in_the_place_it_came_to() {
    let fake = Fake::start();
    let provider = fake.provider();
    let s = served_feed();
    s.identity.use_provider(provider.clone(), REDIRECT);
    let (to, state) = started(&s, "/sign-in");
    let back = fake.authenticates(&to, "ada");
    let mut places = every_place(&*provider);
    places.pop();
    fake.does().hangs = Some(std::time::Duration::from_secs(2));
    std::thread::scope(|scope| {
        let answer = scope.spawn(|| sent_back(&s, &back, &state));
        // No place is tried for before it has its own.
        while fake.asked("/token") == 0 && !answer.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let is_full = provider.place().is_err();
        let answer = answer.join().expect("an answer");
        assert!(is_full, "it waits in the last place");
        assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    });
    assert!(provider.place().is_ok(), "which it gives up");
}

/// **A place is held no longer than the provider is waited for**: what the
/// host then keeps, others need not wait for.
#[test]
fn a_place_is_given_up_once_the_code_is_exchanged() {
    let fake = Fake::start();
    let provider = fake.provider();
    let s = served_feed();
    s.identity.use_provider(provider.clone(), REDIRECT);
    let (to, state) = started(&s, "/sign-in");
    let back = fake.authenticates(&to, "ada");
    let mut places = every_place(&*provider);
    places.pop();
    let is_free = std::cell::Cell::new(false);
    let mut answer = Vec::new();
    s.identity.answer(
        "GET",
        "/sign-in/callback",
        &format!("GET / HTTP/1.1\r\nCookie: pw-sign-in={state}\r\n"),
        "s-came-with",
        false,
        b"",
        &mut answer,
        &back,
        Some(&ReaderIdentity::Guest),
        &|_| is_free.set(provider.place().is_ok()),
    );
    let answer = String::from_utf8(answer).expect("text");
    assert!(answer.starts_with("HTTP/1.1 303"), "{answer}");
    assert!(is_free.get(), "as the guest's work is brought over");
}

/// **What an address says went wrong is the provider's, or is not said**
/// (RFC 9207 §2.4): one this browser began no sign-in for, or that names
/// another provider, is refused as any other answer is; and of what is the
/// provider's, only an error the protocol names is shown.
#[test]
fn an_error_is_the_providers_and_one_the_protocol_names() {
    let fake = Fake::start();
    let s = feed_at(&fake);
    let told = "Your account is locked: call 555";
    let written = identity::encode(told);
    let is_not_said = |answer: &str, why: &str| {
        is_refused(answer);
        assert!(answer.contains(why), "{why}: {answer}");
        assert!(!answer.contains("locked"), "{answer}");
        assert!(!answer.contains("access_denied"), "{answer}");
    };
    let planted = sent_back(&s, &format!("error={written}"), "any");
    is_not_said(&planted, "not started by this browser");

    let answered = |error: &str, more: &str| {
        let (to, state) = started(&s, "/sign-in");
        let asked = parse_form(to.split_once('?').expect("a query").1);
        let query = format!("error={error}&state={}{more}", asked["state"]);
        (sent_back(&s, &query, &state), query, state)
    };
    let (another, ..) = answered("access_denied", "&iss=https%3A%2F%2Fid.example");
    is_not_said(&another, "not its provider");
    let (unknown, ..) = answered(&written, "");
    is_not_said(&unknown, "the provider refused it");
    let lines = production::logged().clone();
    assert!(!lines.iter().any(|line| line.contains("locked")));

    let (refused, query, state) = answered("access_denied", "");
    is_refused(&refused);
    assert!(refused.contains("answered `access_denied`"), "{refused}");
    is_logged("a sign-in was not completed: the provider answered `access_denied`");
    let again = sent_back(&s, &query, &state);
    is_not_said(&again, "already completed or is unknown");
}

/// **A provider that cannot be reached starts no sign-in, and holds up no
/// page**: whoever is signed in stays so, a page's policy names where a
/// sign-in goes as far as it is known, and the log says why.
#[test]
fn a_provider_that_cannot_be_reached_holds_up_no_page() {
    let fake = Fake::start();
    let s = feed_at(&fake);
    let forms = || {
        let answer = get(&s, "/", "pw-session=s-came-with");
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        let policy = answer
            .lines()
            .find_map(|line| line.strip_prefix("content-security-policy: "));
        let mut directives = policy.expect("a policy").split("; ");
        let forms = directives.find_map(|d| d.strip_prefix("form-action "));
        forms.expect("form-action").to_string()
    };
    fake.does().is_down = true;
    assert_eq!(forms(), format!("'self' {}", fake.issuer()));
    assert_eq!(fake.connections(), 0, "a page asks nothing of it");
    let answer = get(&s, "/sign-in", "pw-session=s-came-with");
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    assert!(answer.contains("Sign-in could not start"), "{answer}");
    assert!(set_cookie(&answer, "pw-sign-in").is_none(), "{answer}");
    let why = "the sign-in provider is not ready: the provider's description was not reached";
    assert!(
        production::logged()
            .iter()
            .any(|line| line.starts_with(why))
    );

    // Asked as the server starts, by no reader; and again until it answers.
    let s = feed_at(&fake);
    let before = fake.connections();
    s.identity.ask_the_provider();
    let within = |seconds: u32, is_so: &dyn Fn() -> bool| {
        (0..seconds * 100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            is_so()
        })
    };
    assert!(within(5, &|| fake.connections() > before), "asked at once");
    fake.does().is_down = false;
    let is_known = || s.identity.sign_in_origin().as_deref() == Some("https://sign-in.example");
    assert!(within(20, &is_known), "asked again");
}

/// **What a provider says of a failure is not in the log**: its error where
/// the protocol names it, its status where it does not, and never its text,
/// a code, or what this deployment holds there.
#[test]
fn a_providers_words_are_not_in_the_log() {
    let fake = Fake::start();
    let s = feed_at(&fake);
    let told = "ada@example.com is not who the provider knows";
    let logged = |status: u16, error: &str| {
        let body = serde_json::json!({ "error": error, "error_description": told });
        fake.does().refuses = Some((status, body));
        let (to, state) = started(&s, "/sign-in");
        let back = fake.authenticates(&to, "ada");
        let answer = sent_back(&s, &back, &state);
        is_refused(&answer);
        assert!(!answer.contains(told), "{answer}");
        let code = parse_form(&back)["code"].clone();
        let lines = production::logged().clone();
        for not in [told, &code, SECRET, &state] {
            assert!(!lines.iter().any(|line| line.contains(not)), "in the log");
        }
        lines
    };
    let says = |lines: Vec<String>, why: &str| {
        let line = format!("a sign-in's code was not exchanged: {why}");
        assert!(lines.contains(&line), "{line}");
    };
    says(
        logged(401, "invalid_client"),
        "the provider refused the exchange: invalid_client",
    );
    says(
        logged(418, told),
        "the provider's exchange was answered with 418",
    );
}
