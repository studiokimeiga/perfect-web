//! What a provider publishes and signs, read and held to (ADR-0450): the
//! standards' own examples, and a provider of the tests' own ([`fake`]).

use super::*;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

use super::fake::{CLIENT, Fake, REDIRECT, SECRET, Signing};
use crate::identity::parse_form;

/// RFC 7515's payload, as its examples of appendix A write it.
const PAYLOAD: &str = "eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNv\
     bS9pc19yb290Ijp0cnVlfQ";

fn key_of(written: Value) -> Option<Key> {
    let written: Written = serde_json::from_value(written).expect("a key");
    written.key()
}

/// Appendix A.2's key, of which the public half is all that is needed.
fn rsa() -> Value {
    let n = "ofgWCuLjybRlzo0tZWJjNiuSfb4p4fAkd_wWJcyQoTbji9k0l8W26mPddxHmfHQp-Vaw-4qP\
             CJrcS2mJPMEzP1Pt0Bm4d4QlL-yRT-SFd2lZS-pCgNMsD1W_YpRPEwOWvG6b32690r2jZ47s\
             oMZo9wGzjb_7OMg0LOL-bSf63kpaSHSXndS5z5rexMdbBYUsLA9e-KXBdQOS-UTo7WTBEMa2\
             R2CapHg665xsmtdVMTBQY4uDZlxvb3qCo5ZwKh9kG4LT6_I5IhlJH7aGhyxXFvUK-DWNmoud\
             F8NAco9_h9iaGNj8q2ethFkMLs91kzk2PAcDTW9gb54h4FRWyuXpoQ";
    json!({ "kty": "RSA", "e": "AQAB", "n": n })
}

/// Appendix A.3's.
fn p256() -> Value {
    json!({
        "kty": "EC", "crv": "P-256",
        "x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
        "y": "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0",
    })
}

/// **RFC 7515's examples are believed** (appendices A.2 and A.3), and no other
/// text by the same signature, nor one of them under the other's name.
#[test]
fn the_standards_signatures_are_believed_and_no_other() {
    let rs256 = "cC4hiUPoj9Eetdgtv3hF80EGrhuB__dzERat0XF9g2VtQgr9PJbu3XOiZj5RZmh7AAuHIm4B\
                 h-0Qc_lF5YKt_O8W2Fp5jujGbds9uJdbF9CUAr7t1dnZcAcQjbKBYNX4BAynRFdiuB--f_nZ\
                 LgrnbyTyWzO75vRK5h6xBArLIARNPvkSjtQBMHlb1L07Qe7K0GarZRmB_eSN9383LcOLn6_d\
                 O--xi12jzDwusC-eOkHWEsqtFZESc6BfI7noOPqvhJ1phCnvWh6IeYI2w9QOYEUipUTI8np6\
                 LbgGY9Fs98rqVt5AXLIhWkWywlVmtVrBp0igcN_IoypGlUPQGe77Rw";
    let es256 = "DtEhU3ljbEg8L38VWAfUAqOyKAM6-Xx-F4GawxaepmXFCgfTjDxw5djxLa8ISlSApmWQxfKT\
                 UJqPP3-Kg6NU1Q";
    for (key, alg, head, by, other) in [
        (rsa(), "RS256", "eyJhbGciOiJSUzI1NiJ9", rs256, "ES256"),
        (p256(), "ES256", "eyJhbGciOiJFUzI1NiJ9", es256, "RS256"),
    ] {
        let key = key_of(key).expect("a key that is believed");
        let signed = format!("{head}.{PAYLOAD}");
        let by = unwritten(by).expect("base64url");
        assert!(key.signed(alg, signed.as_bytes(), &by), "{alg}");
        for not in [other, "none", "HS256", "RS512", ""] {
            assert!(!key.signed(not, signed.as_bytes(), &by), "{alg} as {not}");
        }
        assert!(!key.signed(alg, format!("{signed}A").as_bytes(), &by));
        assert!(!key.signed(alg, signed.as_bytes(), &by[1..]));
        assert!(!key.signed(alg, signed.as_bytes(), &[]));
    }
}

