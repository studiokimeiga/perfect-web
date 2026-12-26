# ADR-0258: accounts and sign-in, Pleris the relying party and the provider the deployment's

Status: accepted at its merge, 2026-10-07, under the owner's delegation of
2026-10-02; proposed by track `identity` (W1, `track/identity`), under the
integrator's rulings of 2026-10-07 (docs/PARALLEL.md, "The integrator's
rulings"). Date: 2026-10-07. Milestone: E14, the owner's Twitter list, item
4 (NEXT 22's fourth).

## Context

- **`requires SignedIn` was a development model.** The server told every
  non-empty session it was signed in (ADR-0115, `Identity::requires`, pinned
  by `requires_starts_as_the_development_model`). No session had a user.
  Every guest posted as a user named for its session (ADR-0220).
- **The charter says Pleris is not an identity provider** (NEXT 22's item
  4: "OIDC behind a deployment's interface, and a local provider that is
  plainly not production"). Charter §17.5 asks tests of "CSRF for commands",
  "session fixation" and "cross-user cache leakage"; §15.6 test 12: "User
  A's cart can never be observed by User B".
- **What the server did with sessions, read before changing it:**
  - A fresh session's id was the process id plus a counter: the next
    visitor's id could be guessed.
  - The cookie was `pw-session=..; Path=/; SameSite=Lax`, readable by any
    script on the page.
  - A command was run for any request that carried a session's cookie, from
    any origin. `SameSite=Lax` held a cross-site POST back, and nothing else
    did.

## Research

- **OpenID Connect Core 1.0** (openid.net, read 2026-10-07):
  - §3.1.2.1: an authentication request carries `scope` with `openid`,
    `response_type=code`, `client_id` and `redirect_uri`; `state` and
    `nonce` are optional but recommended.
  - §3.2.2.5: "Clients MUST verify that the state value is equal to the
    value of state parameter in the Authorization Request."
  - §3.1.3.7, ID token validation: the issuer "MUST exactly match" `iss`;
    "the aud (audience) Claim contains its client_id"; "the current time
    MUST be before" `exp`; "If a nonce value was sent ... its value checked".
  - §2: `sub` is "locally unique and never reassigned ... within the
    Issuer".
- **RFC 7636, PKCE** (rfc-editor.org): §4.1, the verifier is 43 to 128
  unreserved characters; §7.1, "a 32-octet sequence"; §4.2, `S256` is
  `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`, and a client "capable of
  using S256 ... MUST use S256"; §4.6, a mismatch is `invalid_grant`.
  Appendix B's worked example is a test here.
- **OpenID Connect Prompt Create 1.0** (December 2022): `prompt=create`
  asks the provider to make an account and then answer as for a sign-in.
- **CSRF.** OWASP's Cross-Site Request Forgery Prevention Cheat Sheet: Fetch
  Metadata may be relied on for modern browsers, and "a fallback to standard
  origin verification headers is a mandatory requirement"; `SameSite` "does
  not replace a proper CSRF defense"; login forms are vulnerable too. Go
  1.25's `net/http.CrossOriginProtection` (pkg.go.dev) is that algorithm:
  GET, HEAD and OPTIONS pass; otherwise `Sec-Fetch-Site`, "available in all
  browsers since 2023", or "comparing the hostname of the Origin header with
  the Host header"; a request with neither is "assumed to be either
  same-origin or non-browser", and passes.
- **Sessions.** OWASP's Session Management Cheat Sheet: "at least 64 bits
  of entropy"; "The session ID must be renewed or regenerated ... after any
  privilege level change", authentication foremost; `HttpOnly`, `Secure`,
  and `SameSite=Strict` or `Lax`; on logout the server must invalidate the
  session.
- **Passwords.** OWASP's Password Storage Cheat Sheet: Argon2id, at least
  "m=19456 (19 MiB), t=2, p=1".

## Decision

### 1. What Pleris owns, and what the deployment owns

- **Pleris owns the relying party** (`identity.rs`): the authentication
  request (`state`, `nonce`, the PKCE verifier and its S256 challenge), the
  callback and its checks, the session it opens, the cookie that carries
  it, the same-origin check on every request that changes something, and
  what `requires` is told.
- **The deployment owns the provider**, behind `identity::Provider`: its
  issuer, this client's id, where a browser authenticates, and the token
  request, which exchanges a code, its verifier and the redirect URI for an
  ID token's claims. Verifying the token's signature against the provider's
  keys is the adapter's; Pleris checks the protocol's own values against
  what it sent (`check_claims`): the issuer exactly, this client in the
  audience, not expired, this sign-in's nonce, a subject.
- **The principal is the provider's `sub`**, the program's `UserId`, with
  the handle and name the provider gave (`preferred_username`, `name`).
  One issuer per deployment: two would need `(iss, sub)` (Not claimed).
  (Amended 2026-12-24, below: the `UserId` is made of the issuer and the
  `sub`.)
- **The principal is resolved in the host, from the session**: no compiler
  change (the integrator's ruling, Q3). A data layer is handed the
  identity's principals once (`DataLayer::identified_by`, defaulted, the
  one change to the trait) and maps a session to its user.

### 2. A session, its principal, and its cookie

- **A sign-in opens a new session.** The callback gives the browser a new
  id and forgets the one it came with. A session id an attacker set
  (fixation) is never signed in, and a signed-in session that signs in again
  is signed out.
- **The sign-in is bound to the browser that started it**: its `state` is
  also in an `HttpOnly` cookie on `/sign-in`, and a callback whose state is
  not that cookie's is refused (login CSRF: an attacker's own code sent to
  someone else's browser). A state completes once, within ten minutes.
- **Signing out forgets the principal and rotates the session**: the old
  id, replayed, is no one.
- **The session cookie is `HttpOnly; SameSite=Lax`**, and `Secure` unless the
  deployment's origin (`PW_ORIGIN`) is plain HTTP on a loopback host. `Lax`,
  not `Strict`: a provider at its own origin sends the browser back by a
  cross-site top-level navigation, and a link to the feed from another site
  would read it signed out.
- **A fresh session's id is 128 bits from the operating system**
  (`getrandom`), `s-` and 32 hex digits. States, nonces, verifiers and codes
  are 256 bits, base64url.

### 3. Two development identities, and neither production

- **`guest`, the default**: every session is its own guest principal, signed
  in, named for its session, as the server held before. The store and every
  existing test run on it. A guest has no account to sign out of.
- **`dev-accounts`**: the development provider (`accounts.rs`), served by
  this server at `/dev-idp/authorize` as a deployment's provider would be at
  its own origin. Accounts in memory; a password kept only as its Argon2id
  hash (§7); a code bound to its client, redirect URI, challenge and nonce,
  exchanged once, within a minute, by its verifier; one answer for an
  unknown handle and a wrong password. Every page it serves says first that
  it is not production.
- **Both refuse to start unless the deployment says development and its
  origin is loopback** (`PW_DEPLOYMENT`, `PW_ORIGIN`), and the server's
  start says which runs (`pw dev server identity: ..`). A production
  deployment supplies its own provider. Flipping the feed's default to
  accounts is the integrator's ruling.

### 4. `requires`, evaluated

- **`SignedIn`**: the session has a principal.
- **`OwnsPost(post)`**: the session's principal wrote `post`, read through
  the command's own operations (`feed:data/posts#thread`), so within the
  command's transaction on PostgreSQL. A post not there is no one's.
- **A refusal is its own answer**: 403, `{"committed":false,
  "refused":"<predicate>"}`, never shaped like a declared error (the
  integrator's ruling, Q2). The predicate reaches the command's route on
  the thread that ran it (`identity::take_refusal`).
- **An unknown predicate is an error**, and the command does not run, as
  before.

### 5. A request that changes something comes from this origin

`Identity::answer`, asked before every route, refuses with 403 a request by
any method but GET, HEAD and OPTIONS whose `Sec-Fetch-Site` is not
`same-origin` or `none`, or, without one, whose `Origin` names another host
than `Host` (`null` included): Go 1.25's `CrossOriginProtection`. It holds
every command, sign-out, the provider's form, and the store's routes too, in
both identity models. No token: the runtime is unchanged.

### 6. The feed

- **`session query Me` reads a `Viewer`** (signed in, a guest or not, the
  provider's name) through `feed:data/users#viewer`, which the platform's
  `session.read` authorizes. The home page shows a signed-out reader "Sign
  in to post, reply or like." with Sign in and Sign up where the form's
  guard is, and a signed-in one who they are and Sign out.
- **A post, a reply and a like are the principal's user's**, in memory and
  on PostgreSQL, the author's handle and name written with what they write.
- **`command delete(post) requires SignedIn, OwnsPost(post)`**: the post and
  every reply under it (PostgreSQL: one statement, their likes with them).
  `Item.mine`, private as the timeline is, shows Delete on the author's rows
  alone. `Deleted(_)` drops every timeline and thread.
- **One module**: the integrator asked for a module of the track's own,
  `feed.accounts`. `delete` needs app.pw's `PostId` and `FeedError`, and the
  page needs `Me`: each way round is an import cycle (PW0025), and ten
  compiler tests read app.pw as the whole program. So the track's
  declarations are in app.pw, each marked.

### 7. Dependencies

- **argon2 0.6.0** (RustCrypto, 2026-08-27): the newest on crates.io, not
  yanked, MIT OR Apache-2.0, rust-version 1.85, checked 2026-10-07 on
  crates.io, on docs.rs for 0.6.0 and in its source. **The owner approved
  its download on 2026-10-07**, and confirmed it in the integrator's session
  before the merge. Argon2id v19 at the crate's defaults, which
  are OWASP's minimum (`Params::DEFAULT_M_COST = 19 * 1024`, `T = 2`,
  `P = 1`), PHC strings through password-hash 0.6
  (`PasswordHasher::hash_password`, `phc::PasswordHash::new`,
  `PasswordVerifier::verify_password`). It brings password-hash 0.6.1, phc
  0.6.1, blake2 0.11.0, base64ct 1.8.3, cpufeatures 0.3.0. Its own commit.
- **sha2 0.11.0, getrandom 0.4.3, base64 0.22.1**: already in `Cargo.lock`,
  taken at the lock's newest versions (the integrator's ruling); nothing
  downloaded. `just audit` is green.

## Alternatives

- **A synchronizer or double-submit CSRF token.** It needs the runtime to
  send it and every page to carry it; OWASP holds Fetch Metadata with the
  Origin fallback enough for modern browsers. Kept for a deployment that
  must serve browsers without either header.
- **An authentication cookie beside `pw-session`.** Two principals behind
  one `pw-session` would share every private entry keyed by the session.
  Rotating `pw-session` itself keeps one session, one principal.
- **`SameSite=Strict`**: see §2.
- **No passwords in the development provider**, an account picked by its
  handle: the integrator's fallback had the owner declined argon2.
- **The development provider as a separate process at its own origin**:
  closer to a deployment's, and a second server for every test. The
  interface is the same either way: the server reaches it only through
  `Provider` and `Provider::serve`.

## Consequences

- **What the program can say of a user is what the host resolves**: a
  `UserId` from a data layer op, keyed by the session. A typed principal in
  the language would let a program state `requires` over a principal and
  check it (Questions).
- **The runtime shows a refused command as its generic failure** where a
  page offered what its viewer cannot do (a tab signed out elsewhere); the
  feed's pages offer only what the viewer can.
- **Every unsafe request is held to its origin**, the store's included.

## Acceptance

Recorded by `just e14-identity` in `docs/evidence/E14/identity.txt`:

- **The server**, `identity.rs` (8), `accounts.rs` (6) and
  `tests/sign_in.rs` (15, two of them on PostgreSQL where
  `PW_FEED_DATABASE_URL` names one, passing doing nothing otherwise):
  - RFC 7636 Appendix B; cookies; loopback; Go's same-origin decision; the
    ID token's checks; the guest model refused outside development.
  - The development provider refused outside development; a request it
    cannot verify answered at the provider; a code exchanged once by its
    verifier; a password kept only as its Argon2id hash; one answer for an
    unknown handle and a wrong password; an account checked when made.
  - Over HTTP: a sign-in rotates the session and forgets the old one; a
    callback another browser started refused; forged tokens refused;
    sign-out forgets; a signed-out reader reads and is refused 403 with
    `SignedIn` for a post, a like and a reply; attribution; only its author
    deletes a post (`OwnsPost`); a command from another origin refused; a
    fresh cookie `HttpOnly` and unguessable; **two users' pages share
    nothing private**: each says who it is and not the other, and what the
    query runtime keeps for every reader and the materializer's public
    fragments name neither session nor reader, and equal what they are with
    no one signed in; the development provider end to end; the guest model.
- **The browser, in Chromium, Firefox and WebKit** (`e2e/identity.spec.mjs`,
  9 tests), and the feed's own suite unchanged (`e2e/feed.spec.mjs`).
- **`scripts/identity_mutations.py`: 16 mutants, 16 killed**: no CSRF
  check; the session kept at sign-in (fixation); the replaced session left
  signed in; sign-out leaving it signed in; the callback not bound to its
  browser; the nonce unchecked; every session `SignedIn`; the ownership
  predicate inverted; a refusal answered as a command that did not commit;
  the cookie readable by scripts; a guessable session id; the guest model
  and the development provider in production; a code exchanged without its
  verifier; a password stored as typed; a post its session's guest's.
- **The whole server's tests**, 189 (PostgreSQL's included, against 18.6
  locally), and `just ci`.

**At the merge** (the integrator's, onto ADR-0257): the whole workspace,
2275 tests, PostgreSQL's among them; the feed's and identity's browser
suites in three engines, 69; and, run whole, `identity_mutations.py`
(16), `follows_mutations.py` (12), `feed_postgres_mutations.py` (7),
`computed_rows_mutations.py` (12) and `speculated_arms_mutations.py` (8):
every mutant killed. The rows' second link, a handle to its user's page,
made two of the identity suite's locators the author's `.author`.

## Not claimed

- **A production provider adapter**: no OIDC discovery, no JWKS, no ID
  token signature verification here. `Provider` is the seam; the
  development provider and the tests' provider implement it in process.
  (Since 2026-12-25 there is one: ADR-0450.)
- **A refusal shown by the runtime**: a stale tab's refused command is the
  runtime's generic failure (the integrator queues it in NEXT).
- **Sessions that outlive the process**, expire, or are listed and revoked;
  the principals are in memory. A session's server-side documents are not
  purged at sign-out (its id is no one after it).
- **More than one issuer** at once (an account's id has named its issuer
  since 2026-12-24, below), account linking, email, recovery, or rate limits
  on sign-in.
- **Browsers without `Sec-Fetch-Site` and `Origin`** on a cross-site POST:
  none of the three engines is one.
- **The feed's default flipped to accounts**, and the store on accounts.
- **`e14-identity` on CI's database job**: CI plans it in a browser shard,
  where the PostgreSQL tests pass doing nothing; they ran locally.

## Questions for the integrator

1. **A typed principal in the language** (Q3's later ruling). The case: a
   `requires` predicate is today a name the deployment interprets, and
   `OwnsPost` reads a post's author through an op it must know by name.
   With `context.current_principal() -> Option<UserId>` (a
   `pw:host/principal#read` op the host answers from the session) a program
   could write ownership as a predicate over its own data, and a data layer
   would not need `identified_by`. A language ADR, yours.
2. **Routes a deployment serves are not in the route table**: `/sign-in`,
   `/sign-up` and `/sign-out` are the host's, so the feed reaches them by
   forms (`method="get"` and `"post"`), which PW5009 does not check. Should
   the platform declare them, so a link to them is checked?
3. **`e14-identity` and the database job**: add it to `NEEDS_DATABASE` if the
   database job installs browsers, so its PostgreSQL tests run on CI.
4. **Two compiler tests** (`read_whole.rs`, `clauses_read_once.rs`) pin the
   thread's listeners as written in app.pw; they now count `Deleted`.

## The integrator's answers

2026-10-07, at the merge.

1. **A typed principal: yes, as `context.current_user()`**, which the
   platform declares and no host has answered (its body is `User("")`).
   It becomes a `host` operation the host answers from the session's
   principal, `User<UserId>`, labelled the user's. A program can then key a
   query by the reader's user, and an event naming a user reaches each of
   their sessions; `identified_by` stays until the feed reads its user that
   way. Notifications need it first: a reader's are keyed by the user. A
   language ADR, the integrator's, with notifications (queued in NEXT).
2. **The host's routes in the route table: yes**, so a form or link to
   `/sign-in` is checked as a page's is (PW5009); the platform states the
   routes a deployment's identity serves. Queued in NEXT.
3. **The database job installs the browsers and builds when a recipe it
   runs drives one**, as a shard does (ADR-0249): `ci_plan.py` says so for
   the database job too, and `e14-identity` is planned there, so its
   PostgreSQL tests run on CI. Done at this merge.
4. **The two compiler tests** count `Deleted` rightly.

And from "Not claimed": **a refusal shown by the runtime**, a stale tab's
command refused with 403 and its predicate, is queued in NEXT.

## Report

**Built.** `identity.rs` (the relying party, principals, cookies, ids, the
same-origin check, `requires`), `accounts.rs` (the development provider),
the feed's accounts in both data layers, `e2e/identity.spec.mjs`,
`scripts/identity_mutations.py`, `just/identity.just` (`e14-identity`).
`main.rs` is touched only at lines marked `TRACK SEAM (identity)`: the
`requires` closure, the three session cookies, a fresh session's id, the
server's identity built and handed to the layer, the refusal's answer, the
start's configuration and its line, and the tests' module.

**Tests and mutants.** `docs/evidence/E14/identity.txt` (`just
e14-identity` at b38d10d, PostgreSQL 18.6 named): the server's 29 track
tests pass, PostgreSQL's two among them; the browser suite 9 of 9 in three
engines; 16 of 16 mutants killed. The whole server, 189 tests, and `just
ci` and `just audit` green at b38d10d.

**Not claimed.** See Not claimed: no production provider adapter, no
refusal shown by the runtime, sessions in memory, one issuer, and the
feed's default left to the guest model.

**Merge notes.**
- Commits, in order: argon2 alone; the identity; the feed's accounts; a
  guest has no Sign out; the browser suite, the mutants and the recipe;
  this ADR and its evidence.
- Shared files touched: `Cargo.toml` and `Cargo.lock`, the server's
  `Cargo.toml`, `data.rs` (one defaulted method), `feed.rs`, `feed_pg.rs`,
  `examples/feed/app.pw`, `playwright.config.mjs` (`IDENTITY_PORTS`,
  PORT+70..72), two compiler tests, and `computed_rows_mutations.py`'s
  anchor (`Item.mine`).
- `PW_IDENTITY`, `PW_DEPLOYMENT` and `PW_ORIGIN` are new environment
  variables of the development server.
- No diagnostic code was needed: the track's checks are the host's.

## Amended 2026-11-16: a session is its one session cookie, `__Host-` where cookies are `Secure`

The integrator's, under the owner's delegation of 2026-10-02, from L3's
independent review (ADR-0440, Landing; NEXT after L3, item 2: "a guest's
rows are keyed by a cookie the client can choose") and what reading the
host's code for it found.

**Found.** The host took a request's session as the text after the first
`pw-session=` anywhere in its headers (`main.rs`'s `session_of`, a
`split`), not as the `Cookie` header's cookie of that name, which
`identity.rs` already read correctly for the sign-in's state (`cookie`).
So:

- a `Referer` naming a page of this origin whose query wrote
  `pw-session=<id>` chose the session the request ran as. Browsers send a
  same-origin `Referer` whole (the default policy,
  `strict-origin-when-cross-origin`) and before the `Cookie` header, and
  the host sends no `Referrer-Policy`, so a link to any page with such a
  query ran the reader's later requests from that page as `<id>`;
- a cookie whose name ends in the session's (`xpw-session`), which a
  sibling origin of the site may set, chose it too, and so would a
  `__Host-pw-session`, had the name been prefixed alone;
- an empty `pw-session=` was the session `""`, shared by everyone who sent
  one.

And, as the review said, the cookie had no prefix: a sibling origin of the
site (`Domain=` the site) or a network attacker on plain HTTP could set the
session or the sign-in's state cookie this host reads, fixing a reader's
anonymous session (and its guest's rows), or completing a sign-in as the
attacker's account in the victim's browser (login CSRF through the state
cookie, which the state's binding exists to stop).

**Decided.**

1. **A request's session is its one cookie of the session's name**, in its
   `Cookie` headers, exactly (`identity::session_in`, through `cookie`).
   Nothing else of the request's names it. Two cookies of one name are
   none: a browser keeps one per name, path and domain, and this host sets
   each of its own at one path and no domain, so a second was set by
   another origin or at another path, and the request does not say which
   is this host's (RFC 6265bis-22 §5.8.3 orders them by path and creation).
   An empty one is none. Where a request names none, it is a new session,
   as before.
2. **Where cookies are `Secure`** (every deployment but plain HTTP on this
   machine, `Deployment::secure_cookies`), **the session's and the
   sign-in's cookies are `__Host-` cookies**: `__Host-pw-session` and
   `__Host-pw-sign-in`, each `Secure`, at `Path=/`, with no `Domain`, the
   sign-in's moved from `/sign-in` to `/` as the prefix requires
   (RFC 6265bis-22 §4.1.3.2). A browser keeps such a cookie only where this
   host set it so, from a secure origin; the plain names are not read
   there. On plain HTTP on this machine the names stay plain: Chromium and
   WebKit refuse a `__Host-` cookie over `http://localhost` (Firefox takes
   one; the HTTP working group's issue 2605 and PR 2759, 2023 to 2024, which
   left "secure connection" to each user agent in RFC 6265bis), and every
   test and browser suite runs there.

3. **A cookie's name is its bytes, but for the header's own whitespace**:
   a pair is trimmed of SP and HTAB alone, and its name compared exactly,
   in its case. The independent review of this amendment found the first
   draft trimmed with Rust's Unicode `trim`, so a cookie named
   `\u{2000}__Host-pw-session`, which no browser holds to the prefix's
   rules and a sibling origin may set with `Domain`, was read as this
   host's own: fixation and login CSRF again, past the prefix (PortSwigger,
   "Cookie Chaos", 2025, shows browsers keep such names; Safari keeps
   U+0085 and U+00A0).
4. **The cookies are each server's identity's** (`Identity::cookies`), set
   from its deployment by `Identity::configure`, where they were the
   process's, set once by `main`: no test could run a server whose cookies
   are `Secure`, and the review found five one-line regressions of the
   `Secure` path that compiled and passed every test. A connection carries
   its server's (`Conn::session_cookie`); the sign-in's routes and replies
   read their identity's.

**Switching a deployment that has served the plain names over HTTPS** signs
everyone out once, and leaves the plain cookies in browsers, read by no
host, until they expire; hosts sharing a database (ADR-0369) must switch
together, as a host of the other names reads none of these sessions. No
deployment has served them: L6, the first production host, starts with
these names.

**Not chosen.**

- *The prefix alone*: the `split` would still have read the `Referer` and
  any name ending in `pw-session`, `__Host-pw-session` included.
- *`__Secure-`*: it keeps `Path=/sign-in`, but allows `Domain`, so a sibling
  on a secure origin could still set the cookie this host reads.
- *The first of two cookies of one name*: whichever the browser sends first
  is the longer path's, then the earlier's; a cookie set by another origin
  before this host's would win. None is the safe reading, and a browser of
  this host's never holds two.
- *Host-issued ids now* (an id the host keeps or signs, refused otherwise):
  it is the review's second remedy and is still owed (below), but a
  `__Host-` cookie already keeps any other origin from setting the cookie;
  it changes every test that names a session by a literal, and needs a
  record shared by every host (ADR-0369) or a deployment's key.

**Still owed before any deployment keeps guest-owned rows** (NEXT): a
session id only the host issued, refused otherwise; and the provider's
issuer kept beside its `sub`, which today share one owner namespace with
guest ids.

**Held by** `identity::tests::a_requests_session_is_its_one_session_cookie`
(each reading above, the three that named another's session among them, a
name with Unicode whitespace or in another case among them, for a plain and
a `Secure` process), `a_secure_processs_cookies_are_host_cookies` (the
prefix's attributes), `an_identitys_cookies_are_its_deployments`,
`tests::sign_in::a_secure_deployment_signs_in_through_host_cookies_alone`
(a `Secure` server's first visit, sign-in, callback, pages and sign-out,
the plain names refused), and `tests::sign_in::a_request_runs_as_its_session_cookies_session_alone`
(over HTTP: signed in as Ada, a `Referer` naming Mallory's session, or a
cookie `xpw-session` holding it, reads Ada's page; none, a new session),
and twelve mutants in `scripts/identity_mutations.py`, each one reading of
the old host or one rule above undone: the old `split` put back is killed
by the HTTP test alone, which is how the host read a session before.

## Amended 2026-12-24: where cookies are `Secure`, a session id is one the deployment signed

Under the owner's delegation of 2026-10-02. This is the first of the two
parts the 2026-11-16 amendment left owed before a deployment keeps
guest-owned rows. The second is the next amendment.

**Found.** A `__Host-` cookie keeps other origins from setting the session,
but the host still took any id the cookie held. A secure server sent
`__Host-pw-session=s-chosen` ran the request as `s-chosen` and issued nothing
(`tests::sign_in::a_session_the_deployment_did_not_sign_is_a_first_visit`,
red before the change). An id was whatever a request said it was: one made
up, short enough to guess, or another deployment's.

**Decided.**

1. **Where cookies are `Secure`, the session's cookie carries its id signed**:
   `<id>.<tag>`, the tag the HMAC-SHA256 of the id under the deployment's key,
   after a prefix that says what it is. An id without this deployment's tag
   names no session: the request is a first visit, and is given one.
2. **Only the cookie changes.** The host strips the tag as it reads the cookie
   and adds it as it writes one, each at one place. What it keeps, and what
   every host sharing a database reads (ADR-0369), is the id as before.
3. **`PW_SESSION_KEYS` is the key**, 32 random bytes in base64url without
   padding, or two with a comma between. The first signs; either is read.
   Hosts that share a database are given the same keys. A key is changed in
   three steps, each on every host before the next: `old,new`, so that each
   host reads what the others are about to sign; `new,old`; then `new`.
   **A page signs its session again** where the second key signed it, so a
   guest keeps their rows if they open a page between the last two steps.
   Only a page does: its head is written at once, where an answer held long
   could put an old cookie back over the one a sign-in has given since.
4. **No key, no start.** A deployment others can reach (`Secure` cookies, and
   not a development one on this machine) is refused at start without one.
   There is no way in the code to make `Secure` cookies without keys. A
   development server on this machine over HTTPS makes a key for its own
   process. It is asked for before any database is opened.
5. **Plain HTTP on this machine signs nothing**, as it has no `Secure` cookies.
   Only development runs there: a production deployment that does not say its
   public origin is refused, where it would have been given plain cookies.
6. **A key is told to no one.** A refused `PW_SESSION_KEYS` is not quoted, and
   a key's `Debug` does not hold it. One with fewer than 16 different bytes
   among its 32 is a placeholder, and refused.

**Not chosen.**

- *Ids the hosts keep, any other refused.* It writes a row for each first
  visit, a crawler's included, and reads one for each request. A signature
  needs neither, and cannot be forged by a reader of the database.
- *A key made at start where none is given.* Each restart would sign everyone
  out and strand their guest rows, and two hosts would each refuse the
  other's sessions.
- *Signing on plain HTTP too.* It protects nothing there, and changes every
  test that names a session by a literal.

**Found in review** (an independent one of `c18ca9a2`; none got past the
signature). A guest whose session the old key signed was never given another
cookie, so letting that key go made them a stranger to their rows: a page now
signs it again. The one documented way to change a key signed readers out
while hosts restarted one by one: the order above. Production with no
`PW_ORIGIN` would have had plain cookies. No test read `PW_SESSION_KEYS`
itself, or fixed what is signed. The text above claimed that signing stops
someone who can write a browser's cookies; it does not, as the first limit
says.

**Limits.**

- **It does not stop a session being fixed by someone who can write the
  browser's cookies.** A signature says the deployment made the id, not for
  whom: they open one page, and leave the cookie it gave them. `__Host-`
  keeps other origins from doing it; someone with the browser in their hands
  can. Signing in is given a new session, so what they could open is a
  guest's rows.
- A guest who opens no page between the second and the third step of a key's
  change is a new guest. The host cannot know of them: it keeps no guest's
  session.
- Hosts given different keys refuse each other's sessions, and nothing says so.
- An id does not carry its age. How long a session lives is ADR-0369's.

**Held by** `identity::tests::a_session_is_one_this_deployment_signed`,
`session_keys_are_read_whole_or_refused`,
`a_deployment_is_what_the_environment_states`,
`a_deployment_others_reach_signs_its_sessions_or_does_not_start`, the HTTP
test above and `tests::sign_in::a_key_is_changed_without_a_guest_becoming_another`,
and eighteen mutants in `scripts/identity_mutations.py`.

## Amended 2026-12-24: an account's user id is made of its issuer and its `sub`

Under the owner's delegation of 2026-10-02. This is the second part the
2026-11-16 amendment left owed.

**Found.** The provider's `sub` was the program's `UserId`, in the namespace
the host's own guest ids are in. An account whose `sub` was written as a
guest's id (`u-` and 32 hex digits) was that guest: it read the guest's rows,
and wrote as them
(`tests::sign_in::an_account_is_no_guest_whatever_its_provider_calls_it`, red
before the change). OpenID Connect promises that a `sub` is unique "within the
Issuer" (Core §2) and says nothing of its form, so the platform cannot count
on no provider doing it, and two providers may give one `sub` to two people.

**Decided.**

1. **An account's user id is `a-` and 32 hex digits**: the first 128 bits of
   SHA-256 over `pw-account-v1:`, the issuer's length, a colon, the issuer and
   the `sub`. The length keeps any other pair from being written alike.
   A guest's stays `u-` and 32 hex digits, so neither is ever the other.
2. **It is made in one place**, as a sign-in is answered, from the claims that
   passed `check_claims`. Everything after it holds the id alone: rows,
   sessions, partitions, `requires`.
3. **An account its provider gives no name, or a blank one, is shown by its id
   here**, its first ten digits, where its raw `sub` had been shown to every
   reader. So is one whose names the feed was never given.
4. **No migration.** On PostgreSQL a session, and the rows its reader wrote,
   outlive the host, so one kept from before still names its reader by the
   `sub`, and the same account signing in again is another user. The one
   provider is the development one, whose accounts end with its process, and
   nothing is deployed, so no reader is waiting on those rows.

**Not chosen.**

- *The pair kept as it is* (`issuer|sub`). It puts what the provider calls a
  person in every row, log and document that names them, and any separator
  can be in either part.
- *A random id, and a table from the pair to it.* It would let an account
  change its provider, which is account linking and is not built; it needs a
  write at a first sign-in, and a store every host reads. A digest is the same
  on each host with nothing kept. Linking can add the table then, with this id
  as the first one's.
- *Refusing a `sub` written as a guest's id.* It leaves two providers' equal
  `sub`s one person.

**Limits.**

- The id is a digest, not a secret: who knows the issuer and the `sub` can
  compute it. Nothing is granted by knowing one.
- A provider that changes its issuer's address makes new accounts of all its
  old ones.
- The feed is given an account's names as it posts, likes or follows
  (ADR-0274, amended 2026-12-24). One that has only liked or followed, and
  last did so before that, is shown by its id until it acts again.

**Held by** `identity::tests::an_accounts_id_is_its_issuers_and_its_subs`, the
test above, `tests::sign_in::an_account_with_no_name_is_not_shown_by_its_providers_sub`,
and seven mutants in `scripts/identity_mutations.py`.
