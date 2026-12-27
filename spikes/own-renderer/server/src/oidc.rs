//! **Sign-in through an OpenID provider at its own origin** (ADR-0450): the
//! adapter behind [`Provider`] that a production deployment names, Google's
//! or any other that publishes how it is spoken to.
//!
//! What it does, and `identity.rs` does not:
//! - **It reads the provider's own description of itself** (OpenID Connect
//!   Discovery 1.0 §4): where a browser is sent, where a code is exchanged,
//!   and where the keys that sign its tokens are. Read when a sign-in needs
//!   it, and kept as long as the provider says; so a host starts, and serves
//!   whoever is signed in, while the provider cannot be reached.
//! - **It reaches the provider's origins and no other** (ADR-0387): its
//!   issuer's, and then those its description names.
//! - **It exchanges a code** (Core §3.1.3.1) as this client, whose secret is
//!   written to that one connection and nowhere else.
//! - **It believes no token before its signature is checked** against the
//!   provider's keys (Core §3.1.3.7, RFC 7515): RS256 or ES256, and never
//!   what a token says of itself alone.
//!
//! What fails is a [`Why`], which holds no text but this module's own: a
//! provider's words may hold a code, an address or a reader's name, and none
//! can reach the log or a reader.
//!
//! No page waits for the provider: a page's policy names where a sign-in goes
//! (`csp.rs`) as it was last told, and until it was, the issuer's own origin.

use std::fmt;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use pw_outbound::{self as outbound, Answer, Client, Grant, Request, Roots, Secret};
use ring::signature;
use serde::Deserialize;

use crate::identity::{Claims, Deployment, Place, Provider, encode, now_secs};
use crate::production::{Said, say};

/// `PW_IDENTITY`'s name for this one.
pub(crate) const OIDC: &str = "oidc";

/// Google's issuer, whose tokens name it with its scheme or without ("equal
/// to `https://accounts.google.com` or `accounts.google.com`", Google's
/// OpenID Connect guide, read 2026-12-25). Of any other, the name is exact.
const GOOGLE: &str = "https://accounts.google.com";

/// How long what a provider publishes is kept where it does not say.
const KEPT: Duration = Duration::from_secs(60 * 60);
/// The least it is kept, whatever the provider says.
const KEPT_AT_LEAST: Duration = Duration::from_secs(60);
/// The most it is kept: a key a provider takes back is not believed longer.
const KEPT_AT_MOST: Duration = Duration::from_secs(24 * 60 * 60);

/// How long a provider is not asked again for what it did not answer, or for a
/// key it did not publish: each asking may take ten seconds, and whoever else
/// signs in would wait for it.
const A_MOMENT: Duration = Duration::from_secs(5);

/// How many may wait for the provider at once. Each holds a connection and its
/// thread, ten seconds for each thing asked, and those who ask nothing of the
/// provider must find theirs (ADR-0446).
const WAITING: usize = 64;

/// How far ahead of this machine's clock a provider's may be.
const CLOCKS_APART: u64 = 5 * 60;

// ---------------------------------------------------------------------------
// What can go wrong
// ---------------------------------------------------------------------------

/// **Why a sign-in did not go through its provider**: words of this module's
/// own and a status, and by its type nothing the provider wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    Is(&'static str),
    /// What was asked for, and the status it was answered with.
    Answered(&'static str, u16),
    /// What was asked for, and how nothing answered.
    Unreached(&'static str, &'static str),
    /// What was asked for, and why what is there is not taken.
    Untaken(&'static str, &'static str),
    /// The exchange, refused with an error the protocol names.
    Refused(&'static str),
    /// What was read, and is not what it should be.
    Unread(&'static str),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Is(why) => f.write_str(why),
            Why::Answered(what, status) => write!(f, "{what} was answered with {status}"),
            Why::Unreached(what, how) => write!(f, "{what} was not reached: {how}"),
            Why::Untaken(what, how) => write!(f, "{what} was not taken: {how}"),
            Why::Refused(why) => write!(f, "the provider refused the exchange: {why}"),
            Why::Unread(what) => write!(f, "{what} cannot be read"),
        }
    }
}

impl Why {
    /// Whether nothing was said: it could not be reached, or is not well. What
    /// it said before is then still what it last said.
    fn is_silence(self) -> bool {
        matches!(
            self,
            Why::Unreached(..) | Why::Answered(_, 408 | 429 | 500..=599)
        )
    }