/// A key for something else, or of a kind this host does not believe, is
/// passed over, and so is one that is not whole.
#[test]
fn a_key_is_one_that_signs_as_this_host_reads() {
    let with = |mut key: Value, name: &str, value: Value| {
        key[name] = value;
        key_of(key).is_some()
    };
    for key in [rsa(), p256()] {
        assert!(with(key.clone(), "use", json!("sig")));
        assert!(!with(key.clone(), "use", json!("enc")));
        assert!(!with(key.clone(), "alg", json!("PS256")));
        assert!(!with(key, "kty", json!("oct")));
    }
    assert!(with(rsa(), "alg", json!("RS256")));
    assert!(with(p256(), "alg", json!("ES256")));
    assert!(!with(rsa(), "alg", json!("RS512")));
    assert!(!with(rsa(), "n", Value::Null));
    assert!(!with(rsa(), "n", json!("not base64url!")));
    assert!(!with(p256(), "crv", json!("P-384")));
    assert!(!with(p256(), "x", json!("AAAA")));
}

/// What is published is kept for as long as it says, from a minute to a day,
/// and for an hour where it does not say.
#[test]
fn what_is_published_is_kept_as_long_as_it_says() {
    let seconds = |directives| kept_for(directives, None).as_secs();
    // Google's own, read on 2026-12-25.
    let googles = "public, max-age=21629, must-revalidate, no-transform";
    assert_eq!(seconds(Some(googles)), 21629);
    assert_eq!(seconds(Some("Max-Age=300")), 300);
    assert_eq!(seconds(Some("max-age=0")), 60);
    assert_eq!(seconds(Some("max-age=31536000")), 86400);
    assert_eq!(seconds(Some("no-store, max-age=300")), 60);
    assert_eq!(seconds(Some("no-cache")), 60);
    assert_eq!(seconds(Some("s-maxage=9, max-age=soon")), 3600);
    assert_eq!(seconds(None), 3600);
    // Its age in a cache on the way is of that time (Google's description
    // came with one of 1378 on 2026-12-25).
    let aged = |age| kept_for(Some("max-age=3600"), Some(age)).as_secs();
    assert_eq!(
        ["1378", "9999", "-1", "soon"].map(aged),
        [2222, 60, 3600, 3600]
    );
}

/// A deployment names all three, and is told each that it did not; and what
/// it holds at its provider is in no text of it.
#[test]
fn a_deployment_says_who_its_provider_is_and_what_it_holds_there() {
    let names = [
        "PW_OIDC_ISSUER",
        "PW_OIDC_CLIENT_ID",
        "PW_OIDC_CLIENT_SECRET",
    ];
    let without = |not: &[&str]| {
        let said = |name: &str| match name {
            _ if not.contains(&name) => None,
            "PW_OIDC_ISSUER" => Some(GOOGLE.to_string()),
            "PW_OIDC_CLIENT_ID" => Some(CLIENT.to_string()),
            _ => Some(SECRET.to_string()),
        };
        Settings::stated(&said)
    };
    for not in [&names[..1], &names[1..2], &names[2..], &names[..]] {
        let why = without(not).expect_err("it is not whole");
        for name in names {
            assert_eq!(why.contains(name), not.contains(&name), "{name}: {why}");
        }
    }
    let shown = format!("{:?}", without(&[]).expect("whole"));
    assert!(shown.contains(GOOGLE) && !shown.contains(SECRET), "{shown}");
    let empty = Settings::stated(&|_| Some(" ".to_string()));
    assert!(empty.is_err(), "an empty one says nothing");
    let asks = Settings::stated(&|_| Some("https://id.example/?a=b".to_string()));
    assert!(asks.is_err(), "an issuer has no query (Discovery §3)");
}

/// A provider that others reach is one on the public internet, over https.
#[test]
fn a_provider_is_reached_over_https_on_the_public_internet() {
    let at = |issuer: &str, is_here: bool| {
        let settings = Settings::stated(&|_| Some(issuer.to_string())).expect("stated");
        let roots = Roots::platform().expect("this machine's");
        Oidc::of(settings, is_here, roots).is_ok()
    };
    assert!(at(GOOGLE, false));
    assert!(at("https://id.example/a/tenant", false));
    for not in [
        "http://id.example",
        "https://127.0.0.1:8443",
        "https://169.254.169.254",
        "id.example",
    ] {
        assert!(!at(not, false), "{not}");
    }
    assert!(at("http://127.0.0.1:8080", true));
    assert!(!at("http://10.0.0.1", true));
}

