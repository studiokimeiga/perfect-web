//! **Who a request is, and what `requires` is told** (track `identity`,
//! `docs/PARALLEL.md`, ADR-0253, ADR-0258).
//!
//! The identity track owns this module: sign-up, sign-in and sign-out, a
//! session's principal, the session cookie, the check that a command comes
//! from the page's own origin, and the `requires` evaluator. `main.rs` reaches
//! it only at lines marked `TRACK SEAM (identity)`.
//!
//! **What Pleris owns, and what a deployment owns** (ADR-0258). Pleris is not
//! an identity provider (the charter). It owns the relying party's half of an
//! OpenID Connect authorization code flow with PKCE: the `state`, the
//! `nonce` and the code verifier, the callback and its checks, the session it
//! opens, the cookie that carries it, and what `requires` is told. A
//! deployment owns the provider, behind [`Provider`]: where a browser is sent
//! to sign in, and the exchange of a code for an ID token's verified claims.
//!
//! A deployment names its provider (`oidc.rs`, ADR-0450). Two more are here,
//! and both are for development only:
//! - **[`Mode::Guest`]**, the model this server held before the track: every
//!   session is its own guest principal, so every session is `SignedIn`.
//!   The store and the feed's existing tests run on it.
//! - **The development provider** (`accounts.rs`), served by this server at
//!   `/dev-idp/…` as an external provider would be. It refuses to start
//!   outside a development deployment on a loopback origin.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pw_host::engine::{HostFn, Val};

use crate::oidc::{OIDC, Oidc};

// ---------------------------------------------------------------------------
// The deployment
// ---------------------------------------------------------------------------

/// Whether `text` is a host and, where it says one, a port: a name as an
/// address has it (`xn--…` where it is written in another script), or an
/// address of its own.
fn is_authority(text: &str) -> bool {
    let is_port =
        |port: &str| port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok();
    if let Some((address, rest)) = text.strip_prefix('[').and_then(|v6| v6.split_once(']')) {
        return address.parse::<std::net::Ipv6Addr>().is_ok()
            && (rest.is_empty() || rest.strip_prefix(':').is_some_and(is_port));
    }
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };
    let is_in_a_name = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_');
    !host.is_empty() && host.bytes().all(is_in_a_name) && port.is_none_or(is_port)
}

/// **What the deployment says it is**: development or not, and the origin
/// its pages are served from. A cookie is `Secure` unless that origin is a
/// loopback one, and a development provider runs only on one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub development: bool,
    /// `scheme://host[:port]`, no path: `http://127.0.0.1:3143`.
    pub origin: String,
    /// What it signs its sessions with, where it was given keys.
    pub session_keys: Option<SessionKeys>,
}

impl Deployment {
    /// A development deployment on this machine, at `port`.
    #[cfg(test)]
    pub fn development(port: u16) -> Deployment {
        Deployment {
            development: true,
            origin: format!("http://127.0.0.1:{port}"),
            session_keys: None,
        }
    }

    /// **The deployment the environment states.** `PW_DEPLOYMENT` is
    /// `development` (or unset: this binary is the development server) or
    /// `production`; `PW_ORIGIN` is the public origin, by default this
    /// machine's at `port`; `PW_SESSION_KEYS` is what it signs its sessions
    /// with ([`SessionKeys::read`]). Anything else is refused, not guessed.
    pub fn from_env(port: u16) -> Result<Deployment, String> {
        Deployment::stated(port, |name| std::env::var(name))
    }

    /// The deployment that what `said` answers by name states, as
    /// [`Deployment::from_env`] reads it. An empty answer states nothing, but
    /// what the deployment is: one that was to be said, and was not, is no
    /// development server.
    fn stated(
        port: u16,
        said: impl Fn(&str) -> Result<String, std::env::VarError>,
    ) -> Result<Deployment, String> {
        let read = |name: &str| match said(name) {
            Ok(value) => Ok(Some(value)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(std::env::VarError::NotUnicode(_)) => Err(format!("{name} is no text")),
        };
        let development = match read("PW_DEPLOYMENT")?.as_deref() {
            None | Some("development") => true,
            Some("production") => false,
            Some(other) => {
                return Err(format!(
                    "PW_DEPLOYMENT is `{other}`: it is `development` or `production`"
                ));
            }
        };
        let origin = match read("PW_ORIGIN")? {
            Some(o) if !o.is_empty() => Deployment::origin_checked(&o)?,
            _ => format!("http://127.0.0.1:{port}"),
        };
        let session_keys = match said("PW_SESSION_KEYS") {
            Ok(keys) if !keys.is_empty() => Some(SessionKeys::read(&keys)?),
            Err(std::env::VarError::NotUnicode(_)) => return Err(SessionKeys::unread()),
            _ => None,
        };
        Ok(Deployment {
            development,
            origin,
            session_keys,
        })
    }

    /// **Its cookies**: `__Host-` ones whose sessions it signs where they
    /// are `Secure`, plain ones on plain HTTP on this machine. A deployment
    /// anyone else can reach is refused without a key: one made here would
    /// sign everyone out at each restart, and be another at each host. On
    /// this machine over HTTPS, one is made for this process alone. Nor is a
    /// production deployment served plain ones: its origin was not stated.
    pub fn cookies(&self) -> Result<Cookies, String> {
        if !self.secure_cookies() {
            return match self.development {
                true => Ok(Cookies::plain()),
                false => Err(format!(
                    "a production deployment is not at `{}`: PW_ORIGIN is its public origin",
                    self.origin
                )),
            };
        }
        match self.session_keys {
            Some(keys) => Ok(Cookies::signed(keys)),
            None if self.development && self.loopback() => Ok(Cookies::signed(SessionKeys::made())),
            None => Err(format!(
                "`{}` signs its visitors' sessions, and PW_SESSION_KEYS gives it no key: {}",
                self.origin,
                SessionKeys::FORM
            )),
        }
    }

    /// **`PW_ORIGIN`, read as an origin**: `http` or `https`, a host and a
    /// port, a trailing `/` dropped. Since ADR-0311 also nothing after them,
    /// as the URL Standard's tuple origin has nothing after them: a path, a
    /// query, a fragment or credentials would be written into every absolute
    /// address made with it, a page's canonical address among them.
    pub fn origin_checked(origin: &str) -> Result<String, String> {
        let origin = origin.trim_end_matches('/').to_string();
        if !(origin.starts_with("http://") || origin.starts_with("https://")) {
            return Err(format!("PW_ORIGIN `{origin}` is not an http(s) origin"));
        }
        let authority = origin.split_once("://").map_or("", |(_, rest)| rest);
        if !is_authority(authority) {
            return Err(format!(
                "PW_ORIGIN `{origin}` is not an origin: a scheme, a host and a port, and \
                 nothing after them"
            ));
        }
        Ok(origin)
    }

    /// The origin's host, without its scheme or port.
    fn host(&self) -> &str {
        let rest = self
            .origin
            .split_once("://")
            .map(|(_, r)| r)
            .unwrap_or(&self.origin);
        let authority = rest.split('/').next().unwrap_or(rest);
        if let Some(v6) = authority.strip_prefix('[') {
            return v6.split(']').next().unwrap_or(v6);
        }
        authority.split(':').next().unwrap_or(authority)
    }

    /// **Is the origin this machine's?** `localhost`, a name under
    /// `.localhost`, `127.0.0.1` or `::1` (RFC 6761 §6.3 reserves
    /// `localhost` for the loopback).
    pub fn loopback(&self) -> bool {
        let host = self.host().to_ascii_lowercase();
        host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" || host == "::1"
    }

    /// **Does a cookie need `Secure`?** Everywhere but a plain-HTTP origin on
    /// this machine, where a browser could not be sent one back.
    pub fn secure_cookies(&self) -> bool {
        self.origin.starts_with("https://") || !self.loopback()
    }
}

// ---------------------------------------------------------------------------
// Cookies and ids
// ---------------------------------------------------------------------------

/// The session cookie's name where cookies are not `Secure` ([`Cookies`]).
pub const SESSION_COOKIE: &str = "pw-session";
/// The cookie binding a sign-in in flight to the browser that started it,
/// where cookies are not `Secure`.
const SIGN_IN_COOKIE: &str = "pw-sign-in";

/// **A key this deployment signs session ids with**: 256 bits, shown to no
/// one (its `Debug` says only that it is one).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SessionKey([u8; 32]);

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionKey(..)")
    }
}

impl SessionKey {
    /// `id`'s signature: HMAC-SHA256 (RFC 2104), over what it is first, so
    /// that nothing else signed with this key is ever a session.
    fn tag(&self, id: &str) -> String {
        let named = format!("pw.session.v1\0{id}");
        base64url(&crate::payments::hmac_sha256(&self.0, named.as_bytes()))
    }
}

/// **The keys a deployment signs its sessions with** (ADR-0258, amended
/// 2026-12-24): the one it signs with, and another whose sessions it takes
/// too, so that a key can be changed without signing everyone out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionKeys {
    signs: SessionKey,
    also: Option<SessionKey>,
}

impl SessionKeys {
    /// What `PW_SESSION_KEYS` is, said where it is refused.
    const FORM: &'static str = "it is the key that signs, or that one, a comma and another whose \
        sessions are taken too, each 32 random bytes in base64url without padding (43 characters)";

    /// Refused without the text given, which may be most of a key.
    fn unread() -> String {
        format!("PW_SESSION_KEYS is not read: {}", SessionKeys::FORM)
    }

    /// **The keys as a deployment states them**: the one that signs, and
    /// another it takes where there is one. A key of another length, one
    /// written twice, or one of so few different bytes that it was not made
    /// at random (32 that were have under 16 about never) is refused.
    pub fn read(stated: &str) -> Result<SessionKeys, String> {
        use base64::Engine;
        let mut keys = Vec::new();
        for key in stated.split(',') {
            let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(key.trim())
                .ok()
                .and_then(|b| <[u8; 32]>::try_from(b).ok())
                .filter(|b| b.iter().collect::<std::collections::HashSet<_>>().len() >= 16)
                .ok_or_else(SessionKeys::unread)?;
            keys.push(SessionKey(bytes));
        }
        match keys[..] {
            [signs] => Ok(SessionKeys { signs, also: None }),
            [signs, also] if signs != also => Ok(SessionKeys {
                signs,
                also: Some(also),
            }),
            _ => Err(SessionKeys::unread()),
        }
    }

    /// A key of this process's own, for as long as it runs.
    pub fn made() -> SessionKeys {
        SessionKeys {
            signs: SessionKey(random_bytes()),
            also: None,
        }
    }

    /// **A key for `what`, made from the one that signs** (ADR-0396), in
    /// hexadecimal: never one that signs a session, nor another's.
    pub(crate) fn made_for(&self, what: &str) -> String {
        let named = format!("pw.key.v1\0{what}");
        crate::payments::hmac_sha256(&self.signs.0, named.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// `id` as its cookie carries it: the id, a dot and its signature.
    fn sign(&self, id: &str) -> String {
        format!("{id}.{}", self.signs.tag(id))
    }

    /// The id `signed` carries, where one of these keys signed it, and
    /// whether that is the one that signs now.
    fn signed(&self, signed: &str) -> Option<(String, bool)> {
        let (id, tag) = signed.rsplit_once('.')?;
        let ours = |key: &SessionKey| same(tag, &key.tag(id));
        let now = ours(&self.signs);
        (now || self.also.as_ref().is_some_and(ours)).then(|| (id.to_string(), now))
    }
}

/// **The names and attributes of this process's cookies** (NEXT after L3,
/// item 2). Where they are `Secure`, each name is `__Host-` prefixed, and
/// each is set with `Path=/` and no `Domain`: a browser keeps a `__Host-`
/// cookie only where it was set so, by a secure origin, on this host
/// (RFC 6265bis-22 §4.1.3.2). No other origin can then set one this host
/// reads: not a sibling under the same site, whose `Domain` cookie a
/// browser sends this host too, nor a network attacker on plain HTTP; a
/// session or a sign-in's state such an origin chose would fix the
/// victim's session, its guest's rows, or whom a sign-in signs in. On a
/// plain-HTTP origin on this machine, where no cookie is `Secure`, browsers
/// refuse a `__Host-` cookie (Chromium and WebKit; Firefox takes one: the
/// HTTP working group's issue 2605, 2023 to 2024), and the names are plain.
///
/// Where they are `Secure`, a session's cookie also carries its id signed,
/// and no other is a session ([`session_in`]): an id is only ever one this
/// deployment made. There is no way to make `Secure` cookies without a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cookies {
    /// Whether each is `Secure`.
    pub secure: bool,
    /// The session's cookie.
    pub session: &'static str,
    /// The cookie binding a sign-in in flight to the browser that started
    /// it.
    sign_in: &'static str,
    /// The sign-in cookie's path: `/` where it is `__Host-`, which a
    /// `__Host-` cookie must be.
    sign_in_path: &'static str,
    /// What a session's id is signed with, where they are `Secure`.
    keys: Option<SessionKeys>,
}

impl Cookies {
    /// `Secure` cookies, their sessions signed with `keys`.
    pub const fn signed(keys: SessionKeys) -> Cookies {
        Cookies {
            secure: true,
            session: "__Host-pw-session",
            sign_in: "__Host-pw-sign-in",
            sign_in_path: "/",
            keys: Some(keys),
        }
    }

    /// The cookies of plain HTTP on this machine.
    pub const fn plain() -> Cookies {
        Cookies {
            secure: false,
            session: SESSION_COOKIE,
            sign_in: SIGN_IN_COOKIE,
            sign_in_path: "/sign-in",
            keys: None,
        }
    }
}

impl Default for Cookies {
    /// Plain: a server no deployment configured is a loopback one.
    fn default() -> Cookies {
        Cookies::plain()
    }
}

impl Cookies {
    /// **The cookie that names `session`**, as every response that issues
    /// one sends it (`main.rs`'s seams).
    pub fn session_line(&self, session: &str) -> String {
        let signed = self.keys.map(|keys| keys.sign(session));
        let value = signed.as_deref().unwrap_or(session);
        cookie_line(self.session, value, "/", None, self.secure)
    }
}

/// **A `Set-Cookie` line**: `HttpOnly`, so no script reads it; `SameSite=Lax`,
/// so a cross-site request carries it only on a top-level navigation by a
/// safe method (which a provider's redirect back is); and `Secure` outside
/// this machine. `max_age: Some(0)` removes it.
pub fn cookie_line(
    name: &str,
    value: &str,
    path: &str,
    max_age: Option<u64>,
    secure: bool,
) -> String {
    let mut line = format!("set-cookie: {name}={value}; Path={path}; HttpOnly; SameSite=Lax");
    if let Some(age) = max_age {
        line.push_str(&format!("; Max-Age={age}"));
    }
    if secure {
        line.push_str("; Secure");
    }
    line.push_str("\r\n");
    line
}

/// **The session a request names**: its one cookie of the session's name
/// in `cookies`, read as [`cookie`] reads one, and nothing else of the
/// request's. An empty one names none, and where this deployment signs its
/// sessions so does one it did not sign. Until 2026-11-16 the host took the
/// text after the first `pw-session=` anywhere in the request's headers: a
/// `Referer` naming a page of this origin whose query wrote it, sent before
/// the `Cookie` header as browsers send it, chose the session a request ran
/// as, and so did a cookie whose name ends in it (`xpw-session`), which a
/// sibling origin may set.
pub fn session_in(headers: &str, cookies: Cookies) -> Option<String> {
    let named = cookie(headers, cookies.session)?;
    let id = match cookies.keys {
        Some(keys) => keys.signed(&named)?.0,
        None => named,
    };
    (!id.is_empty()).then_some(id)
}

/// **Whether the session a request names is to be signed again**: it was by
/// the deployment's other key. A guest's session has no end the host knows
/// of, so unless its cookie is sent again before that key is let go, the
/// guest is a stranger to their own rows.
pub fn signs_again(headers: &str, cookies: Cookies) -> bool {
    let named = cookie(headers, cookies.session);
    let signed = named.and_then(|named| cookies.keys?.signed(&named));
    signed.is_some_and(|(_, now)| !now)
}

/// `n` bytes from the operating system's random source.
pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the operating system's random source");
    bytes
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// **A fresh session id**: 128 bits from the operating system's random
/// source (OWASP's Session Management Cheat Sheet asks at least 64 bits of
/// entropy). Until the identity track a fresh session was the process id
/// plus a counter, which the next visitor could guess.
pub fn new_session_id() -> String {
    format!("s-{}", hex(&random_bytes::<16>()))
}

/// **An unguessable token**: 256 bits, base64url without padding, 43
/// characters (RFC 7636 §4.1's code verifier is exactly this).
pub fn token() -> String {
    base64url(&random_bytes::<32>())
}

/// Base64url without padding (RFC 4648 §5), as RFC 7636 §3 defines it.
pub fn base64url(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// **PKCE's S256** (RFC 7636 §4.2):
/// `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`.
pub fn s256(verifier: &str) -> String {
    use sha2::Digest;
    base64url(&sha2::Sha256::digest(verifier.as_bytes()))
}

/// Two secrets compared in time that does not depend on where they differ.
pub(crate) fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// RFC 7636 §4.1: 43 to 128 unreserved characters.
pub(crate) fn is_verifier(v: &str) -> bool {
    (43..=128).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Principals
// ---------------------------------------------------------------------------

/// **Who a session is** (ADR-0258): the user a provider vouched for. Its
/// `user` is the program's `UserId`: an account's ([`provider_user`]) or a
/// guest's ([`guest_user`]), which are never one another's.
#[derive(Clone, PartialEq, Eq)]
pub struct Principal {
    pub user: String,
    pub handle: String,
    pub name: String,
    /// The provider's issuer, or `guest`.
    pub issuer: String,
}

/// Authority failures contain no session, principal, generation or source
/// error payload. Only this bounded category may cross into diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthorityError {
    NotBrowserActor,
    NotBrowserReader,
    NotBrowserAdmission,
    Superseded,
    MissingPlatformContext,
    MissingPlatformBinding,
    SourceUnavailable,
    Changed,
    ChangedBeforeCommit,
}

impl std::fmt::Display for AuthorityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotBrowserActor => "a platform principal is not a browser command actor",
            Self::NotBrowserReader => "a platform principal is not a browser reader",
            Self::NotBrowserAdmission => "a platform principal is not a browser admission",
            Self::Superseded => "session admission was superseded",
            Self::MissingPlatformContext => "platform invocation has no on-behalf principal",
            Self::MissingPlatformBinding => "platform invocation principal is no longer held",
            Self::SourceUnavailable => "session authority source is unavailable",
            Self::Changed => "session authority changed; command outcome may have committed",
            Self::ChangedBeforeCommit => "session authority changed before commit",
        })
    }
}

impl From<AuthorityError> for String {
    fn from(error: AuthorityError) -> Self {
        error.to_string()
    }
}