    /// Why `what` was not read, by the kind of the client's failure alone.
    fn unread(what: &'static str, why: &outbound::Error) -> Why {
        use outbound::Error;
        let (is_silent, how) = match why {
            Error::Request(_) => (false, "its address is none a request can be sent to"),
            Error::Config(_) | Error::Undeclared { .. } => {
                (false, "it is at an origin it does not name")
            }
            Error::Resolve { .. } => (true, "its name has no address"),
            Error::Address { .. } => (false, "its address is not one on the public internet"),
            Error::Connect { .. } => (true, "nothing took the connection"),
            Error::TimedOut { .. } => (true, "it did not answer in time"),
            Error::Certificate { .. } => (false, "its certificate was refused"),
            Error::Tls { .. } => (true, "TLS failed"),
            // Or it ended before it was whole.
            Error::Framing(_) => (true, "its answer is not HTTP's"),
            Error::TooLarge { .. } => (false, "its answer is too large"),
            Error::Redirected { .. } => (false, "it redirects, and none is followed"),
            Error::Io(_) => (true, "the connection failed"),
        };
        if is_silent {
            Why::Unreached(what, how)
        } else {
            Why::Untaken(what, how)
        }
    }
}

// ---------------------------------------------------------------------------
// What a deployment says
// ---------------------------------------------------------------------------

/// **What a deployment says of its provider**: who it is, and who this
/// deployment is to it.
pub(crate) struct Settings {
    issuer: String,
    client_id: String,
    secret: String,
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

impl Settings {
    /// The three it is told, or every one that it is not.
    pub(crate) fn stated(said: Said<'_>) -> Result<Settings, String> {
        let names = [
            "PW_OIDC_ISSUER",
            "PW_OIDC_CLIENT_ID",
            "PW_OIDC_CLIENT_SECRET",
        ];
        let given = names.map(|name| said(name).filter(|value| !value.trim().is_empty()));
        let missing: Vec<&str> = names
            .into_iter()
            .zip(&given)
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name)
            .collect();
        let [Some(issuer), Some(client_id), Some(secret)] = given else {
            return Err(format!(
                "PW_IDENTITY is `{OIDC}`, and {} is not said: a sign-in needs its provider, and \
                 what this deployment is called and holds there",
                missing.join(", ")
            ));
        };
        if issuer.contains(['?', '#']) {
            return Err("PW_OIDC_ISSUER is an address with no query and no fragment".to_string());
        }
        Ok(Settings {
            issuer,
            client_id,
            secret,
        })
    }
}

// ---------------------------------------------------------------------------
// What a provider publishes
// ---------------------------------------------------------------------------

/// **What a provider publishes of itself** (Discovery §3), as far as a
/// sign-in needs it.
#[derive(Deserialize)]
struct Description {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    /// Basic, where it does not say (Discovery §3).
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
    /// It takes `prompt=create` where it says so (Prompt Create 1.0 §4).
    #[serde(default)]
    prompt_values_supported: Vec<String>,
    /// Its answers name it (RFC 9207 §3).
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
}

/// How this client says who it is as it exchanges a code (Core §9).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    InItsHead,
    InItsForm,
}

/// What a sign-in needs of a [`Description`], checked, and the client that
/// reaches the origins it names.
#[derive(Clone)]
struct Endpoints {
    token: String,
    keys: String,
    says: Says,
    client: Arc<Client>,
}

/// **What is said of a provider without asking it**: as it was last told, and
/// before it was, what its issuer's name tells.
struct Known {
    /// When it was told, and for how long that is kept.
    told: Option<(Instant, Duration)>,
    authorization: String,
    makes_accounts: bool,
    names_itself: bool,
}

impl Known {
    fn untold(issuer: &str) -> Known {
        Known {
            told: None,
            authorization: issuer.to_string(),
            makes_accounts: false,
            names_itself: false,
        }
    }
}

/// **A key a provider signs with** (RFC 7517), of the two kinds believed.
#[derive(Clone)]
enum Key {
    Rsa { n: Vec<u8>, e: Vec<u8> },
    P256(Vec<u8>),
}