/// Google's tokens name it with its scheme or without, and are of one issuer;
/// another provider's name is exact.
#[test]
fn google_is_one_issuer_by_either_name() {
    let named = |issuer: &str, by: &str| {
        let settings = Settings::stated(&|_| Some(issuer.to_string())).expect("stated");
        let roots = Roots::platform().expect("this machine's");
        let provider = Oidc::of(settings, false, roots).expect("a provider");
        provider.issuer_of(by.to_string())
    };
    assert_eq!(named(GOOGLE, "accounts.google.com"), GOOGLE);
    assert_eq!(named(GOOGLE, GOOGLE), GOOGLE);
    assert_eq!(named(GOOGLE, "id.example"), "id.example");
    assert_eq!(named("https://id.example", "id.example"), "id.example");
}

/// A code of `sub`'s at `fake`, its verifier, and its nonce.
fn code_for(fake: &Fake, provider: &Oidc, sub: &str) -> (String, String, String) {
    assert_eq!(provider.ready(), Ok(()));
    let [state, nonce, verifier] = [(); 3].map(|()| crate::identity::token());
    let challenge = crate::identity::s256(&verifier);
    let to =
        crate::identity::authorization_url(provider, REDIRECT, &state, &nonce, &challenge, false);
    let back = parse_form(&fake.authenticates(&to, sub));
    (back["code"].clone(), verifier, nonce)
}

/// What a sign-in of `ada`'s at `fake` comes to.
fn exchanged(fake: &Fake, provider: &Oidc) -> Result<Claims, Why> {
    let (code, verifier, _) = code_for(fake, provider, "ada");
    provider.exchanged(&code, &verifier, REDIRECT)
}

/// **A code is exchanged as this client, and its token's claims read**: by
/// the head or by the form, whichever the provider takes; for the verifier it
/// was asked for with, and once.
#[test]
fn a_code_is_exchanged_as_the_provider_takes_it() {
    let fake = Fake::start();
    for (ways, by_head) in [
        (json!(["client_secret_post", "client_secret_basic"]), true),
        (json!(["client_secret_post"]), false),
        (Value::Null, true),
    ] {
        fake.does().description["token_endpoint_auth_methods_supported"] = ways;
        let provider = fake.provider();
        let (code, ..) = code_for(&fake, &provider, "ada");
        let another = provider.exchanged(&code, &crate::identity::token(), REDIRECT);
        assert_eq!(
            another,
            Err(Why::Refused("invalid_grant")),
            "another verifier"
        );
        let (code, verifier, nonce) = code_for(&fake, &provider, "ada");
        let claims = provider.exchanged(&code, &verifier, REDIRECT);
        let claims = claims.expect("exchanged");
        assert_eq!(
            (&*claims.sub, claims.name.as_deref()),
            ("ada", Some("Name of ada"))
        );
        assert_eq!(claims.nonce, Some(nonce));
        assert_eq!(
            (claims.iss, claims.aud),
            (fake.issuer(), vec![CLIENT.to_string()])
        );
        let last = fake.last("/token");
        assert_eq!(last.header("authorization").is_some(), by_head);
        let form = parse_form(&String::from_utf8_lossy(&last.body));
        assert_eq!(form.contains_key("client_secret"), !by_head);
        let again = provider.exchanged(&code, &verifier, REDIRECT);
        assert_eq!(
            again,
            Err(Why::Refused("invalid_grant")),
            "a code is used once"
        );
    }
    fake.does().description["token_endpoint_auth_methods_supported"] = json!(["private_key_jwt"]);
    assert!(fake.provider().ready().is_err(), "none this client has");
}