/// A server-side actor generation, never a browser value or a bearer token.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SessionIdentity {
    pub(crate) principal: Principal,
    pub(crate) epoch: [u8; 16],
}

/// The reader a document binds. Anonymous is explicit; absence of a binding
/// must never be silently interpreted as an anonymous reader after revocation.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ReaderIdentity {
    Guest,
    Anonymous,
    Account(SessionIdentity),
}

impl ReaderIdentity {
    /// One private-partition field: the session's digest
    /// ([`PARTITION_DOMAIN`]), in hex, so a caller's delimiters cannot add a
    /// query-key field or alias another generation. Version 2 (track
    /// `data-path`, the integrator's ruling of 2026-11-02): version 1 held
    /// the cookie's bytes in hex, which an interaction's record keeps.
    pub(crate) fn partition(&self, session: &str) -> String {
        let reader = match self {
            Self::Guest => "g".to_string(),
            Self::Anonymous => "n".to_string(),
            Self::Account(identity) => format!("a:{}", hex(&identity.epoch)),
        };
        format!("v2:{}:{reader}", session_field(PARTITION_DOMAIN, session))
    }
}

// Diagnostics must not turn admission state into another private delivery
// channel. These values retain full equality and authority semantics, while
// Debug exposes only their kind, never cookie, principal or generation bytes.
impl std::fmt::Debug for Principal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Principal").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SessionIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionIdentity").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for ReaderIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Guest => "Guest",
            Self::Anonymous => "Anonymous",
            Self::Account(_) => "Account([redacted])",
        })
    }
}

impl std::fmt::Debug for CommandActor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandActor")
            .field("reader", &self.reader)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Held").finish_non_exhaustive()
    }
}

/// **What each digest of a session is taken for** (track `data-path`, the
/// integrator's rulings of 2026-11-02: nothing stored, shown or logged is
/// made from the raw session cookie). Each use its own domain, so no value
/// the host keeps for one use equals another's: a guest's id, the hash a
/// session and a sign-in are kept by, an interaction's record's key, a
/// private cache's partition, a state row's key, a log's name for a session,
/// and the handle a program holds its session by.
pub(crate) const GUEST_DOMAIN: &str = "pw-guest-v1:";
pub(crate) const PROVIDER_DOMAIN: &str = "pw-account-v1:";
pub(crate) const KEPT_DOMAIN: &str = "pw-kept-v1:";
pub(crate) const INTERACTION_DOMAIN: &str = "pw-interaction-v1:";
pub(crate) const PARTITION_DOMAIN: &str = "pw-partition-v1:";
pub(crate) const STATE_DOMAIN: &str = "pw-state-v1:";
pub(crate) const LOG_DOMAIN: &str = "pw-log-v1:";
pub(crate) const HANDLE_DOMAIN: &str = "pw-handle-v1:";

/// **A one-way, domain-separated digest of a session**, or of another
/// secret the host keeps by its digest: SHA-256 over `domain` and the
/// secret (the integrator's rulings of 2026-11-02). The one way the host
/// makes anything it stores, shows or logs of a session: from the digest
/// no one recovers the session, and no digest of one use is another's.
pub(crate) fn session_digest(domain: &str, secret: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(format!("{domain}{secret}").as_bytes()).into()
}

/// **[`session_digest`] in hex**, as the host writes it into a key.
pub(crate) fn session_field(domain: &str, session: &str) -> String {
    hex(&session_digest(domain, session))
}

/// **An interaction's record's key** (ADR-0325): the session's digest, the
/// command and the interaction (the integrator's ruling of 2026-11-02, on
/// the PostgreSQL layer's review). Until then the key began with the session
/// itself, the cookie, which the records keep a day where a database reader
/// read it and took the session over. A record keyed by a cookie before is
/// no longer recalled.
pub(crate) fn interaction_key(session: &str, command: &str, interaction: &str) -> String {
    format!(
        "{}\u{1f}{command}\u{1f}{interaction}",
        session_field(INTERACTION_DOMAIN, session)
    )
}

/// **The session as a program holds it**: what `current_session()` answers,
/// the session's digest in [`HANDLE_DOMAIN`], never the cookie (track
/// `data-path`, the integrator's ruling of 2026-11-02). Whatever a program
/// makes of its session (a query's key, an event's or an invalidation's
/// argument, a row it keys by it) is made of this, and so is what the host
/// keys by the session for it (a cart's owner where the program keys its
/// cart by the session, an entry's partition). Until then a program was
/// handed the cookie, and the feed's `follow` wrote it into the outbox's
/// invalidations on PostgreSQL. An operation a program hands its handle to
/// answers for the request's session alone (`data::Requested`).
pub(crate) fn session_handle(session: &str) -> String {
    session_field(HANDLE_DOMAIN, session)
}

/// **A guest's user id**: `u-` and 128 bits, in hex, of SHA-256 over
/// [`GUEST_DOMAIN`] and its session (track `data-path`, the integrator's
/// ruling 1 of 2026-11-02). The guest model's guest is this user, and so is
/// a signed-out reader. Until then it was `u-` and the session itself, the
/// `pw-session` cookie's value: a credential, handed to every program, page
/// and table that saw a guest's id (a row's author, a scheduled run's user,
/// a payment's owner). The digest is one way: from the id no one recovers
/// the session, or makes the id of a session they do not hold.
pub fn guest_user(session: &str) -> String {
    let digest = session_digest(GUEST_DOMAIN, session);
    format!("u-{}", hex(&digest[..16]))
}

/// What an account's user id begins with, which no guest's does.
pub(crate) const BY_PROVIDER: &str = "a-";

/// **An account's user id** (ADR-0258, amended 2026-12-24): `a-` and 128
/// bits, in hex, of SHA-256 over [`PROVIDER_DOMAIN`], its provider's issuer
/// and its `sub`. A `sub` is a "locally unique and never reassigned
/// identifier within the Issuer" (OpenID Connect Core §2): it says nothing
/// across two, and nothing of the ids this host makes. Until then the `sub`
/// was the user id itself, so one written as a guest's id was that guest,
/// and held its rows. The issuer's length comes first, so that no other
/// issuer and `sub` are written alike.
pub fn provider_user(issuer: &str, sub: &str) -> String {
    let named = format!("{}:{issuer}{sub}", issuer.len());
    let digest = session_digest(PROVIDER_DOMAIN, &named);
    format!("{BY_PROVIDER}{}", hex(&digest[..16]))
}

/// Whether what a provider gives as a username or a name is an address or a
/// telephone number of its reader's: some do (Microsoft Entra's username may
/// be any of the three), and either is what other readers are shown. An `@` is
/// one however wide, and a number may be written with words beside it.
fn is_an_address(name: &str) -> bool {
    let name = name.trim_start();
    name.contains(['@', '\u{fe6b}', '\u{ff20}'])
        || name.starts_with(['+', '\u{ff0b}'])
        || name
            .get(..4)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("tel:"))
        || !name.chars().any(char::is_alphabetic)
}

/// **What a user no provider names is shown as**: the first ten digits of
/// its id, as the feed shows an author it knows no profile of
/// (`feed::user_record`).
pub(crate) fn shown(user: &str) -> String {
    user.strip_prefix("u-")
        .or_else(|| user.strip_prefix(BY_PROVIDER))
        .unwrap_or(user)
        .chars()
        .take(10)
        .collect()
}

impl Principal {
    /// **A session's own guest** (the guest model): its id, handle and name
    /// made from its session's digest ([`guest_user`]), never from the
    /// session, and named as the feed names a guest (ADR-0220).
    pub fn guest(session: &str) -> Principal {
        let user = guest_user(session);
        let shown = shown(&user);
        Principal {
            handle: format!("@{shown}"),
            name: format!("Guest {shown}"),
            user,
            issuer: "guest".to_string(),
        }
    }

    pub fn is_guest(&self) -> bool {
        self.issuer == "guest"
    }
}

/// **A session's two tickets as this host holds them** (ADR-0389, amended
/// 2026-11-02): each an opaque token, replaced when it moves. `authority`
/// moves when this host opens, closes or expires the session; `written`
/// moves at every write of its copy here, an admission's too. A live
/// snapshot keeps its tokens, so a replaced token's address is never reused
/// (no ABA). Until 2026-11-02 there was one ticket, and every admission
/// moved it: of two admissions of one session whose reads overlapped, the
/// second to end was refused `Superseded`.
#[derive(Clone)]
struct Revision {
    authority: Arc<()>,
    written: Arc<()>,
}

impl Revision {
    fn new() -> Revision {
        Revision {
            authority: Arc::new(()),
            written: Arc::new(()),
        }
    }
}

type AdmissionClock = Mutex<Revision>;

/// **How many times one admission reads its session** (ADR-0389, amended
/// 2026-11-02) when this host opens, closes or expires that session during
/// each read: a read it overtook may predate it, so it is read again, and
/// past this bound the request is refused `Superseded`. A session is opened
/// once and closed once, so a real request reads at most twice.
pub(crate) const ADMISSION_READS: usize = 3;

#[derive(Default)]
struct PrincipalsInner {
    /// The accounts model: a session is signed in only where a sign-in put
    /// it in `sessions`. Otherwise every session is its own guest.
    accounts: AtomicBool,
    /// No one signs in here, so no session is anyone's, whatever a database
    /// another deployment used still keeps.
    signs_no_one_in: AtomicBool,
    sessions: RwLock<HashMap<String, Held>>,
    // Weak per-session tickets: unrelated admissions cannot suppress a
    // revocation. A live old reader retains its opaque token, preventing ABA.
    revisions: Mutex<HashMap<String, Weak<AdmissionClock>>>,
    // Separate authority gates; acquisition order is gate, sessions, ticket.
    gates: Mutex<HashMap<String, Weak<RwLock<()>>>>,
    /// TRACK SEAM (second-host): **where sessions are kept beyond this
    /// host's memory** (ADR-0369), the database the hosts share, where the
    /// data layer has one. `sessions` is then each request's copy of it.
    kept: OnceLock<Arc<dyn Kept>>,
    /// TRACK SEAM (second-host): **how long a session lives**, idle and in
    /// all (the integrator's ruling 2 of 2026-10-20 on this track), as the
    /// deployment states them.
    lifetimes: RwLock<SessionLifetimes>,
    /// **The platform's record of accounts** (track `data-path`, the
    /// integrator's ruling 2 of 2026-11-02): each user a sign-in here signed
    /// in to an account, by their id, as their provider last vouched for
    /// them. Kept past a sign-out: the account is still theirs. No guest is
    /// in it (no sign-in opens one), and no session the platform opens on a
    /// reader's behalf ([`Principals::on_behalf`] signs no one in). What
    /// `context.account_of` answers a command the platform runs on a
    /// reader's behalf ([`Principals::account`]).
    accounts_known: RwLock<HashMap<String, Principal>>,
}

/// **A session's principal as this host holds it**, and when it was opened
/// and last used here, by which a session in this host's memory alone
/// expires (ADR-0369). Where sessions are kept beyond the host, the
/// database's clock decides, and this is each request's copy.
struct Held {
    principal: Principal,
    epoch: [u8; 16],
    opened: std::time::Instant,
    /// Milliseconds after `opened` it was last used.
    seen: std::sync::atomic::AtomicU64,
}

impl Held {
    fn new(principal: Principal, epoch: [u8; 16]) -> Held {
        Held {
            principal,
            epoch,
            opened: std::time::Instant::now(),
            seen: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Past its lifetime, or idle past its idle time, now.
    fn expired(&self, lifetimes: &SessionLifetimes) -> bool {
        let age = self.opened.elapsed();
        let seen = Duration::from_millis(self.seen.load(Ordering::SeqCst));
        age > lifetimes.absolute || age.saturating_sub(seen) > lifetimes.idle
    }

    /// Used now.
    fn touch(&self) {
        let age = u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.seen.store(age, Ordering::SeqCst);
    }
}

impl std::fmt::Debug for PrincipalsInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrincipalsInner")
            .field("accounts", &self.accounts)
            .field("sessions", &"[redacted]")
            .field("kept", &self.kept.get().is_some())
            .field("lifetimes", &self.lifetimes)
            .finish()
    }
}

// ---------------------------------------------------------------------------
// TRACK SEAM (second-host): how long a session lives
// ---------------------------------------------------------------------------

/// **How long a session lives** (the integrator's ruling 2 of 2026-10-20 on
/// track second-host; OWASP's Session Management Cheat Sheet asks both): an
/// idle timeout, past which a session unused is signed out, and an absolute
/// lifetime, past which it is signed out however it is used. A deployment's
/// settings (`PW_SESSION_IDLE`, `PW_SESSION_LIFETIME`, whole seconds),
/// [`SessionLifetimes::default`]'s where it says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionLifetimes {
    pub(crate) idle: Duration,
    pub(crate) absolute: Duration,
}

/// A day.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

impl Default for SessionLifetimes {
    /// Fourteen days idle and sixty in all, as the integrator ruled.
    fn default() -> SessionLifetimes {
        SessionLifetimes {
            idle: DAY * 14,
            absolute: DAY * 60,
        }
    }
}

/// The longest a session may be said to live, in seconds: a database counts
/// back from now by it, and has no date for any count at all.
const A_CENTURY: u64 = 100 * 365 * 86_400;

impl SessionLifetimes {
    /// **The lifetimes as the deployment states them**: `idle`, the value
    /// of `PW_SESSION_IDLE`, and `absolute`, of `PW_SESSION_LIFETIME`, each
    /// whole seconds, one at least, and its default where unset or empty.
    /// Anything else is refused, by name, so a host does not start on a
    /// setting it cannot read (as `PW_RENDER_SEATS` is).
    pub(crate) fn stated(
        idle: Option<&str>,
        absolute: Option<&str>,
    ) -> Result<SessionLifetimes, String> {
        let mut stated = SessionLifetimes::default();
        for (name, value, into) in [
            ("PW_SESSION_IDLE", idle, &mut stated.idle),
            ("PW_SESSION_LIFETIME", absolute, &mut stated.absolute),
        ] {
            if let Some(v) = value.filter(|v| !v.is_empty()) {
                *into = match v.parse::<u64>() {
                    Ok(n) if (1..=A_CENTURY).contains(&n) => Duration::from_secs(n),
                    _ => {
                        return Err(format!(
                            "{name}={v} is not a count of seconds, one at least and a hundred \
                             years at most"
                        ));
                    }
                };
            }
        }
        Ok(stated)
    }
}

// ---------------------------------------------------------------------------
// TRACK SEAM (second-host): sessions kept where the hosts share them
// ---------------------------------------------------------------------------

/// **A secret as it is kept**: its SHA-256, never the secret (ADR-0369). A
/// session's id (128 bits from the operating system) and a sign-in's state
/// (256) are past any guess, so a fast hash is enough: a copy of what is
/// kept opens no session and completes no sign-in. A password, which a
/// person chose, is the slow hash's (ADR-0258's Argon2id). Taken in its own
/// domain since 2026-11-02 ([`KEPT_DOMAIN`], track `data-path`), as every
/// digest of a session is: a session kept before is signed out once.
pub(crate) fn kept_hash(secret: &str) -> Vec<u8> {
    session_digest(KEPT_DOMAIN, secret).to_vec()
}

/// **Where a deployment keeps its sessions and its sign-ins under way**
/// beyond one host's memory (ADR-0369, track `second-host`): the database
/// its hosts share, so that a host restarted, or another one, knows the
/// reader a sign-in made, and a sign-in begun on one host completes on
/// another. Each by its secret's [`kept_hash`].
pub(crate) trait Kept: Send + Sync {
    /// The principal of the session whose id hashes to `hash`, or none: none
    /// past `lifetimes` (the database's clock). An admission's read, which
    /// waits on no session lock: its use is recorded, and a session past its
    /// lifetimes signed out where it is kept, when that is due and nobody
    /// holds the session's lock (ADR-0389, amended 2026-11-02).
    fn session(
        &self,
        hash: &[u8],
        lifetimes: &SessionLifetimes,
    ) -> Result<Option<SessionIdentity>, String>;
    /// Current authority only: no idle touch, deletion or lifetime reset.
    fn inspect(
        &self,
        hash: &[u8],
        lifetimes: &SessionLifetimes,
    ) -> Result<Option<SessionIdentity>, String>;
    /// A session opened for `principal`, in a fresh generation.
    fn open(&self, hash: &[u8], principal: &Principal, epoch: &[u8; 16]) -> Result<(), String>;
    /// A session closed: no one from now on.
    fn close(&self, hash: &[u8]) -> Result<(), String>;
    /// A sign-in begun: its nonce and its PKCE verifier, which the token
    /// request needs as they are.
    fn begin_sign_in(&self, hash: &[u8], nonce: &str, verifier: &str) -> Result<(), String>;
    /// A sign-in's nonce and verifier, and how long ago it began, taken: it
    /// completes once.
    fn take_sign_in(&self, hash: &[u8]) -> Result<Option<(String, String, Duration)>, String>;
    /// The statements it ran, which a test counts.
    #[cfg(test)]
    fn ran(&self) -> u64 {
        0
    }
    /// A test's `step`, run after each admission read and before any write
    /// it makes, or none: two admissions' reads meet there, or another host
    /// signs the session out there. A source with no such seam ignores it.
    #[cfg(test)]
    fn after_each_read(&self, _step: Option<Arc<dyn Fn() + Send + Sync>>) {}
}

/// **A session open on a reader's behalf**, closed when it goes.
pub(crate) struct OnBehalf {
    principals: Principals,
    session: String,
}

/// **What the name of every session the platform opens on a reader's behalf
/// begins with** (NEXT 6c, step seven). Its name is no secret (a payment's
/// settling session is named by the payment, so that its interaction's
/// record keys it, ADR-0325), so no browser's session may carry it: a cookie
/// naming one is a new session of its own (`main.rs`'s `session_of`).
pub(crate) const ON_BEHALF: &str = "on-behalf:";
/// What a session that settles a payment is named after it, and then the
/// payment.
const SETTLING: &str = "payment-";

/// **The payment `session` was opened to settle**
/// ([`Principals::on_payers_behalf`]); none for any other's, a browser's
/// among them, which can name none ([`ON_BEHALF`]).
pub(crate) fn settling(session: &str) -> Option<&str> {
    session.strip_prefix(ON_BEHALF)?.strip_prefix(SETTLING)
}

/// What the session an operator's commands run in is named (ADR-0454).
pub(crate) const OPERATING: &str = "operator";

/// Whether `session` is the one an operator's commands run in; no browser's is.
pub(crate) fn operating(session: &str) -> bool {
    session.strip_prefix(ON_BEHALF) == Some(OPERATING)
}

impl OnBehalf {
    /// The session's name: [`ON_BEHALF`], then what it was opened for.
    pub(crate) fn session(&self) -> &str {
        &self.session
    }
}

impl Drop for OnBehalf {
    fn drop(&mut self) {
        self.principals.close(&self.session);
    }
}

