# ADR-0450: a deployment signs its readers in through its OpenID provider

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14, the production track. Builds on ADR-0258 (Pleris is the relying
party), ADR-0387 (the host's one outbound client) and ADR-0396 (a production
host). The owner chose Google, through generic OpenID Connect (`docs/NEXT.md`,
2026-10-08).

## Context

- **No production deployment could sign anyone in.** ADR-0258 built Pleris's half
  of the flow, and left the provider's behind a trait, `identity::Provider`. Two
  things implemented it: the development provider, which runs only on this
  machine, and the tests' own. A production host started with `PW_IDENTITY=none`,
  or not at all.
- **What was missing** is what a provider at its own origin needs: reading how it is
  spoken to, exchanging a code with it, and checking that a token is signed by it.
- **Google's own words**, read on 2026-12-25 from its discovery document and its
  OpenID Connect guide: its issuer is `https://accounts.google.com`; it signs with
  RS256 alone; it takes a client's secret in the form or the head; it takes S256
  challenges; it names itself in each answer (RFC 9207); a token's `iss` is its
  issuer with or without `https://`; its keys are kept as long as their
  `Cache-Control` says, about six hours that day. It lists no `prompt=create`.

## Decision

1. **`PW_IDENTITY=oidc`** names a provider by its issuer, and this deployment to
   it: `PW_OIDC_ISSUER`, `PW_OIDC_CLIENT_ID`, `PW_OIDC_CLIENT_SECRET`. One that is
   not said is refused as the host starts, by its name. So is an issuer that is not
   an `https` origin on the public internet. A development deployment on this
   machine may name a provider that is on it too; one that others reach may not run,
   whatever it names, as before.
2. **Any provider whose discovery document names the issuer it was found by**, as
   Discovery §4.3 asks, Google's among them. Microsoft's `common` does not: it names
   a pattern, and one tenant's own issuer is what to name. A host whose provider is
   refused says so as it starts. What is Google's alone is one line: its issuer has
   two names, and both are one.
3. **It reaches its provider's origins and no other** (ADR-0387): the issuer's, and
   those the issuer's own document names. A document that says it is another's is
   refused, and so is one that names an address no public one is, or that is not
   written as an address: a browser is sent to one of them in a header.
4. **A token is believed for its signature**, by a key the provider publishes, RS256
   or ES256. The key's kind decides the algorithm, never the token alone; so `none`,
   and an algorithm that signs with a shared secret, are refused. It must be for
   this client and no other. Then ADR-0258's checks hold it to this sign-in: the
   issuer, the expiry, the nonce, the subject.
5. **What a provider publishes is kept** as long as it says, less the age it came
   with, from a minute to a day. The keys are read again for a token whose key is not
   among those kept, or that the one it names did not sign: a provider may give a new
   key the old one's name, or none. They are read at most every five seconds, so
   within five of the last reading such a token is refused. No key is believed past
   its time, nor one read at an address the provider names no more. Of keys with one
   name, any may have signed. An address is: a provider that says nothing, or is not well, is spoken to
   where it was, and the log says so. One that answers with what is refused is not
   spoken to at all, nor once it says nothing after that.
6. **A provider that is down holds up no one but who signs in.** The host starts,
   and serves whoever is signed in. It asks the provider as it starts, in the
   background, and again until it answers, so that one that cannot be reached is in
   the log before a reader finds it. A sign-in that cannot start is answered 503,
   with a link to try again. One that failed is not asked again for five seconds:
   each asking may take ten. And **64 may wait for a provider at once**: each holds
   one of the host's connections (ADR-0446), and one more is told so without waiting.
   One that starts a sign-in takes no place where the provider's description is kept.
   One that comes back takes its place before its sign-in is taken, which is taken
   once, and keeps it until the code is exchanged. So where there is none, the sign-in
   is still there as the page is loaded again.
