//! **An OpenID provider of a test's own**, at its own origin over TLS: it
//! publishes its description and its keys, authenticates whom the test says,
//! and exchanges a code once, as RFC 6749, RFC 7636 and OpenID Connect ask of
//! one. Its keys are made as it starts (ES256; no key is kept in this
//! repository), and each thing it does a test may make it do wrong.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pw_outbound::Roots;
use pw_outbound_testkit::{Reply, Seen, Server, TestCa};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use serde_json::{Value, json};

use super::{Oidc, Settings};
use crate::identity::{base64url, now_secs, parse_form, s256};

/// Written otherwise in a form than it is, as the secret is.
pub(crate) const CLIENT: &str = "a+client/1";
/// What a form and a head each write otherwise than it is.
pub(crate) const SECRET: &str = "it's held: 100% & only+here";
pub(crate) const REDIRECT: &str = "http://127.0.0.1/sign-in/callback";

/// A key it signs with, and the name it publishes it by.
pub(crate) struct Signing {
    pub(crate) kid: String,
    pair: EcdsaKeyPair,
}

impl Signing {
    pub(crate) fn made(kid: &str) -> Signing {
        let random = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let made = EcdsaKeyPair::generate_pkcs8(algorithm, &random).expect("a key");
        let pair = EcdsaKeyPair::from_pkcs8(algorithm, made.as_ref(), &random).expect("a key");
        Signing {
            kid: kid.to_string(),
            pair,
        }
    }

    pub(crate) fn published(&self) -> Value {
        let point = self.pair.public_key().as_ref();
        json!({
            "kty": "EC", "crv": "P-256", "use": "sig", "alg": "ES256", "kid": self.kid,
            "x": base64url(&point[1..33]), "y": base64url(&point[33..]),
        })
    }

    /// `claims` signed under `head`.
    pub(crate) fn token(&self, head: &Value, claims: &Value) -> String {
        let written = |part: &Value| base64url(part.to_string().as_bytes());
        let signed = format!("{}.{}", written(head), written(claims));
        let by = self.pair.sign(&SystemRandom::new(), signed.as_bytes());
        format!("{signed}.{}", base64url(by.expect("signed").as_ref()))
    }
}

/// What a code was issued for.
struct Issued {
    sub: String,
    challenge: String,
    nonce: String,
}

/// What it says and does, which a test may change.
pub(crate) struct Does {
    pub(crate) issuer: String,
    /// Its description, whole.
    pub(crate) description: Value,
    pub(crate) keys: Value,
    pub(crate) signing: Signing,
    /// A token's head and claims, made wrong.
    pub(crate) forge: fn(&mut Value, &mut Value),
    /// Its answer to an exchange, where it is not a token.
    pub(crate) refuses: Option<(u16, Value)>,
    /// It takes each connection, and closes it.
    pub(crate) is_down: bool,
    /// It takes each connection, and says nothing for this long.
    pub(crate) hangs: Option<Duration>,
    issued: HashMap<String, Issued>,
}

pub(crate) struct Fake {
    ca: TestCa,
    server: Server,
    pub(crate) does: Arc<Mutex<Does>>,
}

/// An answer of `body` as JSON, kept for an hour.
fn answered(status: u16, body: &Value) -> Reply {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} S\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
         cache-control: public, max-age=3600\r\n\r\n",
        body.len()
    );
    Reply::Bytes(format!("{head}{body}").into_bytes())
}

/// The client an exchange says it is from, and what it holds: by its head or
/// by its form, as its description says it takes.
fn client_of(seen: &Seen, form: &HashMap<String, String>) -> Option<(String, String)> {
    use base64::Engine;
    let Some(basic) = seen.header("authorization") else {
        return Some((
            form.get("client_id")?.clone(),
            form.get("client_secret")?.clone(),
        ));
    };
    let both = base64::engine::general_purpose::STANDARD.decode(basic.strip_prefix("Basic ")?);
    let both = String::from_utf8(both.ok()?).ok()?;
    let (id, secret) = both.split_once(':')?;
    let read = |text: &str| parse_form(&format!("t={text}"))["t"].clone();
    Some((read(id), read(secret)))
}

impl Does {
    fn answer(&mut self, seen: &Seen) -> Reply {
        if self.is_down {
            return Reply::Close;
        }
        if let Some(hangs) = self.hangs {
            return Reply::Hold(Vec::new(), hangs);
        }
        match seen.path() {
            "/.well-known/openid-configuration" => answered(200, &self.description),
            "/keys" => answered(200, &self.keys),
            "/token" => self.exchange(seen),
            _ => answered(404, &json!({})),
        }
    }