/// **Each session's principal**, shared by the identity and the data layer
/// that maps a session to its user (`DataLayer::identified_by`).
#[derive(Debug, Clone, Default)]
pub struct Principals(Arc<PrincipalsInner>);

// This synchronous host already scopes render snapshots and clock reads to a
// thread. Reader bindings follow that lifetime too. Child workers must receive
// their binding explicitly; a thread-local value is never inherited by spawn.
struct InvocationReader {
    principals: Principals,
    session: String,
    reader: ReaderIdentity,
}

thread_local! {
    static INVOCATION_READERS: std::cell::RefCell<Vec<InvocationReader>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

/// Fixed authority for one browser invocation. Platform invocations never
/// manufacture this from an on-behalf cookie.
#[derive(Clone)]
pub(crate) struct CommandActor {
    pub(crate) reader: ReaderIdentity,
    session: String,
    principals: Principals,
}

impl CommandActor {
    pub(crate) fn hash(&self) -> Vec<u8> {
        kept_hash(&self.session)
    }
    pub(crate) fn lifetimes(&self) -> SessionLifetimes {
        self.principals.lifetimes()
    }
    pub(crate) fn is_local(&self) -> bool {
        self.has_no_session() || self.principals.kept().is_none()
    }
    /// **Whether no session decides who this is**: a guest's reader, and
    /// anyone where no one signs in. No session can be opened or closed under
    /// its command, so a layer that keeps sessions has none to hold it to.
    pub(crate) fn has_no_session(&self) -> bool {
        matches!(self.reader, ReaderIdentity::Guest) || self.principals.signs_no_one_in()
    }
    pub(crate) fn belongs_to(&self, source: &Arc<dyn Kept>) -> bool {
        self.principals
            .kept()
            .is_some_and(|own| Arc::ptr_eq(&own, source))
    }
    pub(crate) fn ensure_current(&self) -> Result<(), AuthorityError> {
        match self.principals.inspect_reader(&self.session) {
            Ok(current) if current == self.reader => Ok(()),
            Ok(_) => Err(AuthorityError::Changed),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn ensure_local_current(&self) -> Result<(), AuthorityError> {
        if self.is_local() && self.principals.cached_reader(&self.session) == self.reader {
            Ok(())
        } else {
            Err(AuthorityError::ChangedBeforeCommit)
        }
    }
}

impl Principals {
    pub(crate) fn command_gate(&self, session: &str) -> Arc<RwLock<()>> {
        let mut gates = self.0.gates.lock().expect("session authority gates");
        gates.retain(|_, weak| weak.strong_count() != 0);
        if let Some(gate) = gates.get(session).and_then(Weak::upgrade) {
            return gate;
        }
        let gate = Arc::new(RwLock::new(()));
        gates.insert(session.to_string(), Arc::downgrade(&gate));
        gate
    }

    pub(crate) fn platform_reader(&self, session: &str) -> Result<ReaderIdentity, AuthorityError> {
        if !session.starts_with(ON_BEHALF) {
            return Err(AuthorityError::MissingPlatformContext);
        }
        if let Some(reader) = self.invocation_reader(session) {
            return Ok(reader);
        }
        self.0
            .sessions
            .read()
            .expect("principals")
            .get(session)
            .map(|held| {
                ReaderIdentity::Account(SessionIdentity {
                    principal: held.principal.clone(),
                    epoch: held.epoch,
                })
            })
            .ok_or(AuthorityError::MissingPlatformBinding)
    }

    pub(crate) fn command_actor(&self, session: &str) -> Result<CommandActor, AuthorityError> {
        if session.starts_with(ON_BEHALF) {
            return Err(AuthorityError::NotBrowserActor);
        }
        let capture = |reader| CommandActor {
            reader,
            session: session.into(),
            principals: self.clone(),
        };
        match self.invocation_reader(session) {
            Some(reader) => Ok(capture(reader)),
            None => self.inspect_reader(session).map(capture),
        }
    }

    /// Receipt identity includes the entire immutable actor, not only a cookie
    /// or epoch that an unsupported external row edit might accidentally reuse.
    pub(crate) fn receipt_reader(&self, session: &str) -> serde_json::Value {
        let reader = self.bound_reader(session);
        let principal = match &reader {
            ReaderIdentity::Account(identity) => serde_json::json!({
                "user":identity.principal.user, "handle":identity.principal.handle,
                "name":identity.principal.name, "issuer":identity.principal.issuer,
            }),
            _ => serde_json::Value::Null,
        };
        serde_json::json!({"partition":reader.partition(session), "principal":principal})
    }

    /// Execute synchronous reads as this fixed actor, including explicit
    /// Anonymous. This is not authority: delivery still inspects the source.
    /// No cache write, logout, or nested invocation changes this binding.
    pub(crate) fn with_reader<T>(
        &self,
        session: &str,
        reader: &ReaderIdentity,
        run: impl FnOnce() -> T,
    ) -> T {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                INVOCATION_READERS.with(|readers| {
                    readers.borrow_mut().pop();
                });
            }
        }
        INVOCATION_READERS.with(|readers| {
            readers.borrow_mut().push(InvocationReader {
                principals: self.clone(),
                session: session.to_string(),
                reader: reader.clone(),
            });
        });
        let _restore = Restore;
        run()
    }

    /// A browser invocation admitted explicitly as anonymous can keep its
    /// guest-owned rows in accounts mode. This does not turn Anonymous into
    /// Guest: SignedIn, receipt partitions, delivery and commit fences keep
    /// the admitted identity unchanged. A mutable cache observation cannot
    /// create this authority, and platform on-behalf calls use their own proof.
    pub(crate) fn anonymous_row_user(&self, session: &str) -> Option<String> {
        if session.is_empty() || session.starts_with(ON_BEHALF) {
            return None;
        }
        matches!(
            self.invocation_reader(session),
            Some(ReaderIdentity::Anonymous)
        )
        .then(|| guest_user(session))
    }

    fn invocation_reader(&self, session: &str) -> Option<ReaderIdentity> {
        INVOCATION_READERS.with(|readers| {
            readers
                .borrow()
                .iter()
                .rev()
                .find(|bound| Arc::ptr_eq(&bound.principals.0, &self.0) && bound.session == session)
                .map(|bound| bound.reader.clone())
        })
    }

    fn revision(&self, session: &str) -> Arc<AdmissionClock> {
        let mut revisions = self.0.revisions.lock().expect("admission revisions");
        revisions.retain(|_, clock| clock.strong_count() != 0);
        if let Some(clock) = revisions.get(session).and_then(Weak::upgrade) {
            return clock;
        }
        let clock = Arc::new(Mutex::new(Revision::new()));
        revisions.insert(session.to_string(), Arc::downgrade(&clock));
        clock
    }

    // Both are called while the sessions write lock is held. No network
    // operation holds a ticket's lock, and no ticket lock waits for a cache
    // lock.

    /// This host opened, closed or expired `session`: an admission whose read
    /// began before reads again.
    fn authority_moved(&self, session: &str) {
        let clock = self.revision(session);
        let mut revision = clock.lock().expect("admission revision");
        revision.authority = Arc::new(());
        revision.written = Arc::new(());
    }

    /// An admission wrote `session`'s copy here: a principal another
    /// admission read before it is not installed over it.
    fn copy_written(&self, session: &str) {
        self.revision(session)
            .lock()
            .expect("admission revision")
            .written = Arc::new(());
    }

    /// **The principal `session` is**, or none. A session no sign-in opened
    /// is its own guest in the guest model, and no one in the accounts one.
    pub fn of(&self, session: &str) -> Option<Principal> {
        if session.is_empty() {
            return None;
        }
        if let Some(reader) = self.invocation_reader(session) {
            return match reader {
                ReaderIdentity::Guest => Some(Principal::guest(session)),
                ReaderIdentity::Anonymous => None,
                ReaderIdentity::Account(identity) => Some(identity.principal),
            };
        }
        let lifetimes = self.lifetimes();
        let expired = match self.0.sessions.read().expect("principals").get(session) {
            Some(held) if !held.expired(&lifetimes) => {
                return Some(held.principal.clone());
            }
            Some(held) => Some(held.epoch),
            None => None,
        };
        // TRACK SEAM (second-host): **a session past its lifetimes is signed
        // out** (ADR-0369), here as where it is kept: it is no one, or its
        // own guest in the guest model, from now on.
        if let Some(epoch) = expired {
            let gate = self.command_gate(session);
            let _authority = gate.write().expect("session authority gate");
            let mut sessions = self.0.sessions.write().expect("principals");
            if sessions
                .get(session)
                .is_some_and(|held| held.epoch == epoch && held.expired(&lifetimes))
            {
                sessions.remove(session);
                self.authority_moved(session);
            }
        }
        (!self.0.accounts.load(Ordering::SeqCst)).then(|| Principal::guest(session))
    }

    /// The user `session` acts as: its principal's, or its guest's, who can
    /// write nothing where `requires SignedIn` is held. A guest's is its
    /// session's digest ([`guest_user`]), never the session.
    pub fn user_of(&self, session: &str) -> String {
        self.of(session)
            .map(|p| p.user)
            .unwrap_or_else(|| guest_user(session))
    }

    /// **The account `user` signed in to, as the platform records it**
    /// (track `data-path`): the name and the handle their provider last gave
    /// them; none where no sign-in here signed them in to one, a guest's id
    /// and a signed-out reader's among them.
    pub(crate) fn account(&self, user: &str) -> Option<Principal> {
        self.0
            .accounts_known
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(user)
            .cloned()
    }

    /// `principal`'s account recorded, by its user's id, as a sign-in has
    /// just vouched for it.
    fn record_account(&self, principal: &Principal) {
        self.0
            .accounts_known
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(principal.user.clone(), principal.clone());
    }

    fn open(&self, session: &str, principal: Principal) {
        self.open_identity(
            session,
            SessionIdentity {
                principal,
                epoch: random_bytes(),
            },
        );
    }

    fn open_identity(&self, session: &str, identity: SessionIdentity) {
        let gate = self.command_gate(session);
        let _authority = gate.write().expect("session authority gate");
        let mut sessions = self.0.sessions.write().expect("principals");
        Self::install(&mut sessions, session, identity);
        self.authority_moved(session);
    }

    fn install(sessions: &mut HashMap<String, Held>, session: &str, identity: SessionIdentity) {
        if let Some(held) = sessions.get_mut(session)
            && held.epoch == identity.epoch
        {
            held.principal = identity.principal;
            // An actual client admission, never a background inspection.
            held.touch();
        } else {
            sessions.insert(
                session.to_string(),
                Held::new(identity.principal, identity.epoch),
            );
        }
    }

    /// The reader used to begin a render, from its admitted local identity.
    /// It is a binding, not current authority; delivery must inspect again.
    pub(crate) fn bound_reader(&self, session: &str) -> ReaderIdentity {
        self.invocation_reader(session)
            .unwrap_or_else(|| self.cached_reader(session))
    }

    // Live local authority, deliberately bypassing any invocation binding.
    fn cached_reader(&self, session: &str) -> ReaderIdentity {
        if !self.0.accounts.load(Ordering::SeqCst) {
            return ReaderIdentity::Guest;
        }
        let lifetimes = self.lifetimes();
        self.0
            .sessions
            .read()
            .expect("principals")
            .get(session)
            .filter(|held| !held.expired(&lifetimes))
            .map(|held| {
                ReaderIdentity::Account(SessionIdentity {
                    principal: held.principal.clone(),
                    epoch: held.epoch,
                })
            })
            .unwrap_or(ReaderIdentity::Anonymous)
    }

    /// Read-only current authority. Neither long-held subscriptions nor
    /// internal rederivation renew client activity or the absolute deadline.
    pub(crate) fn inspect_reader(&self, session: &str) -> Result<ReaderIdentity, AuthorityError> {
        if session.starts_with(ON_BEHALF) {
            return Err(AuthorityError::NotBrowserReader);
        }
        if !self.0.accounts.load(Ordering::SeqCst) {
            return Ok(ReaderIdentity::Guest);
        }
        if let Some(kept) = self.sessions_kept() {
            return kept
                .inspect(&kept_hash(session), &self.lifetimes())
                .map_err(|_| AuthorityError::SourceUnavailable)
                .map(|identity| {
                    identity
                        .map(ReaderIdentity::Account)
                        .unwrap_or(ReaderIdentity::Anonymous)
                });
        }
        Ok(self.cached_reader(session))
    }

    /// TRACK SEAM (second-host): **how long its sessions live**, as the
    /// deployment states them (ADR-0369), set where the host starts.
    pub(crate) fn expire_after(&self, lifetimes: SessionLifetimes) {
        *self.0.lifetimes.write().expect("lifetimes") = lifetimes;
    }

    /// How long its sessions live.
    pub(crate) fn lifetimes(&self) -> SessionLifetimes {
        *self.0.lifetimes.read().expect("lifetimes")
    }

    fn close(&self, session: &str) {
        let gate = self.command_gate(session);
        let _authority = gate.write().expect("session authority gate");
        let mut sessions = self.0.sessions.write().expect("principals");
        sessions.remove(session);
        self.authority_moved(session);
    }

    /// TRACK SEAM (second-host): **sessions kept in `kept`** (ADR-0369),
    /// handed once, when the server is built on a layer that has one.
    pub(crate) fn keep_in(&self, kept: Arc<dyn Kept>) {
        let _ = self.0.kept.set(kept);
    }

    /// Where sessions are kept beyond this host's memory, where they are.
    pub(crate) fn kept(&self) -> Option<Arc<dyn Kept>> {
        self.sessions_kept().cloned()
    }

    /// [`Principals::kept`], lent: nowhere where no one signs in.
    fn sessions_kept(&self) -> Option<&Arc<dyn Kept>> {
        self.0.kept.get().filter(|_| !self.signs_no_one_in())
    }

    fn signs_no_one_in(&self) -> bool {
        self.0.signs_no_one_in.load(Ordering::SeqCst)
    }

    /// TRACK SEAM (second-host): **`session` as it is kept, read once for a
    /// request** (ADR-0369): signed in on another host, or by this one
    /// before it restarted, it is signed in here; signed out anywhere, or
    /// past its lifetimes on the database's clock, it is no one here. One
    /// statement, in the accounts model where sessions are kept; nothing
    /// otherwise. A read that fails signs the request out: it is no one
    /// rather than someone it may no longer be.
    #[cfg(test)]
    pub fn refresh(&self, session: &str) {
        if let Err(why) = self.admit(session) {
            crate::production::say(&format!("session admission refused: {why}"));
        }
    }

    /// An explicit per-request result: stale/error results never borrow a
    /// newer cache entry. Network reads hold neither gate nor cache locks.
    ///
    /// **Admissions of one session may overlap** (ADR-0389, amended
    /// 2026-11-02): a browser asks for a page, its modules and a command at
    /// once. Each answers from its own read. A read another admission
    /// overtook installs no principal over that one's write (a removal still
    /// removes: it fails closed), and a read this host's open, close or
    /// expiry overtook is read again, at most [`ADMISSION_READS`] times.
    pub(crate) fn admit(&self, session: &str) -> Result<ReaderIdentity, AuthorityError> {
        if session.starts_with(ON_BEHALF) {
            return Err(AuthorityError::NotBrowserAdmission);
        }
        let Some(kept) = self.sessions_kept() else {
            let gate = self.command_gate(session);
            let _authority = gate.write().expect("session authority gate");
            let lifetimes = self.lifetimes();
            let mut sessions = self.0.sessions.write().expect("principals");
            if sessions
                .get(session)
                .is_some_and(|held| held.expired(&lifetimes))
            {
                sessions.remove(session);
                self.authority_moved(session);
            } else if let Some(held) = sessions.get(session) {
                held.touch();
            }
            let reader = if !self.0.accounts.load(Ordering::SeqCst) {
                ReaderIdentity::Guest
            } else {
                sessions
                    .get(session)
                    .map(|held| {
                        ReaderIdentity::Account(SessionIdentity {
                            principal: held.principal.clone(),
                            epoch: held.epoch,
                        })
                    })
                    .unwrap_or(ReaderIdentity::Anonymous)
            };
            return Ok(reader);
        };
        if !self.0.accounts.load(Ordering::SeqCst) {
            return Ok(ReaderIdentity::Guest);
        }
        if session.is_empty() {
            return Ok(ReaderIdentity::Anonymous);
        }
        let revision = self.revision(session);
        for _ in 0..ADMISSION_READS {
            let before = revision.lock().expect("admission revision").clone();
            let read = kept.session(&kept_hash(session), &self.lifetimes());
            let gate = self.command_gate(session);
            let _authority = gate.write().expect("session authority gate");
            let mut sessions = self.0.sessions.write().expect("principals");
            let now = revision.lock().expect("admission revision").clone();
            // This host opened, closed or expired the session during the
            // read, which may predate that: read again, holding nothing.
            if !Arc::ptr_eq(&now.authority, &before.authority) {
                continue;
            }
            // Another admission wrote the copy here during the read. The two
            // reads' order is unknown: this one answers its own request (its
            // delivery inspects the source again) and installs nothing.
            let unwritten = Arc::ptr_eq(&now.written, &before.written);
            return match read {
                Ok(Some(identity)) => {
                    if unwritten {
                        Self::install(&mut sessions, session, identity.clone());
                        self.copy_written(session);
                    }
                    Ok(ReaderIdentity::Account(identity))
                }
                // No one, or a read that failed, removes the copy whatever was
                // written meanwhile: it fails closed.
                Ok(None) => {
                    sessions.remove(session);
                    self.copy_written(session);
                    Ok(ReaderIdentity::Anonymous)
                }
                Err(_) => {
                    sessions.remove(session);
                    self.copy_written(session);
                    Err(AuthorityError::SourceUnavailable)
                }
            };
        }
        Err(AuthorityError::Superseded)
    }

    /// **`session` signed in as `principal`**: kept first where sessions are
    /// kept, so that no host knows a sign-in the others cannot.
    fn sign_in(&self, session: &str, principal: Principal) -> Result<SessionIdentity, String> {
        let epoch = random_bytes();
        if let Some(kept) = self.sessions_kept() {
            kept.open(&kept_hash(session), &principal, &epoch)?;
        }
        // TRACK SEAM (data-path): the account recorded, as the platform's.
        self.record_account(&principal);
        let opened = SessionIdentity { principal, epoch };
        self.open_identity(session, opened.clone());
        Ok(opened)
    }

    /// **`session` signed out**: no one wherever it is kept, then here.
    fn sign_out(&self, session: &str) -> Result<(), String> {
        if let Some(kept) = self.sessions_kept()
            && !session.is_empty()
        {
            kept.close(&kept_hash(session))?;
        }
        self.close(session);
        Ok(())
    }

    /// **A session the platform opens on a reader's behalf** (NEXT 6c, step
    /// seven), named [`ON_BEHALF`] and then `name`, its principal issued by
    /// the `invoker`: a payment settled as the reader whose it is, or a run
    /// as the user whose command scheduled it (the scheduled-commands
    /// track), its `current_user()` theirs. Never a browser's: no cookie is
    /// let name it, and it is closed when the guard goes, whatever the
    /// command answered.
    pub(crate) fn on_behalf(&self, invoker: &str, name: &str, user: &str) -> OnBehalf {
        let session = format!("{ON_BEHALF}{name}");
        self.open(
            &session,
            Principal {
                user: user.to_string(),
                handle: String::new(),
                name: String::new(),
                issuer: invoker.to_string(),
            },
        );
        OnBehalf {
            principals: self.clone(),
            session,
        }
    }

    /// **The session a payment is settled in** (ADR-0332), on behalf of
    /// `payer`, named for it ([`settling`]).
    pub(crate) fn on_payers_behalf(&self, payment: &str, payer: &str) -> OnBehalf {
        self.on_behalf("payments", &format!("{SETTLING}{payment}"), payer)
    }

    fn set_accounts(&self, on: bool) {
        self.0.accounts.store(on, Ordering::SeqCst);
    }

    /// How many sessions are signed in.
    #[cfg(test)]
    pub fn signed_in(&self) -> usize {
        self.0.sessions.read().expect("principals").len()
    }

    /// TRACK SEAM (second-host): `session` held as `principal`, opened
    /// `opened_ago` and last used `seen_after` after it was opened, as a
    /// test ages a session in this host's memory alone.
    #[cfg(test)]
    pub(crate) fn held_for_test(
        &self,
        session: &str,
        principal: Principal,
        opened_ago: Duration,
        seen_after: Duration,
    ) {
        let gate = self.command_gate(session);
        let _authority = gate.write().expect("session authority gate");
        let epoch = self
            .0
            .sessions
            .read()
            .expect("principals")
            .get(session)
            .map(|held| held.epoch)
            .unwrap_or_else(random_bytes);
        let held = Held {
            principal,
            epoch,
            opened: std::time::Instant::now()
                .checked_sub(opened_ago)
                .expect("the host has run that long"),
            seen: std::sync::atomic::AtomicU64::new(
                u64::try_from(seen_after.as_millis()).unwrap_or(u64::MAX),
            ),
        };
        self.0
            .sessions
            .write()
            .expect("principals")
            .insert(session.to_string(), held);
    }

    /// When `session` was last used, after it was opened, as this host
    /// holds it; none where it holds it not.
    #[cfg(test)]
    pub(crate) fn seen_for_test(&self, session: &str) -> Option<Duration> {
        self.0
            .sessions
            .read()
            .expect("principals")
            .get(session)
            .map(|h| Duration::from_millis(h.seen.load(Ordering::SeqCst)))
    }
}

// ---------------------------------------------------------------------------
// The provider interface a deployment supplies
// ---------------------------------------------------------------------------

/// **An ID token's claims, as the provider adapter verified them**
/// (OpenID Connect Core §2). The adapter checks the token's signature
/// against the provider's keys; Pleris checks the protocol's own values
/// against what it sent ([`Identity`]'s callback, Core §3.1.3.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
    pub iss: String,
    pub sub: String,
    pub aud: Vec<String>,
    /// Seconds since the epoch.
    pub exp: u64,
    pub nonce: Option<String>,
    pub preferred_username: Option<String>,
    pub name: Option<String>,
}

