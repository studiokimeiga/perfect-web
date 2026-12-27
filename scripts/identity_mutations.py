#!/usr/bin/env python3
"""Mutation controls for the identity track (ADR-0258): accounts and sign-in.

Each mutant undoes one guarantee the track claims: a command from another
origin refused (CSRF), the session rotated at sign-in and forgotten at
sign-out, the sign-in bound to the browser that started it, the ID token's
nonce, PKCE's verifier, `SignedIn` and `OwnsPost` evaluated, a refusal
answered as its own case, cookies HttpOnly, a request's session its one
session cookie, `__Host-` and signed where cookies are `Secure`, session ids
unguessable, a password kept only as its hash, the development identities
refused outside development, and a post attributed to its signed-in author.
The tests of each must then fail.

The browser suite's `e2e/identity.spec.mjs` runs the flows in three engines.

Run from the repository root; `just e14-identity` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "spikes/own-renderer/server/src"
IDENTITY = SRC / "identity.rs"
ACCOUNTS = SRC / "accounts.rs"
SERVER = SRC / "main.rs"
FEED = SRC / "feed.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a command from another origin runs (no CSRF check)",
        IDENTITY,
        "        if let Err(why) = same_origin(method, headers) {\n",
        "        if let Err(why) = same_origin(\"GET\", headers) {\n",
    ),
    (
        "a sign-in keeps the session the browser came with (fixation)",
        IDENTITY,
        "        let rotated = new_session_id();\n"
        "        // A guest's, where no sign-in opened the session it came with: a\n",
        "        let rotated = session.to_string();\n"
        "        // A guest's, where no sign-in opened the session it came with: a\n",
    ),
    (
        "a sign-in leaves the session it replaced signed in",
        IDENTITY,
        "            .sign_out(session)\n"
        "            .and_then(|()| self.principals.sign_in(&rotated, principal.clone()))\n",
        "            .sign_in(&rotated, principal.clone())\n",
    ),
    (
        "signing out leaves the session signed in",
        IDENTITY,
        "        if let Err(why) = self.principals.sign_out(session) {\n",
        "        if let Err(why) = Ok::<(), String>(()) {\n",
    ),
    (
        "a callback is not bound to the browser that started it (login CSRF)",
        IDENTITY,
        "        if state.is_empty() || !same(&state, &bound) {\n",
        "        if state.is_empty() {\n",
    ),
    (
        "an ID token's nonce is not checked",
        IDENTITY,
        "        Some(n) if same(n, nonce) => {}\n",
        "        Some(_) | None => {}\n",
    ),
    (
        "every session is SignedIn",
        IDENTITY,
        '            "SignedIn" => Ok(self.principals.of(session).is_some()),\n',
        '            "SignedIn" => Ok(!session.is_empty()),\n',
    ),
    (
        "the ownership predicate is inverted",
        IDENTITY,
        "                    [Val::Result(Ok(Some(found)))] => Ok(author_of(found) == Some(&principal.user)),\n",
        "                    [Val::Result(Ok(Some(found)))] => Ok(author_of(found) != Some(&principal.user)),\n",
    ),
    (
        # Re-anchored by ADR-0302: the refusal is kept with the interaction's
        # answer, and a refused command never commits, so this never matches.
        "a refusal is answered as a command that did not commit",
        SERVER,
        "                refused: Some(predicate),\n",
        "                refused: Some(predicate),\n                committed: true,\n",
    ),
    (
        "the session cookie is readable by scripts",
        IDENTITY,
        '    let mut line = format!("set-cookie: {name}={value}; Path={path}; HttpOnly; SameSite=Lax");\n',
        '    let mut line = format!("set-cookie: {name}={value}; Path={path}; SameSite=Lax");\n',
    ),
    (
        "a fresh session's id is guessable",
        IDENTITY,
        '    format!("s-{}", hex(&random_bytes::<16>()))\n',
        '    format!("s-{:032x}", std::process::id())\n',
    ),
    (
        "the guest model runs in production",
        IDENTITY,
        "                if !deployment.development || !deployment.loopback() {\n",
        "                if false {\n",
    ),
    (
        "the development provider starts in production",
        ACCOUNTS,
        "        if !deployment.development {\n",
        "        if false {\n",
    ),
    (
        "the development provider exchanges a code without its verifier",
        ACCOUNTS,
        "        if !is_verifier(verifier) || !same(&s256(verifier), &grant.challenge) {\n",
        "        if !is_verifier(verifier) {\n",
    ),
    (
        "a password is stored as it was typed",
        ACCOUNTS,
        "        let hash = hash_password(password)?;\n",
        "        let hash = password.to_string();\n",
    ),
    # A request's session is its one session cookie, `__Host-` where cookies
    # are `Secure` (ADR-0258, amended 2026-11-16).
    (
        "a request's session is the first `pw-session=` in its headers (a `Referer` chooses it)",
        SERVER,
        "    match identity::session_in(headers, cookies) {\n",
        "    match headers\n"
        "        .split(\"pw-session=\")\n"
        "        .nth(1)\n"
        "        .and_then(|rest| rest.split([';', '\\r', '\\n']).next())\n"
        "        .map(str::to_string)\n"
        "    {\n",
    ),
    (
        "a cookie is any whose name ends in its name (`xpw-session`)",
        IDENTITY,
        "            (k == name).then_some(v)\n",
        "            k.ends_with(name).then_some(v)\n",
    ),
    (
        "a cookie is the first of two of its name",
        IDENTITY,
        "    named.next().is_none().then(|| value.to_string())\n",
        "    Some(value.to_string())\n",
    ),
    (
        "an empty session cookie is a session",
        IDENTITY,
        "    (!id.is_empty()).then_some(id)\n",
        "    Some(id)\n",
    ),
    (
        "a secure process's session cookie is not a `__Host-` cookie",
        IDENTITY,
        "            session: \"__Host-pw-session\",\n",
        "            session: SESSION_COOKIE,\n",
    ),
    (
        "a secure process's sign-in cookie is not a `__Host-` cookie",
        IDENTITY,
        "            sign_in: \"__Host-pw-sign-in\",\n",
        "            sign_in: SIGN_IN_COOKIE,\n",
    ),
    (
        "a secure process's sign-in cookie stays at `/sign-in`, which a `__Host-` cookie may not",
        IDENTITY,
        "            sign_in_path: \"/\",\n",
        "            sign_in_path: \"/sign-in\",\n",
    ),
    # The session cookie's review (2026-11-16): a Unicode trim, a name in
    # any case, and a server that names its cookies otherwise than its
    # identity says, each the Secure round trip or the table holds.
    (
        "a cookie's name loses Unicode whitespace (`\\u{2000}__Host-pw-session`)",
        IDENTITY,
        "            let (k, v) = pair.trim_matches([' ', '\\t']).split_once('=')?;\n",
        "            let (k, v) = pair.trim().split_once('=')?;\n",
    ),
    (
        "a cookie's name is matched in any case (`__HOST-pw-session`)",
        IDENTITY,
        "            (k == name).then_some(v)\n",
        "            k.eq_ignore_ascii_case(name).then_some(v)\n",
    ),
    (
        "a server reads and issues its sessions by the plain names, whatever its identity's",
        SERVER,
        "    let cookies = server.identity.cookies();\n",
        "    let cookies = identity::Cookies::plain();\n",
    ),
    (
        "a callback reads the sign-in's state by the plain name",
        IDENTITY,
        "        let bound = cookie(headers, self.cookies().sign_in).unwrap_or_default();\n",
        "        let bound = cookie(headers, SIGN_IN_COOKIE).unwrap_or_default();\n",
    ),
    (
        "a deployment's cookies are plain, whatever it is",
        IDENTITY,
        "        self.use_cookies(deployment.cookies()?);\n",
        "        self.use_cookies(Cookies::plain());\n",
    ),
    # A session is one the deployment signed (ADR-0258, amended 2026-12-24).
    (
        "a session's id is not held to its signature",
        IDENTITY,
        "        (now || self.also.as_ref().is_some_and(ours)).then(|| (id.to_string(), now))\n",
        "        Some((id.to_string(), now))\n",
    ),
    (
        "a session is issued unsigned",
        IDENTITY,
        "        let signed = self.keys.map(|keys| keys.sign(session));\n",
        "        let signed: Option<String> = None;\n",
    ),
    (
        "a session's signature is of no id",
        IDENTITY,
        '        let named = format!("pw.session.v1\\0{id}");\n',
        '        let named = format!("pw.session.v1\\0{}", id.len().min(0));\n',
    ),
    (
        "a changed key signs everyone out",
        IDENTITY,
        "        (now || self.also.as_ref().is_some_and(ours)).then(|| (id.to_string(), now))\n",
        "        now.then(|| (id.to_string(), now))\n",
    ),
    (
        "a changed key goes on signing with the one before it",
        IDENTITY,
        '        format!("{id}.{}", self.signs.tag(id))\n',
        '        format!("{id}.{}", self.also.unwrap_or(self.signs).tag(id))\n',
    ),
    (
        "a deployment others can reach starts with a key of its own making",
        IDENTITY,
        "            None if self.development && self.loopback() => Ok(",
        "            None if self.development || self.loopback() => Ok(",
    ),
    (
        "a production deployment starts with a key of its own making",
        IDENTITY,
        "            None if self.development && self.loopback() => Ok(",
        "            None if self.loopback() => Ok(",
    ),
    (
        "a placeholder is a key",
        IDENTITY,
        "<std::collections::HashSet<_>>().len() >= 16)\n",
        "<std::collections::HashSet<_>>().len() >= 2)\n",
    ),
    (
        "one key written twice is two",
        IDENTITY,
        "            [signs, also] if signs != also => Ok(SessionKeys {\n",
        "            [signs, also] => Ok(SessionKeys {\n",
    ),
    (
        "a key is shown where its cookies are",
        IDENTITY,
        '        f.write_str("SessionKey(..)")\n',
        '        write!(f, "SessionKey(..){}", base64url(&self.0))\n',
    ),
    (
        "a refused key is quoted in part",
        IDENTITY,
        "                .ok_or_else(SessionKeys::unread)?;\n",
        '                .ok_or_else(|| format!("{}: {key:.20}", SessionKeys::unread()))?;\n',
    ),
    (
        "a session's signature is of its id alone",
        IDENTITY,
        '        let named = format!("pw.session.v1\\0{id}");\n',
        '        let named = format!("{id}");\n',
    ),
    (
        "keys that cannot be read are left out",
        IDENTITY,
        "            Ok(keys) if !keys.is_empty() => Some(SessionKeys::read(&keys)?),\n",
        "            Ok(keys) if !keys.is_empty() => SessionKeys::read(&keys).ok(),\n",
    ),
    (
        "the environment's keys are not asked for",
        IDENTITY,
        '        let session_keys = match said("PW_SESSION_KEYS") {\n',
        '        let session_keys = match said("PW_SESSION_KEY") {\n',
    ),
    (
        "a production deployment that says no origin has plain cookies",
        IDENTITY,
        "            return match self.development {\n",
        "            return match self.development || self.loopback() {\n",
    ),
    (
        "a session the other key signed is never signed again",
        IDENTITY,
        "    signed.is_some_and(|(_, now)| !now)\n",
        "    signed.is_some_and(|_| false)\n",
    ),
    (
        "a session is signed again at every page",
        IDENTITY,
        "    signed.is_some_and(|(_, now)| !now)\n",
        "    signed.is_some()\n",
    ),
    (
        "a page does not send a session signed again",
        SERVER,
        "    let named_again = || fresh || identity::signs_again(&headers, cookies);\n",
        "    let named_again = || fresh;\n",
    ),
    # An account's id is its provider's issuer and `sub` (amended 2026-12-24).
    (
        "an account's id is its provider's sub",
        IDENTITY,
        "        let user = provider_user(&claims.iss, &claims.sub);\n",
        "        let user = claims.sub.clone();\n",
    ),
    (
        "one sub at two providers is one user",
        IDENTITY,
        '    let named = format!("{}:{issuer}{sub}", issuer.len());\n    let digest = session_digest(PROVIDER_DOMAIN',
        '    let named = format!("{}:{sub}", issuer.len().min(0));\n    let digest = session_digest(PROVIDER_DOMAIN',
    ),
    (
        "an issuer runs into its sub",
        IDENTITY,
        '    let named = format!("{}:{issuer}{sub}", issuer.len());\n    let digest = session_digest(PROVIDER_DOMAIN',
        '    let named = format!("{issuer}{sub}");\n    let digest = session_digest(PROVIDER_DOMAIN',
    ),
    (
        "an account is digested as a guest is",
        IDENTITY,
        "    let digest = session_digest(PROVIDER_DOMAIN, &named);\n    format!(\"{BY_PROVIDER}{}\", hex(&digest[..16]))\n",
        "    let digest = session_digest(GUEST_DOMAIN, &named);\n    format!(\"u-{}\", hex(&digest[..16]))\n",
    ),
    (
        "an account with no name is shown by its sub",
        IDENTITY,
        "        let handle = said(claims.preferred_username).unwrap_or_else(|| shown(&user));\n",
        "        let handle = said(claims.preferred_username).unwrap_or_else(|| claims.sub.clone());\n",
    ),
    (
        "an account's blank name is a name",
        IDENTITY,
        "        let said = |name: Option<String>| name.filter(|name| !is_an_address(name));\n",
        "        let said = |name: Option<String>| name;\n",
    ),
    (
        "an account the feed knows no name of is a guest",
        FEED,
        "        let name = match id.starts_with(crate::identity::BY_PROVIDER) {\n",
        "        let name = match false {\n",
    ),
    (
        "a post is its session's guest's, not its signed-in author's",
        FEED,
        "    match principals.of(session) {\n"
        "        Some(p) => {\n",
        "    match principals.of(session).filter(|_| false) {\n"
        "        Some(p) => {\n",
    ),
]

TESTS = [
    [
        "cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--",
        "identity::", "accounts::", "sign_in::",
    ],
]


def run_tests():
    """(built, passed, failed) over every test command."""
    built, passed, failed = True, 0, 0
    for cmd in TESTS:
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        out = r.stdout + r.stderr
        results = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if not results:
            built = False
            continue
        for p, f in results:
            passed += int(p)
            failed += int(f)
    return built, passed, failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    built, passed, failed = run_tests()
    print(f"baseline: {passed} passed, {failed} failed")
    if not built or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = run_tests()
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