/// A token's head and claims, made wrong; and what is said of it.
type Forged = (fn(&mut Value, &mut Value), &'static str);

/// **A token is believed for its signature, and held to this client**: one
/// that names no algorithm, or another, or a key that is not its signer's, or
/// that is for someone else too, is refused.
#[test]
fn a_token_is_held_to_its_signature_and_its_client() {
    const FORGED: [Forged; 14] = [
        (|head, _| head["alg"] = json!("none"), "not signed by"),
        (|head, _| head["alg"] = json!("HS256"), "not signed by"),
        (|head, _| head["alg"] = json!("RS256"), "not signed by"),
        (|head, _| head["kid"] = json!("second"), "not signed by"),
        (|head, _| head["kid"] = json!("third"), "does not publish"),
        (|head, _| head["kid"] = Value::Null, "does not publish"),
        (|head, _| head["crit"] = json!(["exp"]), "asks for what"),
        (
            |_, claims| claims["aud"] = json!("another"),
            "this client alone",
        ),
        (
            |_, claims| claims["aud"] = json!([CLIENT, "another"]),
            "this client alone",
        ),
        (
            |_, claims| claims["azp"] = json!("another"),
            "this client alone",
        ),
        (
            |_, claims| claims["iat"] = json!(now_secs() + 3600),
            "later than",
        ),
        (|_, claims| claims["iat"] = Value::Null, "cannot be read"),
        (
            |_, claims| claims["sub"] = json!("a".repeat(256)),
            "none there may be",
        ),
        (
            |_, claims| claims["sub"] = json!("ädä"),
            "none there may be",
        ),
    ];
    let fake = Fake::start();
    let nameless: fn(&mut Value, &mut Value) = |head, _| head["kid"] = Value::Null;
    fake.does().forge = nameless;
    assert!(exchanged(&fake, &fake.provider()).is_ok(), "its only key");
    fake.does().forge = |_, claims| claims["iat"] = json!(now_secs() + 60);
    assert!(exchanged(&fake, &fake.provider()).is_ok(), "clocks differ");
    fake.does().forge = |_, _| {};
    let second = Signing::made("second");
    // Others of its name come first (RFC 7517 §4.5), of its kind and another.
    let mut same = rsa();
    same["kid"] = json!("first");
    let older = Signing::made("first").published();
    let all = json!([
        same,
        older,
        fake.does().signing.published(),
        second.published()
    ]);
    fake.does().keys = json!({ "keys": all });
    let provider = fake.provider();
    assert!(exchanged(&fake, &provider).is_ok());
    for (n, (forge, said)) in FORGED.into_iter().enumerate() {
        fake.does().forge = forge;
        let why = exchanged(&fake, &provider).map_or_else(|why| why.to_string(), |_| String::new());
        assert!(why.contains(said), "{n}: {why}");
    }
    let mine_alone: fn(&mut Value, &mut Value) = |_, claims| {
        claims["aud"] = json!([CLIENT]);
        claims["azp"] = Value::Null;
    };
    fake.does().forge = mine_alone;
    assert!(exchanged(&fake, &provider).is_ok(), "a list of this one");
}

/// A token that is no token, and an answer that is none.
#[test]
fn an_answer_that_is_not_a_token_is_none() {
    let fake = Fake::start();
    let provider = fake.provider();
    for body in [
        json!({ "access_token": "unused" }),
        json!({ "id_token": "" }),
        json!({ "id_token": "a.b" }),
        json!({ "id_token": "!.!.!" }),
        json!({ "id_token": 7 }),
        json!([]),
    ] {
        fake.does().refuses = Some((200, body.clone()));
        let why = exchanged(&fake, &provider);
        assert!(matches!(why, Err(Why::Unread(_))), "{body}: {why:?}");
    }
}

/// **What a provider publishes is read once and kept, and its keys are read
/// again for one it changed to**; but not at every token that names none it
/// has, and not believed past their time.
#[test]
fn what_a_provider_publishes_is_kept_and_a_new_key_is_read() {
    const DESCRIPTION: &str = "/.well-known/openid-configuration";
    let fake = Fake::start();
    let provider = fake.provider();
    for _ in 0..3 {
        assert!(exchanged(&fake, &provider).is_ok());
    }
    assert_eq!((fake.asked(DESCRIPTION), fake.asked("/keys")), (1, 1));

    let next = Signing::made("next");
    {
        let mut does = fake.does();
        does.keys = json!({ "keys": [next.published()] });
        does.signing = next;
    }
    let unknown = exchanged(&fake, &provider);
    assert!(unknown.is_err() && fake.asked("/keys") == 1, "just read");
    provider.later(A_MOMENT);
    assert!(exchanged(&fake, &provider).is_ok(), "read again");
    assert_eq!((fake.asked(DESCRIPTION), fake.asked("/keys")), (1, 2));

    // A new one may have the old one's name, or none.
    let same = Signing::made("next");
    let mut unnamed = same.published();
    unnamed["kid"] = Value::Null;
    {
        let mut does = fake.does();
        does.keys = json!({ "keys": [same.published()] });
        does.signing = same;
    }
    provider.later(A_MOMENT);
    assert!(exchanged(&fake, &provider).is_ok(), "of the same name");
    assert_eq!(fake.asked("/keys"), 3);
    fake.does().keys = json!({ "keys": [unnamed.clone()] });
    fake.does().forge = |head, _| head["kid"] = Value::Null;
    provider.later(A_MOMENT);
    assert!(exchanged(&fake, &provider).is_ok(), "the only one");
    fake.does().signing = Signing::made("next");
    let why = Why::Is("a token was not signed by its provider's key");
    assert_eq!(exchanged(&fake, &provider), Err(why), "just read");
    assert_eq!(fake.asked("/keys"), 4);
    provider.later(A_MOMENT);
    assert_eq!(exchanged(&fake, &provider), Err(why), "read again");
    assert_eq!(fake.asked("/keys"), 5);
    assert_eq!(exchanged(&fake, &fake.provider()), Err(why), "first read");
    assert_eq!((fake.asked(DESCRIPTION), fake.asked("/keys")), (2, 6));
    let next = Signing::made("next");
    {
        let mut does = fake.does();
        does.keys = json!({ "keys": [next.published()] });
        does.signing = next;
        does.forge = |_, _| {};
    }

    // An hour later, as it said, both are too old.
    provider.later(KEPT);
    assert!(exchanged(&fake, &provider).is_ok());
    assert_eq!((fake.asked(DESCRIPTION), fake.asked("/keys")), (3, 7));
    provider.later(KEPT);
    fake.does().keys = json!([]);
    let why = exchanged(&fake, &provider);
    assert_eq!(why, Err(Why::Unread("the provider's keys")), "too old");
}

/// **A key is its provider's where the provider says its keys are**: those
/// read at an address it names no more are none of them.
#[test]
fn a_key_is_from_where_the_provider_says_its_keys_are() {
    let fake = Fake::start();
    let provider = fake.provider();
    assert!(exchanged(&fake, &provider).is_ok());
    let moved = format!("{}/moved", fake.issuer());
    fake.does().description["jwks_uri"] = json!(moved);
    *provider.endpoints.lock().expect("endpoints") = Kept::default();
    let why = exchanged(&fake, &provider);
    assert_eq!(why, Err(Why::Answered("the provider's keys", 404)));
    assert_eq!((fake.asked("/keys"), fake.asked("/moved")), (1, 1));
}

/// **A provider that does not answer is not asked by everyone who comes**:
/// the first is told, and for a moment whoever comes next is told the same;
/// and one that was read before is spoken to where it was.
#[test]
fn a_provider_that_does_not_answer_is_not_asked_at_once_again() {
    let fake = Fake::start();
    let provider = fake.provider();
    fake.does().is_down = true;
    assert!(provider.ready().is_err());
    assert!(provider.ready().is_err());
    assert_eq!(fake.connections(), 1, "asked once");
    fake.does().is_down = false;
    assert!(provider.ready().is_err(), "a moment later");
    provider.later(A_MOMENT);
    assert!(provider.ready().is_ok());
    provider.later(KEPT);
    fake.does().is_down = true;
    let before = fake.connections();
    assert!(provider.ready().is_ok() && provider.ready().is_ok());
    assert_eq!(fake.connections(), before + 1, "where it was");
    let said = crate::production::logged().clone();
    let line = "the sign-in provider is spoken to where it was: the provider's description";
    assert!(said.iter().any(|said| said.starts_with(line)), "{said:?}");
}

/// **What a provider says anew is what it is**: one that answers with what is
/// not taken is not spoken to where it was, then or once it says nothing; and
/// one that is not well is.
#[test]
fn a_provider_is_spoken_to_where_it_was_only_while_it_says_nothing() {
    let fake = Fake::start();
    let whole = fake.does().description.clone();
    let ready_again = |change: &dyn Fn(&mut Value)| {
        let provider = fake.provider();
        fake.does().description = whole.clone();
        provider.ready().expect("ready");
        provider.later(KEPT);
        change(&mut fake.does().description);
        let is_ready = provider.ready().is_ok();
        provider.later(KEPT);
        fake.does().is_down = true;
        let then = provider.ready().is_ok();
        fake.does().is_down = false;
        assert_eq!(then, is_ready, "as it says nothing after that");
        is_ready
    };
    assert!(ready_again(&|_| {}));
    assert!(!ready_again(&|d| d["issuer"] = json!("https://id.example")));
    assert!(!ready_again(
        &|d| d["token_endpoint"] = json!("https://10.0.0.1/")
    ));
    assert!(!ready_again(&|d| *d = json!("no description")));
    for (why, is_silence) in [
        (Why::Answered("it", 503), true),
        (Why::Answered("it", 429), true),
        (Why::Answered("it", 404), false),
        (Why::Answered("it", 403), false),
        (Why::unread("it", &outbound::Error::Io(String::new())), true),
        (Why::Is("another's"), false),
    ] {
        assert_eq!(why.is_silence(), is_silence, "{why}");
    }
}

/// **No more than so many wait for a provider that hangs**, and what is known
/// of it without asking is known meanwhile: by a page's policy, and by a
/// sign-in that starts.
#[test]
fn few_wait_for_a_provider_that_hangs() {
    let fake = Fake::start();
    let provider = fake.provider();
    fake.does().hangs = Some(Duration::from_secs(3));
    let waiting = || provider.waiting.load(Ordering::SeqCst);
    std::thread::scope(|scope| {
        for _ in 0..WAITING {
            scope.spawn(|| provider.ready());
        }
        let all = (0..250).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            waiting() == WAITING
        });
        assert!(all, "each waits");
        let more = provider.ready().err().unwrap_or_default();
        assert!(more.contains("as many wait"), "{more}");
        assert!(provider.place().is_err(), "nor may a code be exchanged");
        assert_eq!(provider.authorization_endpoint(), fake.issuer());
        assert!(!provider.names_itself() && !provider.makes_accounts());
        assert_eq!(waiting(), WAITING, "none of these waited");
    });
    assert_eq!(waiting(), 0, "each gives up its place");

    // Once it is described, one that starts a sign-in waits for no one.
    fake.does().hangs = None;
    provider.later(A_MOMENT);
    let places: Vec<_> = (0..WAITING).map(|_| provider.place()).collect();
    assert!(places.iter().all(Result::is_ok) && provider.place().is_err());
    assert_eq!(provider.ready(), Ok(()));
    let asks = provider.endpoints.lock();
    std::thread::scope(|scope| {
        let ready = scope.spawn(|| provider.ready());
        let at_once = (0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            ready.is_finished()
        });
        drop(asks);
        assert!(at_once, "though another asks");
    });
    drop(places);
    assert!(provider.place().is_ok());
}