/// A published key as it is written. One of another kind or use is passed
/// over: a provider publishes what others need too.
#[derive(Deserialize)]
struct Written {
    kty: String,
    kid: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
    alg: Option<String>,
    n: Option<String>,
    e: Option<String>,
    crv: Option<String>,
    x: Option<String>,
    y: Option<String>,
}

#[derive(Deserialize)]
struct Published {
    keys: Vec<serde_json::Value>,
}

impl Written {
    fn key(&self) -> Option<Key> {
        if self.usage.as_deref().is_some_and(|usage| usage != "sig") {
            return None;
        }
        let is_for = |alg: &str| self.alg.as_deref().is_none_or(|said| said == alg);
        let part = |text: &Option<String>| text.as_deref().and_then(unwritten);
        match self.kty.as_str() {
            "RSA" if is_for("RS256") => Some(Key::Rsa {
                n: part(&self.n)?,
                e: part(&self.e)?,
            }),
            "EC" if is_for("ES256") && self.crv.as_deref() == Some("P-256") => {
                let (x, y) = (part(&self.x)?, part(&self.y)?);
                // An uncompressed point (SEC 1 §2.3.3), each half whole.
                (x.len() == 32 && y.len() == 32).then(|| Key::P256([&[4][..], &x, &y].concat()))
            }
            _ => None,
        }
    }
}

impl Key {
    /// Whether this key signed `signed`, by the algorithm its token names:
    /// the key's own kind decides, never the token alone.
    fn signed(&self, alg: &str, signed: &[u8], by: &[u8]) -> bool {
        match (self, alg) {
            (Key::Rsa { n, e }, "RS256") => signature::RsaPublicKeyComponents { n, e }
                .verify(&signature::RSA_PKCS1_2048_8192_SHA256, signed, by)
                .is_ok(),
            (Key::P256(point), "ES256") => {
                signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, point)
                    .verify(signed, by)
                    .is_ok()
            }
            _ => false,
        }
    }
}

/// Something read from a provider, for as long as it is kept.
struct Read<T> {
    what: T,
    at: Instant,
    keep: Duration,
}

impl<T> Read<T> {
    fn new(what: T, answer: &Answer) -> Read<T> {
        Read {
            what,
            at: Instant::now(),
            keep: kept_for(answer.header("cache-control"), answer.header("age")),
        }
    }

    fn is_kept(&self) -> bool {
        self.at.elapsed() < self.keep
    }

    /// Whether it was read too lately to be read again.
    fn is_new(&self) -> bool {
        self.at.elapsed() < A_MOMENT
    }
}

/// What was last read, and what last went wrong with reading it.
struct Kept<T> {
    read: Option<Read<T>>,
    failed: Option<(Instant, Why)>,
}

impl<T> Default for Kept<T> {
    fn default() -> Kept<T> {
        Kept {
            read: None,
            failed: None,
        }
    }
}

impl<T> Kept<T> {
    /// Why it could not be read, a moment ago.
    fn lately(&self) -> Option<Why> {
        let lately = self.failed.filter(|(at, _)| at.elapsed() < A_MOMENT);
        lately.map(|(_, why)| why)
    }

    /// It read again by `read`, unless that failed a moment ago.
    fn read_again(&mut self, read: impl FnOnce() -> Result<Read<T>, Why>) -> Result<&T, Why> {
        if let Some(why) = self.lately() {
            return Err(why);
        }
        match read() {
            Ok(read) => {
                self.failed = None;
                Ok(&self.read.insert(read).what)
            }
            Err(why) => {
                self.failed = Some((Instant::now(), why));
                Err(why)
            }
        }
    }
}

/// How long an answer of these cache directives is kept (RFC 9111 §5.2.2),
/// less the `age` it had in another's cache (§4.2.3).
fn kept_for(directives: Option<&str>, age: Option<&str>) -> Duration {
    let said = directives.unwrap_or_default().to_ascii_lowercase();
    let mut each = said.split(',').map(str::trim);
    if each.clone().any(|d| d == "no-store" || d == "no-cache") {
        return KEPT_AT_LEAST;
    }
    each.find_map(|d| d.strip_prefix("max-age=")?.parse().ok())
        .map_or(KEPT, Duration::from_secs)
        .saturating_sub(Duration::from_secs(
            age.and_then(|age| age.trim().parse().ok()).unwrap_or(0),
        ))
        .clamp(KEPT_AT_LEAST, KEPT_AT_MOST)
}