7. **No page waits for the provider.** Each page's policy names where its sign-in
   form may go (`form-action`): the origin the provider last named, and until it
   has, its issuer's. For Google they are one. A page rendered once for everyone
   (ADR-0409) keeps its bytes when that changes, and says the new policy under a
   validator of its own. The policy it is kept with is of the origin it is kept under.
8. **An answer is this browser's and its provider's before anything in it is read**
   (RFC 9207), an error too: one that names another issuer is refused, and one that
   names none where the provider says it always does. Where that is not yet known,
   the provider is asked first; if it cannot be, the sign-in is kept, and the page
   loaded again completes it. Of an error, only one the protocol names is shown: an
   address is anyone's to write.
9. **What a provider says is never in the log.** A failure has a type that holds no
   text but this host's own: what was asked for, a status, or an error the protocol
   names (`invalid_client`). So whoever runs the deployment reads that its secret is
   wrong, or its clock, and nobody's name or code is there with it.
10. **`prompt=create` is sent only to a provider that says it takes it.** To another,
    "Sign up" is its sign-in, where Google makes an account too.

## Alternatives

- **A library for OpenID Connect** (`openidconnect` 4.1.0, 2026-10-31): of the 24
  crates it asks for, 13 are not here, and among them are three more
  implementations of signatures. What is needed of it is one document, one form and
  one signature. *ring* checks the signature, and TLS already brought it.
- **Not checking the signature.** OpenID Connect allows it for a token that comes
  straight from the provider over TLS (Core §3.1.3.7, item 6). Checked, a token is
  its provider's whatever stood between.
- **Refusing to start where the provider cannot be reached.** A restart during
  Google's outage would then take down pages that need no sign-in.
- **Knowing Google by name** (`PW_IDENTITY=google`): it would save one setting, and
  make the next provider a change to the host.

## Verification

- `oidc::tests`: RFC 7515's own examples (appendices A.2 and A.3) are believed, and
  no other text by the same signature; fourteen tokens made wrong are refused;
  what is kept, and for how long; a provider that does not answer, or hangs; a
  document that is another's.
- `tests::sign_in_oidc`: the whole flow over HTTP, against a provider over TLS.
- `tests::prerender`: a page rendered once follows where a sign-in goes.
- `e2e/sign-in-oidc.spec.mjs`, in three engines: readers sign in at another site,
  and at another origin than the issuer's, which the page's policy must let the form
  reach; and tokens are signed with RS256.
- `scripts/sign_in_oidc_mutations.py`: 66 planted faults, each of which a test must
  catch. `just e14-sign-in-oidc` records these and the tests in
  `docs/evidence/E14/sign-in-oidc.txt`.

No test reaches Google, and none has an account anywhere.

## Not claimed

- **A sign-in through Google itself.** It needs a client registered with Google,
  which is the owner's to make. What was read of Google's is what it publishes to
  anyone.
- **Who may sign in.** Whoever the provider knows may: neither a domain (`hd`) nor a
  verified email is asked for, and no email is asked of the provider at all.
- **More than one provider**, linking two accounts, or ending a session because the
  provider ended its own.
- **A limit on how often one reader may sign in.** One who starts many while the
  provider hangs may take all 64 places. So may one who sends back codes that are none
  of the provider's, some hundreds a second, though it answers each at once: others
  are told to try again meanwhile, and whoever is signed in is not held up.
- **A page loaded before the provider was first read, or before it moved where readers
  sign in to another origin**: its policy lets the form go where it said as it was
  sent, until it is loaded again. For Google, both are its issuer's.
- **A bound on sign-ins begun where they are kept in this process's memory**: each is
  kept ten minutes, so a flood of them costs memory, and time to whoever signs in.
  Where a store keeps them for its hosts, this list is not used.
- **A sign-in kept in every case where no code was exchanged**: where what is kept of
  the provider grows too old between the place taken and the exchange, and its new
  description is refused, the sign-in is spent, and is begun again.
- **Other algorithms** (PS256, EdDSA), a client without a secret, or one that proves
  itself with a key.