/// An issuer's address may end in a slash (Auth0's does), which is of its
/// name, and not of where its description is.
#[test]
fn an_issuer_may_end_in_a_slash() {
    let fake = Fake::start();
    {
        let mut does = fake.does();
        does.issuer.push('/');
        does.description["issuer"] = json!(does.issuer);
    }
    assert!(exchanged(&fake, &fake.provider()).is_ok());
}

/// A description is its issuer's own, and names addresses that may be
/// reached, written as an address is.
#[test]
fn a_description_is_its_issuers_and_names_what_may_be_reached() {
    let fake = Fake::start();
    let whole = fake.does().description.clone();
    for (name, value, said) in [
        ("issuer", "https://id.example", "of another issuer"),
        ("jwks_uri", "https://10.0.0.1/keys", "names an address"),
        (
            "token_endpoint",
            "https://169.254.169.254/",
            "names an address",
        ),
        ("token_endpoint", "ftp://127.0.0.1/", "names an address"),
        (
            "authorization_endpoint",
            "javascript:alert(1)",
            "names an address",
        ),
        (
            "authorization_endpoint",
            "https://127.0.0.1/a\r\nset-cookie: a=b",
            "names an address",
        ),
        (
            "authorization_endpoint",
            "https://127.0.0.1/a#b",
            "names an address",
        ),
        (
            "authorization_endpoint",
            "https://127.0.0.1/ä",
            "names an address",
        ),
    ] {
        let mut description = whole.clone();
        description[name] = json!(value);
        fake.does().description = description;
        let why = fake.provider().ready().err().unwrap_or_default();
        assert!(why.contains(said), "{name}: {why}");
    }
    let mut description = whole;
    description["token_endpoint"] = Value::Null;
    fake.does().description = description;
    let why = fake.provider().ready();
    assert_eq!(
        why,
        Err("the provider's description cannot be read".to_string())
    );
}