// ---------------------------------------------------------------------------
// What a code is exchanged for
// ---------------------------------------------------------------------------

/// A token's head (RFC 7515 §4.1).
#[derive(Deserialize)]
struct Head {
    alg: String,
    kid: Option<String>,
    crit: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Each(Vec<String>),
}

/// An ID token's claims as they are written (Core §2).
#[derive(Deserialize)]
struct TokenClaims {
    iss: String,
    sub: String,
    aud: Audience,
    azp: Option<String>,
    exp: u64,
    iat: u64,
    nonce: Option<String>,
    preferred_username: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct Exchanged {
    id_token: String,
}

/// What a provider may say went wrong as a code is exchanged (RFC 6749 §5.2,
/// and Google's for a callback it was not told of): one of these is said, and
/// any other only by its status.
const REFUSALS: [&str; 7] = [
    "invalid_request",
    "invalid_client",
    "invalid_grant",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
    "redirect_uri_mismatch",
];

#[derive(Deserialize)]
struct Refused {
    error: String,
}

// ---------------------------------------------------------------------------
// The provider
// ---------------------------------------------------------------------------

/// A provider's keys, each by the name it is given, and where they were read.
struct Keys {
    at: String,
    each: Vec<(Option<String>, Key)>,
}

/// What a token says by a key that is none of its provider's.
const UNKNOWN: Why = Why::Is("a token names a key its provider does not publish");

/// **An OpenID provider at its own origin.**
pub(crate) struct Oidc {
    settings: Settings,
    /// On this machine, where a development deployment alone names one.
    is_here: bool,
    roots: Roots,
    at_issuer: Client,
    known: RwLock<Known>,
    endpoints: Mutex<Kept<Endpoints>>,
    keys: Mutex<Kept<Keys>>,
    waiting: AtomicUsize,
}

impl Oidc {
    /// The provider `said` names. Nothing is asked of it yet.
    pub(crate) fn stated(deployment: &Deployment, said: Said<'_>) -> Result<Oidc, String> {
        let settings = Settings::stated(said)?;
        let issuers = Deployment {
            development: true,
            origin: origin_of(&settings.issuer).to_string(),
            session_keys: None,
        };
        let is_here = deployment.development && deployment.loopback() && issuers.loopback();
        let roots = Roots::platform().map_err(|why| format!("PW_IDENTITY is `{OIDC}`: {why}"))?;
        Oidc::of(settings, is_here, roots)
    }

    /// The provider of `settings`, whose certificate one of `roots` signs.
    pub(crate) fn of(settings: Settings, is_here: bool, roots: Roots) -> Result<Oidc, String> {
        let grant = granted(is_here, &[&settings.issuer])
            .map_err(|why| format!("PW_OIDC_ISSUER is no provider's address: {why}"))?;
        let at_issuer = Client::new(grant, roots.clone()).map_err(|why| why.to_string())?;
        let known = Known::untold(&settings.issuer);
        Ok(Oidc {
            settings,
            is_here,
            roots,
            at_issuer,
            known: RwLock::new(known),
            endpoints: Mutex::default(),
            keys: Mutex::default(),
            waiting: AtomicUsize::new(0),
        })
    }

    /// **Where the provider is spoken to**, asked where what is kept is too
    /// old. One that does not answer is spoken to where it was: an address
    /// says nothing of who anyone is. One that answers, and with what is not
    /// taken, is not, nor once it says nothing after that: where it was is no
    /// longer what it says of itself.
    fn endpoints(&self) -> Result<Endpoints, Why> {
        let mut kept = self.endpoints.lock().expect("the provider's endpoints");
        if let Some(read) = kept.read.as_ref().filter(|read| read.is_kept()) {
            return Ok(read.what.clone());
        }
        let is_asked = kept.lately().is_none();
        let why = match kept.read_again(|| self.described()) {
            Ok(read) => return Ok(read.clone()),
            Err(why) => why,
        };
        match &kept.read {
            Some(old) if why.is_silence() => {
                if is_asked {
                    say(&format!(
                        "the sign-in provider is spoken to where it was: {why}"
                    ));
                }
                Ok(old.what.clone())
            }
            _ => {
                kept.read = None;
                Err(why)
            }
        }
    }

    /// Whether where it is spoken to is known, and no older than it may be:
    /// told without waiting for whoever asks it.
    fn is_described(&self) -> bool {
        let known = self.known.read().expect("what is known");
        known.told.is_some_and(|(at, keep)| at.elapsed() < keep)
    }