/// **A place among the few who may wait for a provider**, until it is dropped;
/// or anyone's, of a provider that no one waits for.
pub struct Place<'a>(Option<&'a AtomicUsize>);

impl Place<'_> {
    /// One among `most` who `waiting` counts, where there is one.
    pub(crate) fn among(waiting: &AtomicUsize, most: usize) -> Option<Place<'_>> {
        let before = waiting.fetch_add(1, Ordering::SeqCst);
        // Dropped where it is one too many, which counts it out again.
        let place = Place(Some(waiting));
        (before < most).then_some(place)
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if let Some(waiting) = self.0 {
            waiting.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// **An OpenID provider, as a deployment supplies it** (ADR-0258): the
/// authorization code flow with PKCE (OpenID Connect Core §3.1, RFC 7636).
pub trait Provider: Send + Sync {
    /// The issuer identifier, which an ID token's `iss` must equal exactly.
    fn issuer(&self) -> String;
    /// This relying party's client id at the provider.
    fn client_id(&self) -> String;
    /// Where a browser is sent to authenticate: an absolute URL, or a path
    /// on this origin. Every page's policy asks (`csp.rs`), so it is answered
    /// at once, by what is known; and it is so once [`Provider::ready`] is.
    fn authorization_endpoint(&self) -> String;
    /// **That a browser may be sent to it**: what it had to be asked for is
    /// known (ADR-0450). It may wait for the provider, where it is not.
    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
    /// **That a code may be exchanged**: it is ready, and the place is kept in
    /// which to wait for its answer. So one who cannot be answered is told
    /// before the sign-in is taken, which is taken once.
    fn place(&self) -> Result<Place<'_>, String> {
        Ok(Place(None))
    }
    /// Whether it takes `prompt=create` (OpenID Connect Prompt Create 1.0
    /// §4): one that does not say so may refuse it.
    fn makes_accounts(&self) -> bool {
        true
    }
    /// Whether each of its answers names it (RFC 9207 §3), so that one that
    /// does not is not its.
    fn names_itself(&self) -> bool {
        false
    }
    /// **The token request** (Core §3.1.3.1, RFC 7636 §4.5): a code, the
    /// verifier its challenge was made from, and the redirect URI it was
    /// issued for, exchanged for the ID token's verified claims, by one who
    /// has a [`Provider::place`].
    fn exchange(&self, code: &str, verifier: &str, redirect_uri: &str) -> Result<Claims, String>;

    /// **A request to the provider itself**, where this server serves it
    /// (the development provider's pages). A deployment's provider is at its
    /// own origin, and serves nothing here.
    fn serve(&self, _method: &str, _route: &str, _query: &str, _body: &[u8]) -> Option<Reply> {
        None
    }
}

/// `PW_IDENTITY`'s name for the development provider.
pub const DEV_ACCOUNTS: &str = "dev-accounts";

/// `PW_IDENTITY`'s name for no sign-in (ADR-0396).
pub const NO_SIGN_IN: &str = "none";

/// That `deployment` is not a development one that others may reach.
fn is_not_a_public_development(deployment: &Deployment) -> Result<(), String> {
    if deployment.development && !deployment.loopback() {
        return Err(format!(
            "a development deployment serves a test's controls to anyone, and runs only on this \
             machine, not at `{}`: PW_DEPLOYMENT=production is one that others may reach",
            deployment.origin
        ));
    }
    Ok(())
}

/// A sign-in asked for where there is none.
fn no_sign_in() -> Reply {
    Reply::page(
        404,
        "No sign-in here",
        "<p role=\"alert\">There is no sign-in here.</p><p><a href=\"/\">Go on without</a></p>",
    )
}

/// A sign-in that could not be sent to its provider, or not kept.
fn not_started() -> Reply {
    Reply::page(
        503,
        "Sign-in not started",
        "<p role=\"alert\">Sign-in could not start.</p>\
         <p><a href=\"/sign-in\">Try again</a></p>",
    )
}

/// A sign-in whose provider could not be asked whether it is one: the browser
/// still holds what completes it, so to load the page again is to try again.
fn not_confirmed() -> Reply {
    Reply::page(
        503,
        "Sign-in not completed",
        "<p role=\"alert\">Sign-in could not be confirmed just now.</p>\
         <p>Load this page again, or <a href=\"/sign-in\">start again</a>.</p>",
    )
}

/// What a provider answers with where it signs no one in (RFC 6749 §4.1.2.1,
/// Core §3.1.2.6). An address says it, which anyone may write: one of these is
/// said to the reader, and any other text is not.
const REFUSALS: [&str; 16] = [
    "access_denied",
    "invalid_request",
    "unauthorized_client",
    "unsupported_response_type",
    "invalid_scope",
    "server_error",
    "temporarily_unavailable",
    "interaction_required",
    "login_required",
    "account_selection_required",
    "consent_required",
    "invalid_request_uri",
    "invalid_request_object",
    "request_not_supported",
    "request_uri_not_supported",
    "registration_not_supported",
];

/// How soon a provider that did not answer as the server started is asked
/// again, twice as long each time.
const ASKED_AGAIN: Duration = Duration::from_secs(5);
/// The longest that comes to.
const ASKED_AGAIN_AT_LAST: Duration = Duration::from_secs(5 * 60);

/// **Whether an answer is from `provider`** (RFC 9207 §2.4): one that names
/// who it is from names its issuer, exactly; and one that names no one is not
/// from a provider that says it always does.
fn is_from(provider: &dyn Provider, named: Option<&String>) -> bool {
    match named {
        Some(issuer) => *issuer == provider.issuer(),
        None => !provider.names_itself(),
    }
}

/// **The authentication request a browser is sent with** (Core
/// §3.1.2.1, RFC 7636 §4.3): `scope openid`, `response_type code`, the
/// client and its redirect URI, `state`, `nonce`, and the S256 challenge.
/// `prompt=create` asks for an account to be made (OpenID Connect Prompt
/// Create 1.0), where the provider takes it: one that does not has its own
/// way to make one from its sign-in.
pub fn authorization_url(
    provider: &dyn Provider,
    redirect_uri: &str,
    state: &str,
    nonce: &str,
    challenge: &str,
    sign_up: bool,
) -> String {
    let endpoint = provider.authorization_endpoint();
    // One may have a query of its own, which is kept (RFC 6749 §3.1).
    let and = if endpoint.contains('?') { '&' } else { '?' };
    let mut url = format!(
        "{endpoint}{and}response_type=code&scope=openid%20profile&client_id={}&redirect_uri={}\
         &state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
        encode(&provider.client_id()),
        encode(redirect_uri),
        encode(state),
        encode(nonce),
        encode(challenge),
    );
    if sign_up && provider.makes_accounts() {
        url.push_str("&prompt=create");
    }
    url
}

// ---------------------------------------------------------------------------
// The identity: the relying party, and `requires`
// ---------------------------------------------------------------------------

/// Where a provider sends a browser back.
pub const CALLBACK: &str = "/sign-in/callback";

/// **A guest, signed in** (track `store-accounts`, ADR-0318; docs/PARALLEL.md,
/// Q2): the session the browser came with, which no sign-in had opened, the
/// session the sign-in opened in its place, and its principal. What a
/// deployment is told once the principal is opened and before the sign-in is
/// answered, so that what the guest held (a cart) is the user's before the
/// browser asks for a page. The identity knows nothing of what it is.
pub struct SignedIn<'a> {
    pub guest: &'a str,
    pub session: &'a str,
    pub principal: &'a Principal,
    // Only a checked callback can construct this one-use proof. Its target
    // is the exact opened generation, never a reread of the mutable cache.
    target: SessionIdentity,
    target_session: String,
    previous_guest: String,
    principals: Principals,
}

struct TransitionBinding {
    principals: Principals,
    session: String,
    component: String,
    previous_guest: String,
}

thread_local! {
    static IDENTITY_TRANSITIONS: std::cell::RefCell<Vec<TransitionBinding>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

impl SignedIn<'_> {
    /// Consumes the proof and retires its binding on every exit, including a
    /// refusal, trap or uncertain outcome. It cannot authorize another root.
    pub(crate) fn invoke<T>(self, component: &str, run: impl FnOnce() -> T) -> T {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                IDENTITY_TRANSITIONS.with(|held| {
                    held.borrow_mut().pop();
                });
            }
        }
        IDENTITY_TRANSITIONS.with(|held| {
            held.borrow_mut().push(TransitionBinding {
                principals: self.principals.clone(),
                session: self.target_session.clone(),
                component: component.into(),
                previous_guest: self.previous_guest,
            })
        });
        let _restore = Restore;
        self.principals.with_reader(
            &self.target_session,
            &ReaderIdentity::Account(self.target),
            run,
        )
    }
}

impl Principals {
    pub(crate) fn transition_previous(&self, session: &str, component: &str) -> Option<String> {
        IDENTITY_TRANSITIONS.with(|held| {
            held.borrow()
                .iter()
                .rev()
                .find(|bound| {
                    Arc::ptr_eq(&bound.principals.0, &self.0)
                        && bound.session == session
                        && bound.component == component
                })
                .map(|bound| bound.previous_guest.clone())
        })
    }
}

pub(crate) fn previous_operation(previous: Option<String>) -> HostFn {
    Arc::new(move |_| {
        Ok(vec![Val::Option(
            previous.clone().map(|user| Box::new(Val::String(user))),
        )])
    })
}
/// How long a sign-in may be in flight.
pub(crate) const SIGN_IN_LIFETIME: Duration = Duration::from_secs(600);

/// **Which principals a deployment has.**
pub enum Mode {
    /// Every session is its own guest principal: the development model this
    /// server held before the track (ADR-0115), for the store and the
    /// feed's existing tests.
    Guest,
    /// Sessions are signed in through a provider.
    Accounts(Accounts),
    /// **No sign-in** (ADR-0396): every session is no one's, so
    /// `requires SignedIn` refuses.
    NoSignIn,
}

/// The accounts model: a provider, this client's redirect URI, and each
/// sign-in in flight.
pub struct Accounts {
    provider: Arc<dyn Provider>,
    redirect_uri: String,
    /// By `state`: the nonce and the code verifier, and when it started.
    pending: Mutex<HashMap<String, Pending>>,
}

struct Pending {
    nonce: String,
    verifier: String,
    started: Instant,
}

/// What the identity track keeps for one server.
pub struct Identity {
    principals: Principals,
    mode: RwLock<Mode>,
    /// **Its cookies' names and attributes** ([`Cookies`]), its deployment's
    /// (`configure`), or a test's (`use_cookies`). Until 2026-11-16 they were
    /// the process's, set once by `main`, and no test could run a server
    /// whose cookies are `Secure` (the session cookie's review).
    cookies: RwLock<Cookies>,
}

impl Default for Identity {
    fn default() -> Identity {
        Identity {
            principals: Principals::default(),
            mode: RwLock::new(Mode::Guest),
            cookies: RwLock::new(Cookies::default()),
        }
    }
}

impl Identity {
    /// **Where a sign-in sends the browser, where that is not this origin**
    /// (`csp::Deployment::forms`): a deployment's provider, at its own; none
    /// in the guest model, or for the development provider, which this
    /// server serves at a path of its own.
    pub(crate) fn sign_in_origin(&self) -> Option<String> {
        let mode = self.mode.read().expect("mode");
        let Mode::Accounts(accounts) = &*mode else {
            return None;
        };
        crate::csp::origin_of(&accounts.provider.authorization_endpoint())
    }

    /// Each session's principal, which the data layer maps a session to
    /// its user by.
    pub fn principals(&self) -> Principals {
        self.principals.clone()
    }

    /// **The deployment's identity, as its configuration states it**:
    /// `PW_IDENTITY` is `guest` (or unset) for the guest model, or
    /// `dev-accounts` for the development provider. Neither runs outside a
    /// development deployment on this machine: a production deployment names
    /// its OpenID provider, `oidc` (ADR-0450), or has no sign-in, `none`. Nor
    /// does a development one that others may reach, whichever it names: it
    /// serves a test's controls to whoever reaches it, whoever they are.
    pub fn configure(&self, deployment: &Deployment, choice: Option<&str>) -> Result<(), String> {
        self.use_cookies(deployment.cookies()?);
        self.choose(deployment, choice, &crate::production::environment)
    }

    /// **Its model, as `PW_IDENTITY` says it**, or why this deployment may not
    /// run that one.
    pub(crate) fn choose(
        &self,
        deployment: &Deployment,
        choice: Option<&str>,
        said: crate::production::Said<'_>,
    ) -> Result<(), String> {
        match choice.unwrap_or("guest") {
            "" | "guest" => {
                if !deployment.development || !deployment.loopback() {
                    return Err(format!(
                        "the guest identity model signs every session in, and runs only in a \
                         development deployment on this machine, not at `{}`; a deployment \
                         supplies its own provider",
                        deployment.origin
                    ));
                }
                self.use_guests();
                Ok(())
            }
            DEV_ACCOUNTS => self.use_dev_accounts(deployment),
            OIDC => {
                is_not_a_public_development(deployment)?;
                let provider = Oidc::stated(deployment, said)?;
                let back = format!("{}{CALLBACK}", deployment.origin);
                self.use_provider(Arc::new(provider), &back);
                Ok(())
            }
            NO_SIGN_IN => {
                is_not_a_public_development(deployment)?;
                self.use_no_sign_in();
                Ok(())
            }
            other => Err(format!(
                "PW_IDENTITY is `{other}`: this server knows `guest`, `{DEV_ACCOUNTS}`, `{OIDC}` \
                 and `{NO_SIGN_IN}`"
            )),
        }
    }

    /// **Its provider asked how it is spoken to**, as a server starts, which
    /// does not wait for it, and again until it answers: so pages name where a
    /// sign-in goes, the first reader does not wait, and a provider that cannot
    /// be reached is in the log before anyone signs in.
    pub(crate) fn ask_the_provider(&self) {
        let mode = self.mode.read().expect("mode");
        if let Mode::Accounts(accounts) = &*mode {
            let provider = accounts.provider.clone();
            std::thread::spawn(move || {
                let mut wait = ASKED_AGAIN;
                while provider.ready().is_err() {
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(ASKED_AGAIN_AT_LAST);
                }
            });
        }
    }

    /// **Which model runs**, as the server's start says it.
    pub fn describe(&self) -> String {
        match &*self.mode.read().expect("mode") {
            Mode::Guest => "guest (development: every session is its own guest)".to_string(),
            Mode::Accounts(a) => format!("accounts, signed in through {}", a.provider.issuer()),
            Mode::NoSignIn => "none (every session is no one's)".to_string(),
        }
    }

    /// No sign-in.
    pub fn use_no_sign_in(&self) {
        *self.mode.write().expect("mode") = Mode::NoSignIn;
        self.principals.set_accounts(true);
        let principals = &self.principals.0;
        principals.signs_no_one_in.store(true, Ordering::SeqCst);
    }

    /// The guest model.
    pub fn use_guests(&self) {
        *self.mode.write().expect("mode") = Mode::Guest;
        self.principals.set_accounts(false);
    }

    /// **Sign-in through `provider`**, sent back to `redirect_uri`: the
    /// accounts model. Every session signed in before is signed out.
    /// **This identity's cookies** ([`Cookies`]): its deployment's.
    pub fn cookies(&self) -> Cookies {
        *self.cookies.read().expect("cookies")
    }

    /// **Name and attribute its cookies as `cookies` say**: its
    /// deployment's (`configure` does it), or a test's.
    pub fn use_cookies(&self, cookies: Cookies) {
        *self.cookies.write().expect("cookies") = cookies;
    }