    fn exchange(&mut self, seen: &Seen) -> Reply {
        if let Some((status, body)) = &self.refuses {
            return answered(*status, body);
        }
        let form = parse_form(&String::from_utf8_lossy(&seen.body));
        let refused = |error: &str| answered(400, &json!({ "error": error }));
        if client_of(seen, &form) != Some((CLIENT.to_string(), SECRET.to_string())) {
            return refused("invalid_client");
        }
        let said = |name: &str| form.get(name).map(String::as_str).unwrap_or_default();
        let is_asked =
            said("grant_type") == "authorization_code" && said("redirect_uri") == REDIRECT;
        let issued = self.issued.remove(said("code"));
        let proved = issued.filter(|issued| s256(said("code_verifier")) == issued.challenge);
        let (true, Some(issued)) = (is_asked, proved) else {
            return refused("invalid_grant");
        };
        let mut head = json!({ "alg": "ES256", "typ": "JWT", "kid": self.signing.kid });
        let mut claims = json!({
            "iss": self.issuer, "sub": issued.sub, "aud": CLIENT, "azp": CLIENT,
            "iat": now_secs(), "exp": now_secs() + 3600, "nonce": issued.nonce,
            "name": format!("Name of {}", issued.sub),
        });
        (self.forge)(&mut head, &mut claims);
        let token = self.signing.token(&head, &claims);
        answered(
            200,
            &json!({ "access_token": "unused", "token_type": "Bearer", "id_token": token }),
        )
    }
}

impl Fake {
    pub(crate) fn start() -> Fake {
        let ca = TestCa::new("a test's authority");
        let signing = Signing::made("first");
        let does = Arc::new(Mutex::new(Does {
            issuer: String::new(),
            description: json!({}),
            keys: json!({ "keys": [signing.published()] }),
            signing,
            forge: |_, _| {},
            refuses: None,
            is_down: false,
            hangs: None,
            issued: HashMap::new(),
        }));
        let answers = does.clone();
        let server = Server::tls(&ca.server(&["127.0.0.1"]), move |seen| {
            answers.lock().expect("does").answer(seen)
        });
        let issuer = format!("https://{}", server.address());
        {
            let mut does = does.lock().expect("does");
            does.description = json!({
                "issuer": issuer,
                "authorization_endpoint": "https://sign-in.example/authorize?tenant=1",
                "token_endpoint": format!("{issuer}/token"),
                "jwks_uri": format!("{issuer}/keys"),
                "token_endpoint_auth_methods_supported": ["client_secret_basic"],
            });
            does.issuer = issuer;
        }
        Fake { ca, server, does }
    }

    pub(crate) fn issuer(&self) -> String {
        self.does().issuer.clone()
    }

    pub(crate) fn does(&self) -> std::sync::MutexGuard<'_, Does> {
        self.does.lock().expect("does")
    }

    /// This host's side of it, as a deployment on this machine names it.
    pub(crate) fn provider(&self) -> Arc<Oidc> {
        let issuer = self.issuer();
        let said = |name: &str| match name {
            "PW_OIDC_ISSUER" => Some(issuer.clone()),
            "PW_OIDC_CLIENT_ID" => Some(CLIENT.to_string()),
            "PW_OIDC_CLIENT_SECRET" => Some(SECRET.to_string()),
            _ => None,
        };
        let settings = Settings::stated(&said).expect("stated");
        let roots = Roots::only(&[self.ca.der()]).expect("roots");
        Arc::new(Oidc::of(settings, true, roots).expect("a provider"))
    }

    /// How often `path` was asked for.
    pub(crate) fn asked(&self, path: &str) -> usize {
        let seen = self.server.seen();
        seen.iter().filter(|seen| seen.path() == path).count()
    }

    pub(crate) fn connections(&self) -> usize {
        self.server.connections()
    }

    /// The last request of `path`.
    pub(crate) fn last(&self, path: &str) -> Seen {
        let mut seen = self.server.seen().into_iter();
        let last = seen.rfind(|seen| seen.path() == path);
        last.expect("a request")
    }

    /// **`sub` signed in there**, sent with the query of `location`: the query
    /// the browser is sent back with.
    pub(crate) fn authenticates(&self, location: &str, sub: &str) -> String {
        let (at, query) = location.split_once('?').expect("a query");
        assert_eq!(at, "https://sign-in.example/authorize");
        let asked = parse_form(query);
        for (name, value) in [
            ("tenant", "1"),
            ("response_type", "code"),
            ("client_id", CLIENT),
            ("redirect_uri", REDIRECT),
            ("code_challenge_method", "S256"),
        ] {
            let said = asked.get(name).map(String::as_str);
            assert_eq!(said, Some(value), "{name}");
        }
        let code = format!("a code/{}+{sub}", asked["code_challenge"]);
        let issued = Issued {
            sub: sub.to_string(),
            challenge: asked["code_challenge"].clone(),
            nonce: asked["nonce"].clone(),
        };
        self.does().issued.insert(code.clone(), issued);
        let encode = crate::identity::encode;
        format!("code={}&state={}", encode(&code), encode(&asked["state"]))
    }
}