    fn described(&self) -> Result<Read<Endpoints>, Why> {
        const WHAT: &str = "the provider's description";
        let issuer = self.settings.issuer.trim_end_matches('/');
        let at = format!("{issuer}/.well-known/openid-configuration");
        let answer = got(&self.at_issuer, &at, WHAT)?;
        let said: Description = read_as(answer.body(), WHAT)?;
        // Or it is another's (Discovery §4.3).
        if said.issuer != self.settings.issuer {
            return Err(Why::Is("the provider's description is of another issuer"));
        }
        let named = [
            &*said.authorization_endpoint,
            &said.token_endpoint,
            &said.jwks_uri,
        ];
        const NAMES: Why = Why::Is("the provider's description names an address it may not");
        if !named.into_iter().all(is_an_address) {
            return Err(NAMES);
        }
        let client = granted(self.is_here, &named)
            .and_then(|grant| Client::new(grant, self.roots.clone()))
            .map_err(|_| NAMES)?;
        let endpoints = Endpoints {
            says: says(said.token_endpoint_auth_methods_supported.as_deref())?,
            token: said.token_endpoint,
            keys: said.jwks_uri,
            client: Arc::new(client),
        };
        let read = Read::new(endpoints, &answer);
        *self.known.write().expect("what is known") = Known {
            told: Some((read.at, read.keep)),
            authorization: said.authorization_endpoint,
            makes_accounts: said.prompt_values_supported.iter().any(|p| p == "create"),
            names_itself: said.authorization_response_iss_parameter_supported,
        };
        Ok(read)
    }

    /// **That the key a token names signed it** (RFC 7515 §4.1.4): `by` says
    /// whether one did. It is among those kept; or among those read again,
    /// where it is not there or did not sign it: a provider changes its keys,
    /// and may give the new one the old one's name, or none. None is believed
    /// past the time the provider gave it, or once it says that its keys are
    /// at another address.
    fn signed(&self, at: &Endpoints, head: &Head, by: impl Fn(&Key) -> bool) -> Result<(), Why> {
        let is_signed = |keys: &Keys| {
            let mut named = named(&keys.each, head).peekable();
            if named.peek().is_none() {
                Err(UNKNOWN)
            } else if named.any(&by) {
                Ok(())
            } else {
                Err(Why::Is("a token was not signed by its provider's key"))
            }
        };
        let mut kept = self.keys.lock().expect("the provider's keys");
        let is_its = |read: &&Read<Keys>| read.is_kept() && read.what.at == at.keys;
        if let Some(read) = kept.read.as_ref().filter(is_its) {
            let signed = is_signed(&read.what);
            if signed.is_ok() || read.is_new() {
                return signed;
            }
        }
        is_signed(kept.read_again(|| published(at))?)
    }

    /// **An ID token's claims, once its signature is the provider's** and it
    /// is for this client alone (Core §3.1.3.7). What the sign-in asked for it
    /// with, `identity::check_claims` holds it to.
    fn verified(&self, at: &Endpoints, token: &str) -> Result<Claims, Why> {
        const NO_TOKEN: Why = Why::Unread("the provider's ID token");
        let (signed, by) = token.rsplit_once('.').ok_or(NO_TOKEN)?;
        let (head, claims) = signed.split_once('.').ok_or(NO_TOKEN)?;
        let part = |text: &str| unwritten(text).ok_or(NO_TOKEN);
        let head: Head = read_as(&part(head)?, "a token's head")?;
        if head.crit.is_some() {
            return Err(Why::Is("a token's head asks for what this host lacks"));
        }
        let by = part(by)?;
        self.signed(at, &head, |key| {
            key.signed(&head.alg, signed.as_bytes(), &by)
        })?;
        self.read(read_as(&part(claims)?, "a token's claims")?)
    }