    pub fn use_provider(&self, provider: Arc<dyn Provider>, redirect_uri: &str) {
        *self.mode.write().expect("mode") = Mode::Accounts(Accounts {
            provider,
            redirect_uri: redirect_uri.to_string(),
            pending: Mutex::new(HashMap::new()),
        });
        self.principals.set_accounts(true);
    }

    /// **`session` signed in as `user`, without the flow** (track
    /// `notifications`): the accounts model, a test's principal, so a test
    /// holds one user in two sessions and another user beside them. The
    /// flow itself is `tests/sign_in.rs`'s to hold. Kept where the hosts
    /// keep sessions, as a sign-in's is (ADR-0369): a request reads its
    /// session from there, and would find no one.
    #[cfg(test)]
    pub fn signed_in_for_test(&self, session: &str, user: &str, name: &str) {
        self.try_signed_in_for_test(session, user, name)
            .expect("signed in where sessions are kept");
    }

    /// **The same, its failure answered, not raised**: for a sign-in a test
    /// makes on the host's own thread (a provider's exchange), where a panic
    /// would be the host's, not the test's assertion.
    #[cfg(test)]
    pub fn try_signed_in_for_test(
        &self,
        session: &str,
        user: &str,
        name: &str,
    ) -> Result<(), String> {
        self.principals.set_accounts(true);
        self.principals
            .sign_in(
                session,
                Principal {
                    user: user.to_string(),
                    handle: format!("@{user}"),
                    name: name.to_string(),
                    issuer: "https://id.example.test".to_string(),
                },
            )
            .map(drop)
    }

    /// **`session` signed out, without the flow** (track `data-path`): as
    /// `/sign-out` signs it out, wherever sessions are kept.
    #[cfg(test)]
    pub fn signed_out_for_test(&self, session: &str) {
        self.try_signed_out_for_test(session)
            .expect("signed out where sessions are kept");
    }

    /// **The same, its failure answered, not raised** (as
    /// [`Self::try_signed_in_for_test`]).
    #[cfg(test)]
    pub fn try_signed_out_for_test(&self, session: &str) -> Result<(), String> {
        self.principals.sign_out(session)
    }

    /// **A request the identity track answers**, before any other route.
    /// `true` when it answered on `stream`; `false` leaves the request to
    /// the routes after it. `on_sign_in` is told of a guest that signed in
    /// ([`SignedIn`]), before the sign-in is answered.
    ///
    /// First, for every route, **a request that changes something is
    /// refused unless it comes from this origin** (charter §17.5's "CSRF for
    /// commands"): Fetch Metadata's `Sec-Fetch-Site`, and `Origin` where a
    /// browser sends no `Sec-Fetch-Site`, as Go 1.25's
    /// `http.CrossOriginProtection` decides it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn answer(
        &self,
        method: &str,
        route: &str,
        headers: &str,
        session: &str,
        fresh: bool,
        body: &[u8],
        stream: &mut impl Write,
        query: &str,
        admitted: Option<&ReaderIdentity>,
        on_sign_in: &dyn Fn(SignedIn<'_>),
    ) -> bool {
        if let Err(why) = same_origin(method, headers) {
            Reply::text(403, &why).write(stream, session, fresh, self.cookies());
            return true;
        }
        let is_signing_in = matches!(route, "/sign-in" | "/sign-up" | CALLBACK);
        let reply = match (method, route) {
            ("GET", _) if is_signing_in && self.has_no_sign_in() => Some(no_sign_in()),
            ("POST", "/sign-out") => Some(self.sign_out(session)),
            ("GET", "/sign-in") | ("GET", "/sign-up") => self.start(headers, route == "/sign-up"),
            ("GET", CALLBACK) => match admitted {
                Some(reader) => self.callback(headers, session, query, reader, on_sign_in),
                None => Some(Reply::text(
                    400,
                    "the sign-in request has no admitted reader",
                )),
            },
            _ => self.served(method, route, query, body),
        };
        match reply {
            Some(reply) => {
                reply.write(stream, session, fresh, self.cookies());
                true
            }
            None => false,
        }
    }

    fn has_no_sign_in(&self) -> bool {
        matches!(&*self.mode.read().expect("mode"), Mode::NoSignIn)
    }

    /// A request to a provider this server also serves (the development
    /// one), answered by it.
    fn served(&self, method: &str, route: &str, query: &str, body: &[u8]) -> Option<Reply> {
        let provider = match &*self.mode.read().expect("mode") {
            Mode::Accounts(a) => a.provider.clone(),
            Mode::Guest | Mode::NoSignIn => return None,
        };
        provider.serve(method, route, query, body)
    }

    /// **A sign-in started** (Core §3.1.2.1): a fresh `state`, `nonce` and
    /// code verifier, kept here by the state; the state also in a cookie of
    /// this browser's, so that the callback is this browser's sign-in and
    /// not one an attacker started and sent it to (login CSRF); and the
    /// browser sent to the provider. None in the guest model.
    fn start(&self, _headers: &str, sign_up: bool) -> Option<Reply> {
        let mode = self.mode.read().expect("mode");
        let Mode::Accounts(accounts) = &*mode else {
            return None;
        };
        // The provider says why in the log, in words of its own
        // (`oidc.rs`): a reader is told that it did not start.
        if accounts.provider.ready().is_err() {
            return Some(not_started());
        }
        let (state, nonce, verifier) = (token(), token(), token());
        let challenge = s256(&verifier);
        // TRACK SEAM (second-host): kept where the hosts share it, so that
        // the callback completes it on whichever host it reaches.
        if let Some(kept) = self.principals.kept() {
            if let Err(why) = kept.begin_sign_in(&kept_hash(&state), &nonce, &verifier) {
                crate::production::log("a sign-in was not started", &why);
                return Some(not_started());
            }
        } else {
            let mut pending = accounts.pending.lock().expect("pending");
            pending.retain(|_, p| p.started.elapsed() < SIGN_IN_LIFETIME);
            pending.insert(
                state.clone(),
                Pending {
                    nonce: nonce.clone(),
                    verifier,
                    started: Instant::now(),
                },
            );
        }
        let url = authorization_url(
            &*accounts.provider,
            &accounts.redirect_uri,
            &state,
            &nonce,
            &challenge,
            sign_up,
        );
        let cookies = self.cookies();
        Some(Reply::redirect(
            &url,
            vec![cookie_line(
                cookies.sign_in,
                &state,
                cookies.sign_in_path,
                Some(SIGN_IN_LIFETIME.as_secs()),
                cookies.secure,
            )],
        ))
    }

    /// **The provider's answer** (Core §3.1.2.5, §3.1.3.7): the state this
    /// browser started, once; the code exchanged with its verifier; the ID
    /// token's issuer, audience, expiry and nonce checked; and then a NEW
    /// session for the principal, the one the browser came with forgotten
    /// (OWASP: "renew the session ID after any privilege level change", the
    /// defence against session fixation).
    fn callback(
        &self,
        headers: &str,
        session: &str,
        query: &str,
        admitted: &ReaderIdentity,
        on_sign_in: &dyn Fn(SignedIn<'_>),
    ) -> Option<Reply> {
        let mode = self.mode.read().expect("mode");
        let Mode::Accounts(accounts) = &*mode else {
            return None;
        };
        // Eligibility belongs to HTTP admission, before provider exchange.
        // Anonymous is no current account, not a claim about session history:
        // the only source this can grant is guest_user(session).
        let was_guest = !session.is_empty()
            && !session.starts_with(ON_BEHALF)
            && matches!(admitted, ReaderIdentity::Guest | ReaderIdentity::Anonymous);
        let fields = parse_form(query);
        let refused = |why: &str| {
            Reply::page(
                400,
                "Sign-in not completed",
                &format!(
                    "<p role=\"alert\">Sign-in was not completed: {}.</p>\
                     <p><a href=\"/sign-in\">Try again</a></p>",
                    escape(why)
                ),
            )
        };
        let state = fields.get("state").cloned().unwrap_or_default();
        let bound = cookie(headers, self.cookies().sign_in).unwrap_or_default();
        if state.is_empty() || !same(&state, &bound) {
            return Some(refused("it was not started by this browser"));
        }
        // Whether its answers name it, the provider says in its description,
        // which this process may not have read: another host's may have begun
        // this sign-in, or this one's before it was started again. And one
        // who may not wait for the exchange is told now: the sign-in is taken
        // once, and is there as the page is loaded again.
        let Ok(place) = accounts.provider.place() else {
            return Some(not_confirmed());
        };
        if !is_from(&*accounts.provider, fields.get("iss")) {
            crate::production::say("a sign-in's answer was not its provider's");
            return Some(refused("its answer is not its provider's"));
        }
        // TRACK SEAM (second-host): taken from where the hosts keep it,
        // once, whichever host began it.
        let taken = match self.principals.kept() {
            Some(kept) => match kept.take_sign_in(&kept_hash(&state)) {
                Ok(taken) => taken,
                Err(why) => {
                    crate::production::log("a sign-in was not taken", &why);
                    return Some(refused("it could not be confirmed"));
                }
            },
            None => accounts
                .pending
                .lock()
                .expect("pending")
                .remove(&state)
                .map(|p| (p.nonce, p.verifier, p.started.elapsed())),
        };
        let Some((nonce, verifier, age)) = taken else {
            return Some(refused("it was already completed or is unknown"));
        };
        let pending = Pending {
            nonce,
            verifier,
            started: Instant::now(),
        };
        if age > SIGN_IN_LIFETIME {
            return Some(refused("it took too long"));
        }
        if let Some(error) = fields.get("error") {
            let named = REFUSALS.into_iter().find(|refusal| refusal == error);
            let why = named.map_or("the provider refused it".to_string(), |refusal| {
                format!("the provider answered `{refusal}`")
            });
            crate::production::say(&format!("a sign-in was not completed: {why}"));
            return Some(refused(&why));
        }
        let code = fields.get("code").cloned().unwrap_or_default();
        let claims =
            match accounts
                .provider
                .exchange(&code, &pending.verifier, &accounts.redirect_uri)
            {
                Ok(c) => c,
                Err(why) => {
                    crate::production::log("a sign-in's code was not exchanged", &why);
                    return Some(refused("the provider did not confirm it"));
                }
            };
        // The provider is waited for no more: what is left is this host's.
        drop(place);
        if let Err(why) = check_claims(&claims, &*accounts.provider, &pending.nonce) {
            crate::production::say(&format!("a sign-in's token was refused: {why}"));
            return Some(refused(why));
        }
        let user = provider_user(&claims.iss, &claims.sub);
        // One its provider gives no name is shown by its id here: every
        // reader sees it, and what the provider calls the account is not
        // theirs to know.
        let said = |name: Option<String>| name.filter(|name| !is_an_address(name));
        let handle = said(claims.preferred_username).unwrap_or_else(|| shown(&user));
        let principal = Principal {
            name: said(claims.name).unwrap_or_else(|| handle.clone()),
            handle: format!("@{handle}"),
            user,
            issuer: claims.iss,
        };
        let rotated = new_session_id();
        // A guest's, where no sign-in opened the session it came with: a
        // signed-in session that signs in again is signed out, and what it
        // held is its user's, never the next one's.
        // TRACK SEAM (second-host): kept where the hosts share them, before
        // the browser is answered (ADR-0369).
        let opened = match self
            .principals
            .sign_out(session)
            .and_then(|()| self.principals.sign_in(&rotated, principal.clone()))
        {
            Ok(opened) => opened,
            Err(why) => {
                crate::production::log("a session was not kept", &why);
                return Some(refused("the session was not kept"));
            }
        };
        // TRACK SEAM (store-accounts): the deployment told, before the
        // browser is answered.
        if was_guest && !session.is_empty() {
            on_sign_in(SignedIn {
                guest: session,
                session: &rotated,
                principal: &principal,
                target: opened,
                target_session: rotated.clone(),
                previous_guest: guest_user(session),
                principals: self.principals.clone(),
            });
        }
        let cookies = self.cookies();
        Some(Reply::redirect(
            "/",
            vec![
                cookies.session_line(&rotated),
                cookie_line(
                    cookies.sign_in,
                    "",
                    cookies.sign_in_path,
                    Some(0),
                    cookies.secure,
                ),
            ],
        ))
    }

    /// **Signed out**: the session's principal forgotten, so its id, if
    /// replayed, is no one; and a new session, so the browser is not left
    /// holding the old one.
    fn sign_out(&self, session: &str) -> Reply {
        // TRACK SEAM (second-host): no one on any host (ADR-0369); a
        // sign-out not kept is said, and the browser keeps its session.
        if let Err(why) = self.principals.sign_out(session) {
            crate::production::log("a sign-out was not kept", &why);
            return Reply::page(
                503,
                "Sign-out not completed",
                "<p role=\"alert\">Sign-out was not completed.</p>",
            );
        }
        let rotated = new_session_id();
        Reply::redirect("/", vec![self.cookies().session_line(&rotated)])
    }

    /// **What `requires predicate` is told for `session`** (ADR-0115):
    /// `Ok(true)` where the session's principal holds it, `Ok(false)` where
    /// it does not, and an error for a predicate this deployment does not
    /// know, so that an unknown predicate cannot run.
    ///
    /// - `SignedIn`: the session has a principal.
    /// - `OwnsPost(post)`: the session's principal wrote `post`, read through
    ///   the command's own operations (`feed:data/posts#thread`), so within
    ///   the command's transaction: the post it deletes is the post it was
    ///   shown to own.
    /// - TRACK SEAM (messages): `MayMessage(to)`: the session's principal may
    ///   message `to` (`messages.rs`), read the same way.
    pub fn requires(
        &self,
        predicate: &str,
        bound: &[&Val],
        session: &str,
        host: &std::collections::BTreeMap<String, HostFn>,
    ) -> Result<bool, String> {
        let held = self.holds(predicate, bound, session, host);
        if held == Ok(false) {
            REFUSED.with(|r| {
                r.borrow_mut().get_or_insert_with(|| predicate.to_string());
            });
        }
        held
    }

    /// **What a page asks of its reader** (ADR-0307): whether `predicate`,
    /// one with no parameters, holds for `session`'s principal, answered as
    /// `requires` answers it, and told to no refusal: the page is rendered
    /// with the answer, before any press.
    pub fn answers(&self, predicate: &str, session: &str) -> Result<bool, String> {
        self.holds(predicate, &[], session, &std::collections::BTreeMap::new())
    }

    pub(crate) fn holds(
        &self,
        predicate: &str,
        bound: &[&Val],
        session: &str,
        host: &std::collections::BTreeMap<String, HostFn>,
    ) -> Result<bool, String> {
        match predicate {
            "SignedIn" => Ok(self.principals.of(session).is_some()),
            "OwnsPost" => {
                let Some(principal) = self.principals.of(session) else {
                    return Ok(false);
                };
                let [Val::String(post)] = bound else {
                    return Err(format!(
                        "OwnsPost takes one post id, and was given {bound:?}"
                    ));
                };
                let thread = host
                    .get("feed:data/posts#thread")
                    .ok_or("OwnsPost reads a post's author through feed:data/posts#thread")?;
                match thread(&[Val::String(post.clone())])?.as_slice() {
                    [Val::Result(Ok(Some(found)))] => Ok(author_of(found) == Some(&principal.user)),
                    [Val::Result(Err(_))] => Ok(false),
                    other => Err(format!("posts#thread answered {other:?}")),
                }
            }
            // TRACK SEAM (messages): `MayMessage(to)`, the session's principal
            // may message `to`, read through the command's own operations, so
            // within its transaction, as `OwnsPost(post)` is.
            "MayMessage" => crate::messages::may_message(self.principals.of(session), bound, host),
            // TRACK SEAM (reviews): `MayRate(store)`, the session's
            // principal's latest order delivered, from `store` and not yet
            // rated by them, read through the command's own operations, so
            // within its transaction, as `OwnsPost(post)` is.
            "MayRate" => crate::reviews::may_rate(self.principals.of(session), bound, host),
            other => Err(format!(
                "the development deployment has no authorization predicate `{other}`"
            )),
        }
    }
}

/// **What a reader is told when a predicate refuses** (ADR-0302), in this
/// deployment's words: a program may declare its own (`predicate SignedIn
/// says "…"`), told in their place. `None` for a predicate this deployment
/// cannot evaluate, which the host refuses to serve a program requiring.
/// Each names the need, never what the predicate read: `OwnsPost` does not
/// say whose the post is.
pub fn says(predicate: &str) -> Option<&'static str> {
    Some(match predicate {
        "SignedIn" => "Sign in to do this.",
        "OwnsPost" => "Only its author can do this.",
        // TRACK SEAM (messages).
        "MayMessage" => "You can't send this person a message.",
        // TRACK SEAM (reviews).
        "MayRate" => "You can rate each store of your latest order once, after it's delivered.",
        _ => return None,
    })
}

thread_local! {
    /// **The predicate `requires` refused**, on the thread that ran the
    /// command: the command's route answers it as its own case (403), and
    /// takes it before the command runs so that none is left from another.
    static REFUSED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// **The predicate the last command on this thread was refused by**, taken.
pub fn take_refusal() -> Option<String> {
    REFUSED.with(|r| r.borrow_mut().take())
}

/// The engine reported an explicit compiled-predicate denial. Evaluation
/// failures never enter here, even when their text resembles a denial.
pub(crate) fn record_refusal(predicate: &str) {
    REFUSED.with(|r| {
        r.borrow_mut().get_or_insert_with(|| predicate.to_string());
    });
}

/// A post record's `author.id`.
fn author_of(post: &Val) -> Option<&String> {
    let Val::Record(fields) = post else {
        return None;
    };
    let (_, Val::Record(author)) = fields.iter().find(|(k, _)| k == "author")? else {
        return None;
    };
    match author.iter().find(|(k, _)| k == "id")? {
        (_, Val::String(id)) => Some(id),
        _ => None,
    }
}

/// **An ID token's claims, checked against what was sent** (Core
/// §3.1.3.7): the issuer exactly, this client in the audience, not expired,
/// and the nonce this sign-in sent.
pub fn check_claims(
    claims: &Claims,
    provider: &dyn Provider,
    nonce: &str,
) -> Result<(), &'static str> {
    if claims.iss != provider.issuer() {
        return Err("the token is another issuer's");
    }
    if !claims.aud.iter().any(|a| *a == provider.client_id()) {
        return Err("the token is not for this client");
    }
    if claims.exp <= now_secs() {
        return Err("the token expired");
    }
    match &claims.nonce {
        Some(n) if same(n, nonce) => {}
        _ => return Err("the token's nonce is not this sign-in's"),
    }
    if claims.sub.is_empty() {
        return Err("the token names no subject");
    }
    Ok(())
}