    /// A signed token's claims, held to what is this deployment's to know.
    fn read(&self, said: TokenClaims) -> Result<Claims, Why> {
        let client = &self.settings.client_id;
        let is_ours = match &said.aud {
            Audience::One(name) => name == client,
            Audience::Each(names) => names.len() == 1 && names[0] == *client,
        };
        if !is_ours || said.azp.as_ref().is_some_and(|azp| azp != client) {
            return Err(Why::Is("a token is not for this client alone"));
        }
        if said.iat > now_secs() + CLOCKS_APART {
            return Err(Why::Is("a token is from later than this machine's clock"));
        }
        // Core §2: at most 255 ASCII characters.
        if said.sub.len() > 255 || !said.sub.is_ascii() {
            return Err(Why::Is("a token's subject is none there may be"));
        }
        Ok(Claims {
            iss: self.issuer_of(said.iss),
            sub: said.sub,
            aud: vec![client.clone()],
            exp: said.exp,
            nonce: said.nonce,
            preferred_username: said.preferred_username,
            name: said.name,
        })
    }

    /// The issuer a token names: one name for Google's two.
    fn issuer_of(&self, said: String) -> String {
        let is_googles = self.settings.issuer == GOOGLE;
        if is_googles && GOOGLE.strip_prefix("https://") == Some(&said) {
            return GOOGLE.to_string();
        }
        said
    }

    fn exchanged(&self, code: &str, verifier: &str, redirect_uri: &str) -> Result<Claims, Why> {
        const WHAT: &str = "the provider's exchange";
        let at = self.endpoints()?;
        let mut form = format!(
            "grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={}",
            encode(code),
            encode(redirect_uri),
            encode(verifier)
        );
        let id = encode(&self.settings.client_id);
        let secret = encode(&self.settings.secret);
        if at.says == Says::InItsForm {
            form.push_str(&format!("&client_id={id}&client_secret={secret}"));
        }
        let mut request = Request::post(&at.token, "application/x-www-form-urlencoded", form)
            .header("accept", "application/json");
        if at.says == Says::InItsHead {
            // RFC 6749 §2.3.1: each written as a form writes it, then both.
            use base64::Engine;
            let both = base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}"));
            request = request.secret("authorization", Secret::new(format!("Basic {both}")));
        }
        let answer = at
            .client
            .send(&request)
            .map_err(|why| Why::unread(WHAT, &why))?;
        if answer.status() != 200 {
            return Err(refusal(&answer));
        }
        let exchanged: Exchanged = read_as(answer.body(), WHAT)?;
        self.verified(&at, &exchanged.id_token)
    }
}

impl Provider for Oidc {
    fn issuer(&self) -> String {
        self.settings.issuer.clone()
    }

    fn client_id(&self) -> String {
        self.settings.client_id.clone()
    }

    fn authorization_endpoint(&self) -> String {
        let known = self.known.read().expect("what is known");
        known.authorization.clone()
    }

    fn ready(&self) -> Result<(), String> {
        if self.is_described() {
            return Ok(());
        }
        self.place().map(drop)
    }

    fn place(&self) -> Result<Place<'_>, String> {
        const FULL: Why = Why::Is("as many wait for the provider as may");
        let place = Place::among(&self.waiting, WAITING).ok_or(FULL);
        place
            .and_then(|place| self.endpoints().map(|_| place))
            .map_err(|why| logged("the sign-in provider is not ready", why))
    }

    fn makes_accounts(&self) -> bool {
        self.known.read().expect("what is known").makes_accounts
    }

    fn names_itself(&self) -> bool {
        self.known.read().expect("what is known").names_itself
    }

    fn exchange(&self, code: &str, verifier: &str, redirect_uri: &str) -> Result<Claims, String> {
        self.exchanged(code, verifier, redirect_uri)
            .map_err(|why| logged("a sign-in's code was not exchanged", why))
    }
}

/// `why`, said in the log, which its type lets it be: whoever runs this
/// deployment is the one who can put it right.
fn logged(what: &str, why: Why) -> String {
    say(&format!("{what}: {why}"));
    why.to_string()
}

/// How this client says who it is, of the ways a provider takes.
fn says(ways: Option<&[String]>) -> Result<Says, Why> {
    let takes = |way: &str| ways.is_some_and(|ways| ways.iter().any(|w| w == way));
    if ways.is_none() || takes("client_secret_basic") {
        Ok(Says::InItsHead)
    } else if takes("client_secret_post") {
        Ok(Says::InItsForm)
    } else {
        Err(Why::Is("the provider takes no client's secret"))
    }
}

/// The keys a provider publishes, of the kinds believed.
fn published(at: &Endpoints) -> Result<Read<Keys>, Why> {
    const WHAT: &str = "the provider's keys";
    let answer = got(&at.client, &at.keys, WHAT)?;
    let published: Published = read_as(answer.body(), WHAT)?;
    let each = published
        .keys
        .into_iter()
        .filter_map(|key| serde_json::from_value::<Written>(key).ok())
        .filter_map(|written| Some((written.kid.clone(), written.key()?)))
        .collect();
    let at = at.keys.clone();
    Ok(Read::new(Keys { at, each }, &answer))
}

/// The keys a token's head names among `keys`: names should differ, and need
/// not (RFC 7517 §4.5). Where it names none, the only one there is.
fn named<'a>(keys: &'a [(Option<String>, Key)], head: &'a Head) -> impl Iterator<Item = &'a Key> {
    let is_named = |name: &Option<String>| match head.kid {
        Some(_) => *name == head.kid,
        None => keys.len() == 1,
    };
    let named = keys.iter().filter(move |(name, _)| is_named(name));
    named.map(|(_, key)| key)
}

/// Why a code was not exchanged: an error the protocol names, or its status.
fn refusal(answer: &Answer) -> Why {
    let said = serde_json::from_slice::<Refused>(answer.body());
    let named = said.ok().and_then(|said| {
        let mut named = REFUSALS.into_iter();
        named.find(|refusal| *refusal == said.error)
    });
    named.map_or(
        Why::Answered("the provider's exchange", answer.status()),
        Why::Refused,
    )
}

/// What is published at `at`, whole.
fn got(client: &Client, at: &str, what: &'static str) -> Result<Answer, Why> {
    let request = Request::get(at).header("accept", "application/json");
    let answer = client
        .send(&request)
        .map_err(|why| Why::unread(what, &why))?;
    match answer.status() {
        200 => Ok(answer),
        status => Err(Why::Answered(what, status)),
    }
}

/// `body` read as a `T`, or that it is none.
fn read_as<T: serde::de::DeserializeOwned>(body: &[u8], what: &'static str) -> Result<T, Why> {
    serde_json::from_slice(body).map_err(|_| Why::Unread(what))
}

/// Base64url without padding, read back; `None` for anything else.
fn unwritten(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text)
        .ok()
}

/// Whether `url` is written as an address is (RFC 3986 §2), and names no part
/// of what is there (RFC 6749 §3.1): a browser is sent to one of these, in a
/// header.
fn is_an_address(url: &str) -> bool {
    url.bytes()
        .all(|byte| byte.is_ascii_graphic() && !b"\"<>\\^`{|}#".contains(&byte))
}

/// The origin of an address, which a grant is of.
fn origin_of(url: &str) -> &str {
    let after = url.find("://").map_or(0, |at| at + 3);
    let end = url[after..].find(['/', '?', '#']);
    end.map_or(url, |at| &url[..after + at])
}

/// A grant of the origins of `urls`: on the public internet over https; or
/// on this machine, for a provider that is here.
fn granted(is_here: bool, urls: &[&str]) -> Result<Grant, outbound::Error> {
    urls.iter().try_fold(Grant::none(), |grant, url| {
        if is_here {
            grant.development(origin_of(url))
        } else {
            grant.public(origin_of(url))
        }
    })
}

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;

#[cfg(test)]
impl Oidc {
    /// What is kept, as it is `by` later.
    pub(crate) fn later(&self, by: Duration) {
        let earlier = |at: &mut Instant| *at = at.checked_sub(by).expect("this machine's uptime");
        let (mut endpoints, mut keys) = (
            self.endpoints.lock().expect("endpoints"),
            self.keys.lock().expect("keys"),
        );
        endpoints.read.iter_mut().for_each(|r| earlier(&mut r.at));
        endpoints.failed.iter_mut().for_each(|f| earlier(&mut f.0));
        keys.read.iter_mut().for_each(|r| earlier(&mut r.at));
        keys.failed.iter_mut().for_each(|f| earlier(&mut f.0));
        let mut known = self.known.write().expect("known");
        known.told.iter_mut().for_each(|told| earlier(&mut told.0));
    }

    /// Nothing kept, as in a process that has just started.
    pub(crate) fn forget(&self) {
        *self.endpoints.lock().expect("endpoints") = Kept::default();
        *self.keys.lock().expect("keys") = Kept::default();
        *self.known.write().expect("known") = Known::untold(&self.settings.issuer);
    }
}