/// **Does an unsafe request come from this origin?** (OWASP's CSRF
/// Prevention Cheat Sheet, "Fetch Metadata headers", with its "mandatory"
/// fallback to `Origin`; the decision Go 1.25's `CrossOriginProtection`
/// makes.) GET, HEAD and OPTIONS change nothing and pass. Otherwise:
/// `Sec-Fetch-Site` must be `same-origin` or `none` where a browser sends it;
/// where it sends none, `Origin`'s host must be the request's `Host`; and a
/// request with neither came from no browser, which carries no one's cookie
/// unasked, and passes.
pub fn same_origin(method: &str, headers: &str) -> Result<(), String> {
    if matches!(method, "GET" | "HEAD" | "OPTIONS") {
        return Ok(());
    }
    if let Some(site) = header(headers, "sec-fetch-site") {
        return match site.to_ascii_lowercase().as_str() {
            "same-origin" | "none" => Ok(()),
            other => Err(format!(
                "a {other} request is refused: it changes something"
            )),
        };
    }
    if let Some(origin) = header(headers, "origin") {
        let host = header(headers, "host").unwrap_or_default();
        let from = origin.split_once("://").map(|(_, h)| h).unwrap_or("");
        if from.is_empty() || !from.eq_ignore_ascii_case(host) {
            return Err(format!(
                "a request from `{origin}` to `{host}` is refused: it changes something"
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HTTP, as the track's routes need it
// ---------------------------------------------------------------------------

/// A header's value, by its name in any case.
pub fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// **A cookie's value, by its name**: the one cookie of that name, exactly,
/// in the request's `Cookie` headers. Two of one name are none: a browser
/// keeps one cookie of each name, path and domain, and this host sets each
/// of its own at one path and no domain, so a second was set by another
/// origin (a sibling's `Domain` cookie, which a browser sends this host
/// too) or at another path, and which of them is this host's the request
/// does not say (RFC 6265bis-22 §5.8.3 orders them by path and creation,
/// neither of which tells).
pub fn cookie(headers: &str, name: &str) -> Option<String> {
    let mut named = headers
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("cookie").then_some(v)
        })
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| {
            // Only SP and HTAB, the `Cookie` header's own whitespace: a
            // Unicode trim took `\u{2000}__Host-pw-session`, a name no
            // browser holds to the prefix's rules and a sibling may set,
            // for this host's own (PortSwigger, "Cookie Chaos", 2025).
            let (k, v) = pair.trim_matches([' ', '\t']).split_once('=')?;
            (k == name).then_some(v)
        });
    let value = named.next()?;
    named.next().is_none().then(|| value.to_string())
}

/// `application/x-www-form-urlencoded`, or a query string, as pairs.
pub fn parse_form(text: &str) -> HashMap<String, String> {
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect()
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match (digit(bytes[i + 1]), digit(bytes[i + 2])) {
                (Some(hi), Some(lo)) => {
                    out.push(hi * 16 + lo);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encoding of everything but RFC 3986's unreserved characters.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Text safe in HTML's text and in a quoted attribute.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// **An answer of the track's**: a page, a redirect or text, and the
/// cookies it sets. Every one is kept by no cache (ADR-0184).
pub struct Reply {
    status: u16,
    location: Option<String>,
    cookies: Vec<String>,
    mime: &'static str,
    body: String,
}

impl Reply {
    /// A page of this server's own: a sign-in that was not completed.
    pub(crate) fn page(status: u16, title: &str, main: &str) -> Reply {
        Reply::html(status, title, "", main)
    }

    /// **A page of the development provider's**, which says first that it
    /// is not production.
    pub(crate) fn provider_page(status: u16, title: &str, main: &str) -> Reply {
        Reply::html(
            status,
            title,
            "<p id=\"not-production\" role=\"note\">Development identity provider: not \
             for production. It runs only in a development deployment on this machine, and \
             keeps its accounts in memory.</p>",
            main,
        )
    }

    fn html(status: u16, title: &str, banner: &str, main: &str) -> Reply {
        Reply {
            status,
            location: None,
            cookies: Vec::new(),
            mime: "text/html; charset=utf-8",
            body: format!(
                "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
                 <title>{0}</title></head><body>{banner}\
                 <main><h1>{0}</h1>{main}</main></body></html>",
                escape(title)
            ),
        }
    }

    pub(crate) fn redirect(location: &str, cookies: Vec<String>) -> Reply {
        Reply {
            status: 303,
            location: Some(location.to_string()),
            cookies,
            mime: "text/plain; charset=utf-8",
            body: String::new(),
        }
    }

    fn text(status: u16, body: &str) -> Reply {
        Reply {
            status,
            location: None,
            cookies: Vec::new(),
            mime: "text/plain; charset=utf-8",
            body: body.to_string(),
        }
    }

    /// The response as bytes. A fresh session's cookie goes with it unless
    /// the reply sets the session itself.
    pub(crate) fn bytes(&self, session: &str, fresh: bool, cookies: Cookies) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            303 => "See Other",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            409 => "Conflict",
            _ => "",
        };
        let mut head = format!(
            "HTTP/1.1 {} {reason}\r\ncontent-type: {}\r\ncontent-length: {}\r\n{}{}",
            self.status,
            self.mime,
            self.body.len(),
            super::NOSNIFF,
            super::PRIVATE
        );
        if let Some(location) = &self.location {
            head.push_str(&format!("location: {location}\r\n"));
        }
        // An identity's page runs nothing (`csp::BARE`).
        if self.mime.starts_with("text/html") {
            head.push_str(&format!(
                "content-security-policy: {}\r\n",
                crate::csp::BARE
            ));
        }
        let named = format!("set-cookie: {}=", cookies.session);
        let sets_session = self.cookies.iter().any(|c| c.starts_with(&named));
        if fresh && !sets_session {
            head.push_str(&cookies.session_line(session));
        }
        for c in &self.cookies {
            head.push_str(c);
        }
        head.push_str("connection: close\r\n\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(self.body.as_bytes());
        out
    }

    fn write(&self, stream: &mut impl Write, session: &str, fresh: bool, cookies: Cookies) {
        let _ = stream.write_all(&self.bytes(session, fresh, cookies));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    struct PausedRevocation {
        entered: Arc<std::sync::Barrier>,
        release: Arc<std::sync::Barrier>,
        fails: bool,
    }

    impl Kept for PausedRevocation {
        fn session(
            &self,
            _hash: &[u8],
            _life: &SessionLifetimes,
        ) -> Result<Option<SessionIdentity>, String> {
            self.entered.wait();
            self.release.wait();
            if self.fails {
                Err("authority read unavailable".into())
            } else {
                Ok(None)
            }
        }
        fn inspect(
            &self,
            _hash: &[u8],
            _life: &SessionLifetimes,
        ) -> Result<Option<SessionIdentity>, String> {
            Ok(None)
        }
        fn open(&self, _hash: &[u8], _p: &Principal, _epoch: &[u8; 16]) -> Result<(), String> {
            Ok(())
        }
        fn close(&self, _hash: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn begin_sign_in(&self, _hash: &[u8], _nonce: &str, _verifier: &str) -> Result<(), String> {
            Ok(())
        }
        fn take_sign_in(&self, _hash: &[u8]) -> Result<Option<(String, String, Duration)>, String> {
            Ok(None)
        }
    }

    fn an_unrelated_admission_cannot_cancel_this_revocation(fails: bool) {
        let principals = Principals::default();
        principals.set_accounts(true);
        principals.open("target", Principal::guest("target"));
        let entered = Arc::new(std::sync::Barrier::new(2));
        let release = Arc::new(std::sync::Barrier::new(2));
        principals.keep_in(Arc::new(PausedRevocation {
            entered: entered.clone(),
            release: release.clone(),
            fails,
        }));
        std::thread::scope(|scope| {
            let request = scope.spawn(|| principals.refresh("target"));
            entered.wait();
            principals.open("unrelated", Principal::guest("unrelated"));
            release.wait();
            request
                .join()
                .expect("authority request completed normally");
        });
        assert!(
            principals.of("target").is_none(),
            "an unrelated session cannot suppress authoritative revocation/refusal"
        );
        assert!(
            principals.of("unrelated").is_some(),
            "the other session stays live"
        );
    }

    #[test]
    fn an_unrelated_admission_does_not_suppress_a_revoked_session() {
        an_unrelated_admission_cannot_cancel_this_revocation(false);
    }

    #[test]
    fn an_unrelated_admission_does_not_suppress_an_authority_read_failure() {
        an_unrelated_admission_cannot_cancel_this_revocation(true);
    }

    type ScriptedRead = Box<dyn FnOnce() -> Result<Option<SessionIdentity>, String> + Send>;

    /// **A session source whose reads a test scripts** (ADR-0389, amended
    /// 2026-11-02): each admission read runs the next script, in the order
    /// the reads begin; inspection, open and close keep what it holds. A read
    /// no script was written for fails, so a test counts reads by what is
    /// left.
    #[derive(Default)]
    struct Scripted {
        reads: Mutex<std::collections::VecDeque<ScriptedRead>>,
        held: Mutex<Option<SessionIdentity>>,
    }

    impl Scripted {
        fn then(
            &self,
            read: impl FnOnce() -> Result<Option<SessionIdentity>, String> + Send + 'static,
        ) {
            self.reads
                .lock()
                .expect("scripted reads")
                .push_back(Box::new(read));
        }
        fn unread(&self) -> usize {
            self.reads.lock().expect("scripted reads").len()
        }
    }

    impl Kept for Scripted {
        fn session(
            &self,
            _: &[u8],
            _: &SessionLifetimes,
        ) -> Result<Option<SessionIdentity>, String> {
            let next = self.reads.lock().expect("scripted reads").pop_front();
            next.map_or_else(|| Err("no read was scripted".into()), |read| read())
        }
        fn inspect(
            &self,
            _: &[u8],
            _: &SessionLifetimes,
        ) -> Result<Option<SessionIdentity>, String> {
            Ok(self.held.lock().expect("held").clone())
        }
        fn open(&self, _: &[u8], principal: &Principal, epoch: &[u8; 16]) -> Result<(), String> {
            *self.held.lock().expect("held") = Some(SessionIdentity {
                principal: principal.clone(),
                epoch: *epoch,
            });
            Ok(())
        }
        fn close(&self, _: &[u8]) -> Result<(), String> {
            *self.held.lock().expect("held") = None;
            Ok(())
        }
        fn begin_sign_in(&self, _: &[u8], _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn take_sign_in(&self, _: &[u8]) -> Result<Option<(String, String, Duration)>, String> {
            Ok(None)
        }
    }

    /// **`n` parties meeting, within a bound**: each `arrive` waits until
    /// `n` have, or until the bound passes, and says which. A party that
    /// never comes fails the test's assertion, never hangs it.
    pub(crate) struct Meeting {
        arrived: Mutex<usize>,
        all: std::sync::Condvar,
        n: usize,
    }

    impl Meeting {
        pub(crate) fn of(n: usize) -> Arc<Meeting> {
            Arc::new(Meeting {
                arrived: Mutex::new(0),
                all: std::sync::Condvar::new(),
                n,
            })
        }
        /// True when all `n` arrived within ten seconds.
        pub(crate) fn arrive(&self) -> bool {
            let mut arrived = self.arrived.lock().expect("meeting");
            *arrived += 1;
            self.all.notify_all();
            let (arrived, waited) = self
                .all
                .wait_timeout_while(arrived, Duration::from_secs(10), |a| *a < self.n)
                .expect("meeting");
            !waited.timed_out() || *arrived >= self.n
        }
    }

    /// A signed-in reader held here, its sessions kept in `source` from now
    /// on, and the identity the source answers for it.
    fn kept_reader(source: Arc<Scripted>) -> (Principals, SessionIdentity) {
        let principals = Principals::default();
        principals.set_accounts(true);
        principals.open("reader", Principal::guest("ada"));
        let ReaderIdentity::Account(identity) = principals.bound_reader("reader") else {
            panic!("an account reader");
        };
        *source.held.lock().expect("held") = Some(identity.clone());
        principals.keep_in(source);
        (principals, identity)
    }

    /// **Two admissions of one session whose reads overlap are each
    /// answered** (ADR-0389, amended 2026-11-02): a page and its module, or
    /// a page and a command, read the session at once. Until then the
    /// second to finish was refused `Superseded`, because the first moved
    /// the session's ticket when it ended, and the request was answered 503.
    #[test]
    fn two_overlapping_admissions_of_one_session_are_each_answered() {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        let (meeting, met) = (Meeting::of(2), Arc::new(Mutex::new(Vec::new())));
        for _ in 0..2 {
            let (meeting, met, identity) = (meeting.clone(), met.clone(), identity.clone());
            source.then(move || {
                let both = meeting.arrive();
                met.lock().expect("met").push(both);
                Ok(Some(identity))
            });
        }
        let answers = std::thread::scope(|scope| {
            let first = scope.spawn(|| principals.admit("reader"));
            let second = scope.spawn(|| principals.admit("reader"));
            [first.join(), second.join()].map(|a| a.expect("admitted without panic"))
        });
        assert_eq!(
            *met.lock().expect("met"),
            [true, true],
            "both reads were under way at once"
        );
        for answer in answers {
            assert_eq!(answer, Ok(ReaderIdentity::Account(identity.clone())));
        }
        assert_eq!(source.unread(), 0, "each admission read its session once");
        assert_eq!(principals.of("reader"), Some(identity.principal));
    }

    /// **A read this host's sign-out overtook is read again** (ADR-0389,
    /// amended 2026-11-02): the read began before the session was closed
    /// here, so it may predate it; the request is answered from a second
    /// read, after the close, and is no one. It is neither refused nor
    /// answered as the reader who signed out.
    #[test]
    fn an_admission_whose_read_a_sign_out_overtook_reads_again() {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        let signing_out = principals.clone();
        source.then(move || {
            let read = Ok(Some(identity));
            signing_out.sign_out("reader").expect("signed out");
            read
        });
        source.then(|| Ok(None));
        assert_eq!(principals.admit("reader"), Ok(ReaderIdentity::Anonymous));
        assert_eq!(
            source.unread(),
            0,
            "the overtaken read was read again, once"
        );
        assert!(
            principals.of("reader").is_none(),
            "nothing installed the old read"
        );
    }

    /// **A read another admission overtook answers its own request and
    /// installs nothing** (ADR-0389, amended 2026-11-02): an earlier read found
    /// the session signed in; a later admission read `later` and wrote this
    /// host's copy first. The earlier read still answers its request (its
    /// delivery inspects the source again), but never puts its principal back
    /// over the later write. A removal fails closed whichever read is later.
    fn overtaken_by(later: Result<Option<SessionIdentity>, String>) {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        let (entered, inside) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let earlier = identity.clone();
        source.then(move || {
            entered.send(()).expect("entered");
            released.recv().expect("released");
            Ok(Some(earlier))
        });
        let read = later.clone();
        source.then(move || read);
        let (first, second) = std::thread::scope(|scope| {
            let first = scope.spawn(|| principals.admit("reader"));
            inside.recv().expect("the first read is under way");
            let second = principals.admit("reader");
            release.send(()).expect("release");
            (first.join().expect("admitted without panic"), second)
        });
        let (answered, held) = match later {
            Ok(Some(later)) => (
                Ok(ReaderIdentity::Account(later.clone())),
                Some(later.principal),
            ),
            Ok(None) => (Ok(ReaderIdentity::Anonymous), None),
            Err(_) => (Err(AuthorityError::SourceUnavailable), None),
        };
        assert_eq!(
            (first, second, principals.of("reader")),
            (Ok(ReaderIdentity::Account(identity)), answered, held),
            "each answered from its own read; the copy here is the later write's"
        );
    }

    #[test]
    fn a_read_another_admission_overtook_never_reinstalls_a_revoked_principal() {
        overtaken_by(Ok(None));
    }

    #[test]
    fn a_read_another_admission_overtook_never_reinstalls_over_a_failed_read() {
        overtaken_by(Err("authority read unavailable".into()));
    }

    #[test]
    fn a_read_another_admission_overtook_never_installs_over_another_reader() {
        overtaken_by(Ok(Some(SessionIdentity {
            principal: Principal::guest("grace"),
            epoch: [7; 16],
        })));
    }

    /// **A removal another admission overtook still removes** (ADR-0389,
    /// amended 2026-11-02, from its review): the mirror of [`overtaken_by`].
    /// The earlier read found no one, or failed (`fails`); a later admission
    /// read the reader and wrote this host's copy first. The earlier read
    /// answers its own request and still removes the copy: a removal fails
    /// closed whichever read is later. Until the review no test held this:
    /// a removal made only where nothing was written meanwhile passed every
    /// test, since [`overtaken_by`]'s overtaken read always found someone.
    fn an_overtaken_removal_still_removes(fails: bool) {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        let (entered, inside) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        source.then(move || {
            entered.send(()).expect("entered");
            released.recv().expect("released");
            if fails {
                Err("authority read unavailable".into())
            } else {
                Ok(None)
            }
        });
        let later = identity.clone();
        source.then(move || Ok(Some(later)));
        let (first, second) = std::thread::scope(|scope| {
            let first = scope.spawn(|| principals.admit("reader"));
            inside.recv().expect("the first read is under way");
            let second = principals.admit("reader");
            release.send(()).expect("release");
            (first.join().expect("admitted without panic"), second)
        });
        let removal = if fails {
            Err(AuthorityError::SourceUnavailable)
        } else {
            Ok(ReaderIdentity::Anonymous)
        };
        assert_eq!(
            (first, second, principals.of("reader")),
            (removal, Ok(ReaderIdentity::Account(identity)), None),
            "each answered from its own read; the overtaken removal still removed the copy"
        );
    }

    #[test]
    fn a_read_of_no_one_another_admission_overtook_still_removes_the_copy() {
        an_overtaken_removal_still_removes(false);
    }

    #[test]
    fn a_failed_read_another_admission_overtook_still_removes_the_copy() {
        an_overtaken_removal_still_removes(true);
    }

    /// **A close between an admission's read and its locks is seen**
    /// (ADR-0389, amended 2026-11-02, from its review): the tickets are
    /// compared under the gate and the sessions lock, never before them. The
    /// read returns; the test, holding the sessions lock, waits until the
    /// admission holds the gate, past any comparison made before the locks,
    /// then closes the session as `close` does and lets go. The admission
    /// reads again, and is no one. Until the review no test held this: a
    /// comparison made right after the read, before the locks, passed every
    /// test, and installed the closed session's stale read.
    #[test]
    fn a_close_between_the_read_and_the_locks_is_seen() {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        let (entered, inside) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        source.then(move || {
            entered.send(()).expect("entered");
            released.recv().expect("released");
            Ok(Some(identity))
        });
        source.then(|| Ok(None));
        let mut waited = Duration::ZERO;
        let answer = std::thread::scope(|scope| {
            let admission = scope.spawn(|| principals.admit("reader"));
            inside.recv().expect("the read is under way");
            let gate = principals.command_gate("reader");
            {
                let mut sessions = principals.0.sessions.write().expect("principals");
                release.send(()).expect("release");
                // Until the admission holds the gate, within a bound: a probe
                // that takes it lets it go at once.
                let since = std::time::Instant::now();
                while gate.try_write().is_ok() && since.elapsed() < Duration::from_secs(10) {
                    std::thread::yield_now();
                }
                waited = since.elapsed();
                sessions.remove("reader");
                principals.authority_moved("reader");
            }
            admission.join().expect("admitted without panic")
        });
        assert_eq!(
            (
                answer,
                principals.of("reader"),
                source.unread(),
                waited < Duration::from_secs(10)
            ),
            (Ok(ReaderIdentity::Anonymous), None, 0, true),
            "the admission held the gate, and the closed session's read was read again, never \
             installed"
        );
    }

    /// **An admission reads its session a bounded number of times**
    /// (ADR-0389, amended 2026-11-02): a session this host opens or closes
    /// during each of its reads is refused `Superseded` after
    /// [`ADMISSION_READS`] reads, never waited for without end.
    #[test]
    fn an_admission_overtaken_at_every_read_is_refused_after_its_bound() {
        let source = Arc::new(Scripted::default());
        let (principals, identity) = kept_reader(source.clone());
        for _ in 0..=ADMISSION_READS {
            let (closing, identity) = (principals.clone(), identity.clone());
            source.then(move || {
                closing.close("reader");
                Ok(Some(identity))
            });
        }
        assert_eq!(principals.admit("reader"), Err(AuthorityError::Superseded));
        assert_eq!(source.unread(), 1, "exactly ADMISSION_READS reads");
        assert!(
            principals.of("reader").is_none(),
            "no overtaken read installed"
        );
    }

    use std::collections::BTreeMap;

    /// The development model the track started from, as `Server::run` held
    /// it inline before ADR-0253, is the guest model: a session is signed in,
    /// no session is not, and a predicate the deployment does not know is an
    /// error.
    #[test]
    fn requires_starts_as_the_development_model() {
        let identity = Identity::default();
        let host = BTreeMap::new();
        assert_eq!(identity.requires("SignedIn", &[], "s-1", &host), Ok(true));
        assert_eq!(identity.requires("SignedIn", &[], "", &host), Ok(false));
        assert!(identity.requires("Admin", &[], "s-1", &host).is_err());
    }

    /// **PKCE's S256 is RFC 7636's** (Appendix B): its worked example's
    /// verifier gives its challenge.
    #[test]
    fn s256_is_rfc_7636s_worked_example() {
        assert_eq!(
            s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let verifier = token();
        assert!(is_verifier(&verifier), "{verifier}");
        assert_eq!(verifier.len(), 43);
        assert_ne!(verifier, token());
    }

    /// **`PW_ORIGIN` is an origin** (ADR-0311): a scheme, a host and a
    /// port, and nothing after them, which every absolute address the host
    /// makes is written with.
    #[test]
    fn an_origin_is_a_scheme_a_host_and_a_port() {
        for (given, read) in [
            ("https://kiokun.com", "https://kiokun.com"),
            ("https://kiokun.com/", "https://kiokun.com"),
            ("http://127.0.0.1:3143", "http://127.0.0.1:3143"),
            ("http://[::1]:3000", "http://[::1]:3000"),
            ("https://[::1]", "https://[::1]"),
            (
                "https://a_b.xn--wgv71a.example",
                "https://a_b.xn--wgv71a.example",
            ),
        ] {
            assert_eq!(
                Deployment::origin_checked(given).as_deref(),
                Ok(read),
                "{given}"
            );
        }
        for refused in [
            "kiokun.com",
            "ftp://kiokun.com",
            "https://",
            "https://kiokun.com/app",
            "https://kiokun.com?a=1",
            "https://kiokun.com#top",
            "https://user:pass@kiokun.com",
            "https://kio kun.com",
            "https://kiokun.com:notaport",
            "https://kiokun.com:",
            "https://kiokun.com:99999",
            "https://kiokun.com:+443",
            "https://:443",
            "https://[kiokun.com]",
            "https://[::1]443",
            "https://日本.example",
        ] {
            assert!(Deployment::origin_checked(refused).is_err(), "{refused}");
        }
    }

    /// **A session's cookie**: HttpOnly and SameSite=Lax always, Secure
    /// where it is asked; a deployment asks it everywhere but plain HTTP on
    /// this machine.
    #[test]
    fn a_cookie_is_http_only_and_secure_outside_this_machine() {
        let line = cookie_line("pw-session", "s-1", "/", None, false);
        assert_eq!(
            line,
            "set-cookie: pw-session=s-1; Path=/; HttpOnly; SameSite=Lax\r\n"
        );
        let line = cookie_line("pw-session", "", "/", Some(0), true);
        assert!(line.ends_with("; Max-Age=0; Secure\r\n"), "{line}");
        let at = |origin: &str| Deployment {
            development: true,
            origin: origin.to_string(),
            session_keys: None,
        };
        for local in [
            "http://127.0.0.1:3143",
            "http://localhost:8080",
            "http://feed.localhost",
            "http://[::1]:3000",
        ] {
            assert!(at(local).loopback(), "{local}");
            assert!(!at(local).secure_cookies(), "{local}");
        }
        assert!(at("https://localhost").secure_cookies());
        for public in [
            "https://feed.example.com",
            "http://192.168.1.5:3143",
            "http://localhost.example.com",
        ] {
            assert!(!at(public).loopback(), "{public}");
            assert!(at(public).secure_cookies(), "{public}");
        }
    }

    /// **Where cookies are `Secure`, each is a `__Host-` cookie** (NEXT
    /// after L3, item 2): its name `__Host-` prefixed, set `Secure`, at
    /// `Path=/` and with no `Domain`, as RFC 6265bis-22 §4.1.3.2 asks of
    /// one, or a browser drops it. Where they are not, on plain HTTP on this
    /// machine, whose browsers refuse a `__Host-` cookie, the plain names at
    /// their own paths; a test's server's are those.
    #[test]
    fn a_secure_processs_cookies_are_host_cookies() {
        let secure = Cookies::signed(SessionKeys::made());
        for (name, path) in [(secure.session, "/"), (secure.sign_in, secure.sign_in_path)] {
            assert!(name.starts_with("__Host-pw-"), "{name}");
            let line = cookie_line(name, "v", path, Some(1), secure.secure);
            assert!(line.contains("; Path=/;"), "{line}");
            assert!(line.contains("; Secure"), "{line}");
            assert!(!line.to_ascii_lowercase().contains("domain"), "{line}");
        }
        assert_eq!(
            Cookies::plain(),
            Cookies {
                secure: false,
                session: "pw-session",
                sign_in: "pw-sign-in",
                sign_in_path: "/sign-in",
                keys: None,
            }
        );
        assert_eq!(
            Identity::default().cookies(),
            Cookies::plain(),
            "a test's server's"
        );
    }

    /// **An identity's cookies are its deployment's**: `configure` names
    /// them `__Host-` where the deployment's cookies are `Secure` (here a
    /// development deployment on this machine over HTTPS, which the guest
    /// model may run in), and plain on plain HTTP on this machine.
    #[test]
    fn an_identitys_cookies_are_its_deployments() {
        for (origin, secure) in [
            ("https://localhost:8443", true),
            ("http://127.0.0.1:3143", false),
        ] {
            let identity = Identity::default();
            let keys = SessionKeys::made();
            let deployment = Deployment {
                development: true,
                origin: origin.to_string(),
                session_keys: Some(keys),
            };
            identity
                .configure(&deployment, None)
                .expect("the guest model, here");
            let its = if secure {
                Cookies::signed(keys)
            } else {
                Cookies::plain()
            };
            assert_eq!(identity.cookies(), its, "{origin}");
        }
    }

    /// **A deployment others can reach has a key, or does not start**; one on
    /// this machine over HTTPS makes one of its own, and one on plain HTTP
    /// here signs nothing.
    #[test]
    fn a_deployment_others_reach_signs_its_sessions_or_does_not_start() {
        let at = |development, origin: &str, session_keys| Deployment {
            development,
            origin: origin.to_string(),
            session_keys,
        };
        for (development, origin) in [
            (false, "https://feed.example.com"),
            (true, "https://feed.example.com"),
            (false, "http://192.168.1.5:3143"),
            (false, "https://localhost:8443"),
        ] {
            let why = at(development, origin, None).cookies().expect_err(origin);
            assert!(why.contains("PW_SESSION_KEYS"), "{why}");
            let keys = SessionKeys::made();
            assert_eq!(
                at(development, origin, Some(keys)).cookies(),
                Ok(Cookies::signed(keys)),
                "{origin}"
            );
        }
        // One whose public origin was not said is served no plain cookies.
        let unsaid = at(false, "http://127.0.0.1:3143", Some(SessionKeys::made()));
        let why = unsaid.cookies().expect_err("production, here");
        assert!(why.contains("PW_ORIGIN"), "{why}");
        let here = at(true, "https://localhost:8443", None);
        let (one, other) = (here.cookies().expect("here"), here.cookies().expect("here"));
        assert!(one.secure && one.keys.is_some());
        assert_ne!(one, other, "each process its own");
        assert_eq!(
            at(true, "http://127.0.0.1:3143", None).cookies(),
            Ok(Cookies::plain())
        );
    }

    /// **An account's user id is its issuer's and its `sub`'s**: another's
    /// where either differs, however the two are written side by side, and
    /// never a guest's.
    #[test]
    fn an_accounts_id_is_its_issuers_and_its_subs() {
        let one = provider_user("https://id.example", "104532");
        // As anyone computes it, so that a build cannot move its accounts.
        assert_eq!(one, "a-f4a2b8027375a3d8056a51d669c7125c");
        for (issuer, sub) in [
            ("https://id.example", "104533"),
            ("https://other.example", "104532"),
            ("https://id.example1", "04532"),
            ("https://id.exampl", "e104532"),
        ] {
            assert_ne!(provider_user(issuer, sub), one, "{issuer} {sub}");
        }
        assert!(guest_user("104532").starts_with("u-"));
    }

    /// **What the environment states is what is read**: its keys are its
    /// cookies', and keys that cannot be read are refused, not left out.
    #[test]
    fn a_deployment_is_what_the_environment_states() {
        use std::env::VarError;
        let read = |said: &[(&str, &str)]| {
            Deployment::stated(3143, |name| {
                let value = said.iter().find(|(n, _)| *n == name);
                value
                    .map(|(_, v)| v.to_string())
                    .ok_or(VarError::NotPresent)
            })
        };
        let public = [
            ("PW_DEPLOYMENT", "production"),
            ("PW_ORIGIN", "https://a.example"),
        ];
        let with = |keys| [public[0], public[1], ("PW_SESSION_KEYS", keys)];
        let key = token();
        let deployment = read(&with(&key)).expect("stated");
        assert!(!deployment.development && deployment.origin == "https://a.example");
        let keys = SessionKeys::read(&key).expect("a key");
        assert_eq!(deployment.cookies(), Ok(Cookies::signed(keys)));
        for unkeyed in [read(&public), read(&with(""))] {
            assert!(unkeyed.expect("stated").cookies().is_err());
        }
        assert!(read(&with(&key[..42])).is_err());
        for garbled in ["PW_DEPLOYMENT", "PW_ORIGIN", "PW_SESSION_KEYS"] {
            let stated = Deployment::stated(3143, |name| {
                Err(match name == garbled {
                    true => VarError::NotUnicode("k".into()),
                    false => VarError::NotPresent,
                })
            });
            assert!(stated.is_err(), "{garbled}");
        }
        let here = read(&[]).expect("stated");
        assert!(here.development && here.origin == "http://127.0.0.1:3143");
        for unknown in ["staging", ""] {
            assert!(read(&[("PW_DEPLOYMENT", unknown)]).is_err(), "`{unknown}`");
        }
    }

    /// **`PW_SESSION_KEYS` is the key that signs, and another it takes**,
    /// each 32 bytes; anything else is refused, and nothing of it is said.
    #[test]
    fn session_keys_are_read_whole_or_refused() {
        let (a, b, c) = (token(), token(), token());
        let one = SessionKeys::read(&a).expect("a key");
        assert_eq!(one.also, None);
        let two = SessionKeys::read(&format!("{b}, {a}")).expect("a new key and the last");
        assert_eq!(two.also, Some(one.signs));
        assert_ne!(two.signs, one.signs);
        let short = &a[..42];
        for refused in [
            "".to_string(),
            short.to_string(),
            format!("{a}A"),
            format!("{a}="),
            "A".repeat(43),
            base64url(b"changemechangemechangemechangeme"),
            format!("{a},"),
            format!(",{a}"),
            format!("{a},{a}"),
            format!("{a},{b},{c}"),
            format!("{a},{short}"),
        ] {
            let why = SessionKeys::read(&refused).expect_err(&refused);
            for key in [&a, &b, &c] {
                assert!(!why.contains(&key[..6]), "{why}");
            }
        }
        let shown = format!("{:?}", Cookies::signed(two));
        assert!(!shown.contains(&a) && !shown.contains(&b), "{shown}");
        assert!(shown.contains("SessionKey(..)"), "{shown}");
    }

    /// **A signed session is read back as its id, and nothing else is one**:
    /// not an id alone, one signed by another key, a signature of another id,
    /// a part of one, nor an empty id signed. A key's sessions are read while
    /// it is either of the two, and one the other signed is to be signed
    /// again.
    #[test]
    fn a_session_is_one_this_deployment_signed() {
        let (old, new, later) = (token(), token(), token());
        let cookies = |keys: &str| Cookies::signed(SessionKeys::read(keys).expect("keys"));
        let (ours, theirs) = (cookies(&old), cookies(&new));
        let value = |cookies: Cookies, id: &str| {
            let line = cookies.session_line(id);
            let rest = line.strip_prefix("set-cookie: __Host-pw-session=");
            rest.expect("its cookie")
                .split(';')
                .next()
                .expect("a value")
                .to_string()
        };
        let read = |cookies: Cookies, value: &str| {
            session_in(&format!("Cookie: __Host-pw-session={value}\r\n"), cookies)
        };
        let signed = value(ours, "s-ours");
        assert_ne!(signed, "s-ours");
        assert_eq!(read(ours, &signed).as_deref(), Some("s-ours"));
        let (_, tag) = signed.rsplit_once('.').expect("signed");
        // As anyone with the key computes it: Python's `hmac`, over
        // `pw.session.v1`, a zero byte and the id.
        let known = base64url(&std::array::from_fn::<u8, 32, _>(|n| n as u8));
        assert_eq!(
            value(cookies(&known), "s-ours"),
            "s-ours.tAQZk2hcPuQFVvaE_M1VRvlLmWoJP2ijpuuKiXlxFJU"
        );
        for refused in [
            "s-ours".to_string(),
            "s-ours.".to_string(),
            format!("s-theirs.{tag}"),
            format!("s-ours.x.{tag}"),
            format!(".{tag}"),
            tag.to_string(),
            signed[..signed.len() - 1].to_string(),
            format!("{signed}A"),
            value(theirs, "s-ours"),
            value(ours, ""),
        ] {
            assert_eq!(read(ours, &refused), None, "{refused}");
        }
        // The key changed, a host at a time: first the new one taken, then
        // signing, then the old one let go.
        let again = |cookies: Cookies, value: &str| {
            signs_again(&format!("Cookie: __Host-pw-session={value}\r\n"), cookies)
        };
        let taken = cookies(&format!("{old},{new}"));
        let changed = cookies(&format!("{new},{old}"));
        let anew = value(changed, "s-ours");
        assert_eq!(anew, value(theirs, "s-ours"));
        for (host, sent, stale) in [
            (taken, &signed, false),
            (taken, &anew, true),
            (changed, &signed, true),
            (changed, &anew, false),
            (theirs, &anew, false),
        ] {
            assert_eq!(read(host, sent).as_deref(), Some("s-ours"));
            assert_eq!(again(host, sent), stale);
        }
        let let_go = cookies(&format!("{later},{new}"));
        assert_eq!(read(let_go, &signed), None);
        assert!(!again(let_go, &signed) && !again(Cookies::plain(), "s-ours"));
    }

    /// **A request's session is its one session cookie, and nothing else of
    /// the request's**: not a header that writes the cookie's name in its
    /// value, as a `Referer` naming a page of this origin whose query wrote
    /// it, which browsers send before the `Cookie` header; not a cookie
    /// whose name ends in the session's, which a sibling origin may set, nor
    /// one whose value holds it; not two of its name; not an empty one; and,
    /// where cookies are `Secure`, not the plain name, which any origin of
    /// the site may set. Until 2026-11-16 the host took the text after the
    /// first `pw-session=` in the request's headers, and the third, fifth
    /// and sixth cases below named theirs.
    #[test]
    fn a_requests_session_is_its_one_session_cookie() {
        let (plain, secure) = (Cookies::plain(), Cookies::signed(SessionKeys::made()));
        // Each id signed where ids are, theirs too: a case below is refused
        // for where its cookie is, never for want of a signature.
        let sent = |headers: &str, cookies: Cookies| match cookies.keys {
            Some(keys) => headers
                .replace("s-ours", &keys.sign("s-ours"))
                .replace("s-theirs", &keys.sign("s-theirs")),
            None => headers.to_string(),
        };
        let ours = Some("s-ours");
        for (headers, cookies, named) in [
            ("Cookie: pw-session=s-ours\r\n", plain, ours),
            ("cookie: a=1; pw-session=s-ours; b=2\r\n", plain, ours),
            (
                "Referer: http://t/?pw-session=s-theirs\r\nCookie: pw-session=s-ours\r\n",
                plain,
                ours,
            ),
            ("Referer: http://t/?pw-session=s-theirs\r\n", plain, None),
            (
                "Cookie: xpw-session=s-theirs; pw-session=s-ours\r\n",
                plain,
                ours,
            ),
            (
                "Cookie: note=pw-session=s-theirs; pw-session=s-ours\r\n",
                plain,
                ours,
            ),
            (
                "Cookie: pw-session=s-theirs; pw-session=s-ours\r\n",
                plain,
                None,
            ),
            (
                "Cookie: pw-session=s-theirs\r\nCookie: pw-session=s-ours\r\n",
                plain,
                None,
            ),
            ("Cookie: pw-session=\r\n", plain, None),
            ("Cookie: __Host-pw-session=s-ours\r\n", secure, ours),
            (
                "Cookie: pw-session=s-theirs; __Host-pw-session=s-ours\r\n",
                secure,
                ours,
            ),
            ("Cookie: pw-session=s-theirs\r\n", secure, None),
            ("Cookie: __Host-pw-session=s-theirs\r\n", plain, None),
            // Whitespace a browser keeps in a name, which a Unicode trim
            // took away: a sibling may set such a cookie with `Domain`.
            (
                "Cookie: \u{2000}__Host-pw-session=s-theirs\r\n",
                secure,
                None,
            ),
            ("Cookie: \u{a0}__Host-pw-session=s-theirs\r\n", secure, None),
            ("Cookie: \u{85}__Host-pw-session=s-theirs\r\n", secure, None),
            (
                "Cookie: \u{2000}pw-session=s-theirs; pw-session=s-ours\r\n",
                plain,
                ours,
            ),
            // And a name in another case, which a browser that checks the
            // prefix by its exact case lets a sibling set.
            ("Cookie: __HOST-pw-session=s-theirs\r\n", secure, None),
            ("Cookie: PW-SESSION=s-theirs\r\n", plain, None),
            ("Cookie:\tpw-session=s-ours\t\r\n", plain, ours),
        ] {
            assert_eq!(
                session_in(&sent(headers, cookies), cookies).as_deref(),
                named,
                "{headers:?}"
            );
        }
    }

    /// **A development identity runs only in a development deployment on
    /// this machine**: the guest model is refused in production and at a
    /// public origin, and an identity the server does not know is refused,
    /// not guessed.
    #[test]
    fn the_guest_model_runs_only_in_development_on_this_machine() {
        let identity = Identity::default();
        let production = Deployment {
            development: false,
            origin: "http://127.0.0.1:3143".to_string(),
            session_keys: None,
        };
        assert!(identity.configure(&production, None).is_err());
        let public = Deployment {
            development: true,
            origin: "https://feed.example.com".to_string(),
            session_keys: Some(SessionKeys::made()),
        };
        assert!(identity.configure(&public, Some("guest")).is_err());
        assert!(
            identity
                .configure(&Deployment::development(3143), Some("ldap"))
                .is_err()
        );
        assert!(
            identity
                .configure(&Deployment::development(3143), None)
                .is_ok()
        );
        assert!(identity.describe().starts_with("guest"));
    }

    /// **A request that changes something comes from this origin**, as Go
    /// 1.25's `CrossOriginProtection` decides: Sec-Fetch-Site where a
    /// browser sends it, `Origin` against `Host` where it does not, and a
    /// request with neither is no browser's.
    #[test]
    fn an_unsafe_request_from_another_origin_is_refused() {
        let ok = |method: &str, headers: &str| same_origin(method, headers).is_ok();
        assert!(ok("GET", "Sec-Fetch-Site: cross-site\r\n"));
        assert!(ok("POST", "Sec-Fetch-Site: same-origin\r\nHost: t\r\n"));
        assert!(ok("POST", "Sec-Fetch-Site: none\r\n"));
        assert!(!ok("POST", "Sec-Fetch-Site: cross-site\r\n"));
        assert!(!ok("POST", "Sec-Fetch-Site: same-site\r\n"));
        // Sec-Fetch-Site decides where it is sent, whatever Origin says.
        assert!(!ok(
            "POST",
            "Sec-Fetch-Site: cross-site\r\nOrigin: http://t\r\nHost: t\r\n"
        ));
        assert!(ok("POST", "Origin: http://t:3143\r\nHost: t:3143\r\n"));
        assert!(!ok("POST", "Origin: http://evil.test\r\nHost: t:3143\r\n"));
        assert!(!ok(
            "POST",
            "Origin: http://t:3143.evil.test\r\nHost: t:3143\r\n"
        ));
        assert!(!ok("POST", "Origin: null\r\nHost: t\r\n"));
        assert!(!ok("DELETE", "origin: http://evil.test\r\nhost: t\r\n"));
        assert!(ok("POST", "Host: t\r\n"));
    }

    /// **An ID token is held to the sign-in that asked for it** (OpenID
    /// Connect Core §3.1.3.7).
    #[test]
    fn a_token_is_held_to_its_issuer_audience_expiry_and_nonce() {
        struct P;
        impl Provider for P {
            fn issuer(&self) -> String {
                "https://id.test".into()
            }
            fn client_id(&self) -> String {
                "c".into()
            }
            fn authorization_endpoint(&self) -> String {
                "https://id.test/authorize".into()
            }
            fn exchange(&self, _: &str, _: &str, _: &str) -> Result<Claims, String> {
                Err("unused".into())
            }
        }
        // Each nonce made as a sign-in makes its own (`start`), never one
        // written here.
        let (nonce, another) = (token(), token());
        let good = Claims {
            iss: "https://id.test".into(),
            sub: "u1".into(),
            aud: vec!["other".into(), "c".into()],
            exp: now_secs() + 60,
            nonce: Some(nonce.clone()),
            preferred_username: None,
            name: None,
        };
        assert_eq!(check_claims(&good, &P, &nonce), Ok(()));
        let wrong: [fn(&mut Claims); 5] = [
            |c| c.iss = "https://id.test/".into(),
            |c| c.aud = vec!["other".into()],
            |c| c.exp = now_secs() - 1,
            |c| c.nonce = None,
            |c| c.sub = String::new(),
        ];
        for (n, change) in wrong.iter().enumerate() {
            let mut claims = good.clone();
            change(&mut claims);
            assert!(check_claims(&claims, &P, &nonce).is_err(), "change {n}");
        }
        assert!(
            check_claims(&good, &P, &another).is_err(),
            "a token carrying another sign-in's nonce"
        );
    }

    /// **A fresh session's id is 128 random bits**, and a form's fields are
    /// read as a browser encodes them.
    #[test]
    fn ids_are_random_and_forms_are_decoded() {
        // No message names an id: a session id is a credential, and a
        // failure's message is a log.
        let (a, b) = (new_session_id(), new_session_id());
        assert!(a != b, "two fresh session ids are different");
        assert!(
            a.starts_with("s-") && a.len() == 34,
            "a fresh session id is `s-` and 32 more characters"
        );
        assert!(
            a[2..].bytes().all(|c| c.is_ascii_hexdigit()),
            "a fresh session id's 32 characters are hexadecimal digits"
        );
        let form = parse_form("handle=ada&name=Ada+L%C3%B6velace&bad=%zz&cut=%4");
        assert_eq!(form["handle"], "ada");
        assert_eq!(form["name"], "Ada Lövelace");
        assert_eq!(form["bad"], "%zz");
        assert_eq!(form["cut"], "%4");
        assert_eq!(encode("a b/c~"), "a%20b%2Fc~");
        assert_eq!(
            escape("<a href=\"x\">'&"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;"
        );
    }

    /// **The refusal a command's route answers** is the first predicate
    /// `requires` refused on this thread, taken once.
    #[test]
    fn a_refusal_is_taken_once() {
        let identity = Identity::default();
        identity.principals.set_accounts(true);
        let host = BTreeMap::new();
        let _ = take_refusal();
        assert_eq!(identity.requires("SignedIn", &[], "s-1", &host), Ok(false));
        assert_eq!(identity.requires("OwnsPost", &[], "s-1", &host), Ok(false));
        assert_eq!(take_refusal().as_deref(), Some("SignedIn"));
        assert_eq!(take_refusal(), None);
    }
}

#[cfg(test)]
mod invocation_tests {
    use super::*;

    #[test]
    fn a_read_keeps_its_actor_while_live_inspection_observes_revocation() {
        let p = Principals::default();
        p.set_accounts(true);
        p.open("reader", Principal::guest("alice"));
        let bound = p.bound_reader("reader");
        p.with_reader("reader", &bound, || {
            p.close("reader");
            assert_eq!(p.of("reader"), Some(Principal::guest("alice")));
            assert_eq!(p.bound_reader("reader"), bound);
            assert_eq!(
                p.inspect_reader("reader").expect("local inspection"),
                ReaderIdentity::Anonymous
            );
        });
        assert!(p.of("reader").is_none());
        assert_eq!(p.bound_reader("reader"), ReaderIdentity::Anonymous);
    }

    /// **Where no one signs in, no session is anyone's**: not one a database
    /// still keeps from a deployment that signed its readers in.
    #[test]
    fn a_kept_session_is_no_ones_where_no_one_signs_in() {
        struct Remembers(Mutex<usize>);
        impl Kept for Remembers {
            fn session(
                &self,
                _: &[u8],
                _: &SessionLifetimes,
            ) -> Result<Option<SessionIdentity>, String> {
                Ok(Some(SessionIdentity {
                    principal: Principal::guest("ada"),
                    epoch: [1; 16],
                }))
            }
            fn inspect(
                &self,
                hash: &[u8],
                life: &SessionLifetimes,
            ) -> Result<Option<SessionIdentity>, String> {
                self.session(hash, life)
            }
            fn open(&self, _: &[u8], _: &Principal, _: &[u8; 16]) -> Result<(), String> {
                Ok(())
            }
            fn close(&self, _: &[u8]) -> Result<(), String> {
                *self.0.lock().expect("closed") += 1;
                Ok(())
            }
            fn begin_sign_in(&self, _: &[u8], _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn take_sign_in(&self, _: &[u8]) -> Result<Option<(String, String, Duration)>, String> {
                Ok(None)
            }
        }
        let identity = Identity::default();
        let principals = identity.principals();
        let remembers = Arc::new(Remembers(Mutex::new(0)));
        principals.keep_in(remembers.clone());
        principals.set_accounts(true);
        let is_someone = |reader: Result<ReaderIdentity, AuthorityError>| {
            matches!(reader, Ok(ReaderIdentity::Account(_)))
        };
        assert!(is_someone(principals.inspect_reader("reader")), "control");
        assert!(is_someone(principals.admit("reader")), "control");

        let identity = Identity::default();
        let principals = identity.principals();
        principals.keep_in(remembers.clone());
        identity.use_no_sign_in();
        for reader in [
            principals.inspect_reader("reader"),
            principals.admit("reader"),
        ] {
            assert!(matches!(reader, Ok(ReaderIdentity::Anonymous)));
        }
        let held = identity.requires(
            "SignedIn",
            &[],
            "reader",
            &std::collections::BTreeMap::new(),
        );
        assert_eq!(held, Ok(false));
        principals.sign_out("reader").expect("signed out");
        assert_eq!(*remembers.0.lock().expect("closed"), 0, "it is not asked");
    }

    #[test]
    fn anonymous_and_nested_bindings_are_scoped_to_their_store_and_cookie() {
        let p = Principals::default();
        let other = Principals::default();
        for store in [&p, &other] {
            store.set_accounts(true);
            store.open("reader", Principal::guest("alice"));
            store.open("other-cookie", Principal::guest("bob"));
        }
        let alice = p.bound_reader("reader");
        p.with_reader("reader", &ReaderIdentity::Anonymous, || {
            assert!(p.of("reader").is_none());
            assert_eq!(p.user_of("other-cookie"), guest_user("bob"));
            assert_eq!(other.user_of("reader"), guest_user("alice"));
            p.with_reader("reader", &alice, || {
                assert_eq!(p.user_of("reader"), guest_user("alice"))
            });
            assert!(
                p.of("reader").is_none(),
                "the explicit anonymous outer binding is restored"
            );
        });
        assert_eq!(p.user_of("reader"), guest_user("alice"));
    }

    #[test]
    fn authority_source_failures_are_bounded_without_borrowing_cached_identity() {
        struct Source {
            unavailable: AtomicBool,
            identity: SessionIdentity,
        }
        impl Kept for Source {
            fn session(
                &self,
                hash: &[u8],
                life: &SessionLifetimes,
            ) -> Result<Option<SessionIdentity>, String> {
                self.inspect(hash, life)
            }
            fn inspect(
                &self,
                _: &[u8],
                _: &SessionLifetimes,
            ) -> Result<Option<SessionIdentity>, String> {
                if self.unavailable.load(Ordering::SeqCst) {
                    Err("private-backend-fixture-do-not-log".into())
                } else {
                    Ok(Some(self.identity.clone()))
                }
            }
            fn open(&self, _: &[u8], _: &Principal, _: &[u8; 16]) -> Result<(), String> {
                Ok(())
            }
            fn close(&self, _: &[u8]) -> Result<(), String> {
                Ok(())
            }
            fn begin_sign_in(&self, _: &[u8], _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn take_sign_in(&self, _: &[u8]) -> Result<Option<(String, String, Duration)>, String> {
                Ok(None)
            }
        }
        let p = Principals::default();
        p.set_accounts(true);
        p.open("reader", Principal::guest("fixture"));
        let bound = p.bound_reader("reader");
        let actor = p.command_actor("reader").expect("admitted neighbor");
        actor.ensure_current().expect("current neighbor");
        let ReaderIdentity::Account(identity) = bound.clone() else {
            panic!("account fixture")
        };
        let backend = Arc::new(Source {
            unavailable: AtomicBool::new(true),
            identity,
        });
        p.keep_in(backend.clone());
        let failures = [
            p.inspect_reader("reader")
                .expect_err("source failure refuses inspection")
                .to_string(),
            p.command_actor("reader")
                .expect_err("source failure refuses admission")
                .to_string(),
            actor
                .ensure_current()
                .expect_err("source failure refuses existing actor")
                .to_string(),
        ];
        for failure in failures {
            assert!(
                failure == "session authority source is unavailable",
                "authority diagnostics must expose only a bounded failure category"
            );
        }
        assert!(
            p.of("reader").is_some(),
            "a cached principal is present but grants no authority"
        );
        assert!(
            actor.ensure_local_current().is_err(),
            "persistent authority cannot use a local fence"
        );
        let admission = p
            .admit("reader")
            .expect_err("failed admission refuses cached identity");
        assert!(
            admission.to_string() == "session authority source is unavailable",
            "admission diagnostics are bounded too"
        );
        assert!(
            p.of("reader").is_none(),
            "failed admission removes the cached principal"
        );
        backend.unavailable.store(false, Ordering::SeqCst);
        actor
            .ensure_current()
            .expect("same-generation source recovery");
        assert!(
            p.admit("reader")
                .expect("same-generation admission recovery")
                == bound,
            "recovery installs only the successful source generation"
        );
        assert!(
            p.inspect_reader("reader").expect("recovered source") == bound,
            "successful authority retains the exact reader generation"
        );
    }

    #[test]
    fn debug_output_never_discloses_session_authority_or_principal_fields() {
        let session = "debug-fixture-cookie-do-not-log";
        let principal = Principal {
            user: "debug-fixture-user-do-not-log".into(),
            handle: "debug-fixture-handle-do-not-log".into(),
            name: "debug-fixture-name-do-not-log".into(),
            issuer: "debug-fixture-issuer-do-not-log".into(),
        };
        let p = Principals::default();
        p.set_accounts(true);
        p.open(session, principal.clone());
        let other_session = "debug-other-cookie-do-not-log";
        let other_principal = Principal::guest("debug-other-principal-do-not-log");
        p.open(other_session, other_principal.clone());
        let other_reader = p.bound_reader(other_session);
        let reader = p.bound_reader(session);
        let actor = p.command_actor(session).expect("current fixture authority");
        let held = p.0.sessions.read().expect("fixture sessions");
        let identity = SessionIdentity {
            principal: principal.clone(),
            epoch: held.get(session).expect("opened fixture").epoch,
        };
        let epoch_debug = format!("{:?}", identity.epoch);
        assert!(
            reader != other_reader,
            "distinct opaque readers retain different identities"
        );
        assert!(
            reader.partition(session) != other_reader.partition(other_session),
            "redacted Debug never becomes a partition key"
        );
        assert!(
            format!("{reader:?}") == format!("{other_reader:?}"),
            "private identities share only their non-identifying debug kind"
        );
        let snapshots = [
            ("principal", format!("{principal:?} {principal:#?}")),
            ("generation", format!("{identity:?} {identity:#?}")),
            ("reader", format!("{reader:?} {reader:#?}")),
            ("actor", format!("{actor:?} {actor:#?}")),
            ("store", format!("{p:?} {p:#?}")),
            (
                "held",
                format!("{:?}", held.get(session).expect("opened fixture")),
            ),
        ];
        drop(held);
        let secrets = [
            session,
            &principal.user,
            &principal.handle,
            &principal.name,
            &principal.issuer,
            &epoch_debug,
            other_session,
            &other_principal.user,
            &other_principal.handle,
            &other_principal.name,
        ];
        let leaking: Vec<_> = snapshots
            .iter()
            .filter_map(|(kind, snapshot)| {
                secrets
                    .iter()
                    .any(|secret| snapshot.contains(secret))
                    .then_some(*kind)
            })
            .collect();
        assert!(
            leaking.is_empty(),
            "identity Debug disclosed private fields in: {leaking:?}"
        );
        actor
            .ensure_current()
            .expect("debugging retains current authority");
        assert!(
            p.of(session) == Some(principal),
            "debugging retains principal data"
        );
        assert!(
            p.inspect_reader(session).expect("inspection") == reader,
            "debugging retains the reader generation"
        );
    }

    #[test]
    fn a_panicking_read_restores_the_previous_invocation_binding() {
        let p = Principals::default();
        p.set_accounts(true);
        p.open("reader", Principal::guest("alice"));
        let bound = p.bound_reader("reader");
        p.with_reader("reader", &ReaderIdentity::Anonymous, || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                p.with_reader("reader", &bound, || panic!("fixture read unwinds"));
            }));
            assert!(result.is_err(), "the read actually unwinds");
            assert!(
                p.of("reader").is_none(),
                "unwinding restores explicit anonymous context"
            );
        });
        assert_eq!(p.user_of("reader"), guest_user("alice"));
    }
}

#[cfg(test)]
mod transition_tests {
    use super::*;

    #[test]
    fn transition_proof_is_private_scoped_and_retired_after_return_or_unwind() {
        let principals = Principals::default();
        principals.set_accounts(true);
        let principal = Principal {
            user: "target".into(),
            handle: "@target".into(),
            name: "Target".into(),
            issuer: "fixture".into(),
        };
        let opened = principals
            .sign_in("new-session", principal.clone())
            .unwrap();
        for unwind in [false, true] {
            let mut proof = SignedIn {
                guest: "old",
                session: "new-session",
                principal: &principal,
                target: opened.clone(),
                target_session: "new-session".into(),
                previous_guest: guest_user("old"),
                principals: principals.clone(),
            };
            proof.guest = "forged-source";
            proof.session = "forged-target";
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                proof.invoke("joined", || {
                    let observed = (
                        principals.transition_previous("new-session", "joined"),
                        principals.transition_previous("new-session", "other"),
                        principals.transition_previous("forged-target", "joined"),
                        Principals::default().transition_previous("new-session", "joined"),
                        principals.user_of("new-session"),
                    );
                    if unwind {
                        // Resume an unwind without invoking a global panic
                        // hook. Assertions stay outside the caught scope.
                        std::panic::resume_unwind(Box::new(()));
                    }
                    observed
                })
            }));
            assert_eq!(result.is_err(), unwind);
            if let Ok((previous, other_root, other_session, other_instance, current)) = result {
                assert_eq!(previous, Some(guest_user("old")));
                assert_eq!(other_root, None);
                assert_eq!(other_session, None);
                assert_eq!(other_instance, None);
                assert_eq!(current, "target");
            }
            assert_eq!(
                principals.transition_previous("new-session", "joined"),
                None
            );
            assert!(principals.invocation_reader("new-session").is_none());
        }
    }
}
