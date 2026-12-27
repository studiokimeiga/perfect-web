#!/usr/bin/env python3
"""ADR-0450: a deployment signs its readers in through its OpenID provider.

Each control undoes one rule. A token is believed for its signature, by the
kind of the key and not by what the token says; it is for this client alone;
what a provider publishes is kept as long as it says, and its keys no longer; a
provider that is down is not asked by everyone who comes, and holds up no page;
an answer is its provider's; and nothing a provider says is in the log.

Strict, as the other controls of this kind: the shared native assertion
validator (each failing test fails at one `assert` in the named sources), the
exact test inventory on the baseline and every control, every source restored
and checked by digest. A build, timeout or other panic is an invalid run, never
a kill; the first invalid or surviving control stops it. Run from the
repository root, whole.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server"
OIDC = SERVER / "src/oidc.rs"
IDENTITY = SERVER / "src/identity.rs"
PRERENDER = SERVER / "src/prerender.rs"
MAIN = SERVER / "src/main.rs"

NAMES = [
    *("oidc::tests::" + name for name in (
        "the_standards_signatures_are_believed_and_no_other",
        "a_key_is_one_that_signs_as_this_host_reads",
        "what_is_published_is_kept_as_long_as_it_says",
        "a_deployment_says_who_its_provider_is_and_what_it_holds_there",
        "a_provider_is_reached_over_https_on_the_public_internet",
        "google_is_one_issuer_by_either_name",
        "a_code_is_exchanged_as_the_provider_takes_it",
        "a_token_is_held_to_its_signature_and_its_client",
        "an_answer_that_is_not_a_token_is_none",
        "what_a_provider_publishes_is_kept_and_a_new_key_is_read",
        "a_key_is_from_where_the_provider_says_its_keys_are",
        "a_provider_that_does_not_answer_is_not_asked_at_once_again",
        "a_provider_is_spoken_to_where_it_was_only_while_it_says_nothing",
        "few_wait_for_a_provider_that_hangs",
        "an_issuer_may_end_in_a_slash",
        "a_description_is_its_issuers_and_names_what_may_be_reached",
    )),
    *("tests::sign_in_oidc::" + name for name in (
        "a_reader_signs_in_at_the_providers_own_origin",
        "an_account_is_asked_for_where_the_provider_makes_one",
        "a_token_that_is_not_this_sign_ins_signs_no_one_in",
        "an_answer_is_its_providers",
        "an_answer_is_read_by_what_its_provider_says",
        "a_code_is_exchanged_in_the_place_it_came_to",
        "a_place_is_given_up_once_the_code_is_exchanged",
        "an_error_is_the_providers_and_one_the_protocol_names",
        "a_provider_that_cannot_be_reached_holds_up_no_page",
        "a_providers_words_are_not_in_the_log",
    )),
    "tests::prerender::its_policy_follows_where_a_sign_in_goes",
    "tests::prerender::its_policy_is_of_the_origin_it_is_kept_under",
    "tests::production_host::a_development_server_is_not_at_a_public_origin",
    "tests::production_host::a_provider_that_is_not_whole_is_refused",
]
SUITES = {
    "provider": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server",
                    "--bin", "pw-dev-server", "--", *NAMES,
                    "--exact", "--test-threads=4", "--format=pretty"],
        "names": NAMES,
        "sources": [SERVER / "src/oidc/fake.rs", SERVER / "src/oidc/tests.rs",
                    SERVER / "src/tests/sign_in_oidc.rs",
                    SERVER / "src/tests/prerender.rs", SERVER / "src/tests/production_host.rs"],
    },
}

# (what, suite, file, anchor, replacement)
MUTANTS = [
    ("a signature is not checked", "provider", OIDC,
     "            } else if named.any(&by) {\n", "            } else if named.any(&by) || true {\n"),
    ("a key of another use is believed", "provider", OIDC,
     'is_some_and(|usage| usage != "sig")', 'is_some_and(|usage| usage == "another")'),
    ("a key is believed for another algorithm", "provider", OIDC,
     "is_none_or(|said| said == alg)", "is_none_or(|said| said.len() == alg.len())"),
    ("a token's critical fields are passed over", "provider", OIDC,
     "        if head.crit.is_some() {\n", "        if head.crit.is_some() && false {\n"),
    ("a token that names no key is anyone's", "provider", OIDC,
     "        None => keys.len() == 1,\n", "        None => true,\n"),
    ("a token that names no key is no one's", "provider", OIDC,
     "        None => keys.len() == 1,\n", "        None => false,\n"),
    ("of two keys of one name the first is taken", "provider", OIDC,
     "named.any(&by)", "named.next().is_some_and(&by)"),
    ("a token says by which algorithm a key signed", "provider", OIDC,
     '            (Key::P256(point), "ES256") => {\n', "            (Key::P256(point), _) => {\n"),
    ("a token for others too is taken", "provider", OIDC,
     "names.len() == 1 && names[0] == *client", "names.contains(client)"),
    ("whom a token was made for is not read", "provider", OIDC,
     "        if !is_ours || said.azp.as_ref().is_some_and(|azp| azp != client) {\n",
     "        if !is_ours {\n"),
    ("a token is from any time", "provider", OIDC,
     "        if said.iat > now_secs() + CLOCKS_APART {\n",
     "        if said.iat > now_secs() + CLOCKS_APART && false {\n"),
    ("a subject is of any length", "provider", OIDC,
     "        if said.sub.len() > 255 || !said.sub.is_ascii() {\n",
     "        if !said.sub.is_ascii() {\n"),
    ("Google has two issuers", "provider", OIDC,
     "        if is_googles && GOOGLE", "        if !is_googles && GOOGLE"),
    ("another's description is taken", "provider", OIDC,
     "        if said.issuer != self.settings.issuer {\n",
     "        if said.issuer.is_empty() {\n"),
    ("a provider may be on this machine", "provider", OIDC,
     "development && deployment.loopback() && issuers.loopback();", "loopback() || issuers.loopback();"),
    ("what is published is kept for ever", "provider", OIDC,
     "        self.at.elapsed() < self.keep\n", "        self.at.elapsed() < self.keep * 1000\n"),
    ("a key is believed past its time", "provider", OIDC,
     "        is_signed(kept.read_again(|| published(at))?)\n",
     "        let _ = kept.read_again(|| published(at));\n"
     "        kept.read.as_ref().map_or(Err(UNKNOWN), |read| is_signed(&read.what))\n"),
    ("any key is believed once they are read again", "provider", OIDC,
     "        is_signed(kept.read_again(|| published(at))?)\n",
     "        kept.read_again(|| published(at)).map(|_| ())\n"),
    ("a key is believed from where its provider's were", "provider", OIDC,
     "read.is_kept() && read.what.at == at.keys;", "read.is_kept();"),
    ("a new key is not read", "provider", OIDC,
     "            if signed.is_ok() || read.is_new() {\n",
     "            if signed.is_ok() || read.is_kept() {\n"),
    ("a new key of the old one's name is not read", "provider", OIDC,
     "            if signed.is_ok() || read.is_new() {\n",
     "            if signed != Err(UNKNOWN) || read.is_new() {\n"),
    ("every token that names no key it has asks again", "provider", OIDC,
     "            if signed.is_ok() || read.is_new() {\n",
     "            if signed.is_ok() {\n"),
    ("everyone who comes asks a provider that is down", "provider", OIDC,
     "at.elapsed() < A_MOMENT);\n        lately", "at.elapsed().is_zero());\n        lately"),
    ("a provider that was read is forgotten once it is down", "provider", OIDC,
     "            Some(old) if why.is_silence() => {\n",
     "            Some(old) if why.is_silence() && is_asked && false => {\n"),
    ("a provider that says another thing is spoken to where it was", "provider", OIDC,
     "            Some(old) if why.is_silence() => {\n", "            Some(old) => {\n"),
    ("a provider that was refused is spoken to where it was once it is down", "provider", OIDC,
     "                kept.read = None;\n", ""),
    ("a provider that is not found is one that says nothing", "provider", OIDC,
     "Why::Answered(_, 408 | 429 | 500..=599)", "Why::Answered(..)"),
    ("that a provider is spoken to where it was is not said", "provider", OIDC,
     "                if is_asked {\n", "                if is_asked && false {\n"),
    ("everyone may wait for a provider that hangs", "provider", OIDC,
     "Place::among(&self.waiting, WAITING)", "Place::among(&self.waiting, usize::MAX)"),
    ("who waited for the provider keeps the place", "provider", IDENTITY,
     "            waiting.fetch_sub(1, Ordering::SeqCst);\n",
     "            waiting.fetch_sub(0, Ordering::SeqCst);\n"),
    ("one more than may wait is counted among those who do", "provider", IDENTITY,
     "        (before < most).then_some(place)\n",
     "        if before < most { Some(place) } else { std::mem::forget(place); None }\n"),
    ("a code is exchanged whoever else waits", "provider", IDENTITY,
     "        let Ok(place) = accounts.provider.place() else {\n",
     "        let Ok(place) = accounts.provider.ready() else {\n"),
    ("the place is given up before the code is exchanged", "provider", IDENTITY,
     "        let Ok(place) = accounts.provider.place() else {\n",
     "        let Ok(place) = accounts.provider.place().map(drop) else {\n"),
    ("the place is held once the code is exchanged", "provider", IDENTITY,
     "        drop(place);\n", "        let _held = place;\n"),
    ("a sign-in that starts takes a place though nothing is to be asked", "provider", OIDC,
     "        if self.is_described() {\n", "        if self.is_described() && false {\n"),
    ("where a provider is spoken to is known for ever", "provider", OIDC,
     "|(at, keep)| at.elapsed() < keep)", "|(at, keep)| at.elapsed() < keep * 1000)"),
    ("a page waits for a provider that hangs", "provider", OIDC,
     '        let known = self.known.read().expect("what is known");\n'
     "        known.authorization.clone()\n",
     # Before what is known is held: a description that is read writes that.
     "        drop(self.endpoints.lock());\n"
     '        let known = self.known.read().expect("what is known");\n'
     "        known.authorization.clone()\n"),
    ("an address is any text", "provider", OIDC,
     "        if !named.into_iter().all(is_an_address) {\n",
     "        if !named.into_iter().all(is_an_address) && false {\n"),
    ("where a code is exchanged may be anywhere", "provider", OIDC,
     "        let client = granted(self.is_here, &named)\n",
     "        let client = granted(self.is_here, &named[..1])\n"),
    ("an issuer's slash is in its description's address", "provider", OIDC,
     "        let issuer = self.settings.issuer.trim_end_matches('/');\n",
     "        let issuer = &self.settings.issuer;\n"),
    ("what is published is kept for less than a minute", "provider", OIDC,
     "        .clamp(KEPT_AT_LEAST, KEPT_AT_MOST)\n", "        .min(KEPT_AT_MOST)\n"),
    ("what is published is kept for more than a day", "provider", OIDC,
     "        .clamp(KEPT_AT_LEAST, KEPT_AT_MOST)\n", "        .max(KEPT_AT_LEAST)\n"),
    ("how old an answer was as it came is not read", "provider", OIDC,
     "age.trim().parse().ok()).unwrap_or(0)", "age.trim().parse().ok()).map_or(0, |_: u64| 0)"),
    ("the two clocks are one", "provider", OIDC,
     "const CLOCKS_APART: u64 = 5 * 60;\n", "const CLOCKS_APART: u64 = 0;\n"),
    ("a client's secret is always in its head", "provider", OIDC,
     "        Ok(Says::InItsForm)\n", "        Ok(Says::InItsHead)\n"),
    ("a client's name is written as it is", "provider", OIDC,
     "        let id = encode(&self.settings.client_id);\n",
     "        let id = self.settings.client_id.clone();\n"),
    ("a client's secret is written as it is", "provider", OIDC,
     "        let secret = encode(&self.settings.secret);\n",
     "        let secret = self.settings.secret.clone();\n"),
    ("an error is said in the provider's words", "provider", OIDC,
     "        Why::Answered(\"the provider's exchange\", answer.status()),\n",
     "        Why::Refused(String::leak(answer.text())),\n"),
    ("why no one could sign in is not said", "provider", OIDC,
     '    say(&format!("{what}: {why}"));\n', "    let _ = (what, say);\n"),
    ("a sign-in starts whether its provider is ready", "provider", IDENTITY,
     "        if accounts.provider.ready().is_err() {\n            return Some(not_started());\n",
     "        if accounts.provider.ready().is_err() && false {\n            return Some(not_started());\n"),
    ("an answer is read before what its provider says of it", "provider", IDENTITY,
     "        let Ok(place) = accounts.provider.place() else {\n            return Some(not_confirmed());\n        };\n",
     "        let place = ();\n"),
    ("any text is an error of the provider's", "provider", IDENTITY,
     "            let named = REFUSALS.into_iter().find(|refusal| refusal == error);\n",
     "            let named = Some(error);\n"),
    ("an error is shown before whose it is is known", "provider", IDENTITY,
     "        let state = fields.get(\"state\").cloned().unwrap_or_default();\n",
     "        if let Some(error) = fields.get(\"error\") {\n            return Some(refused(error));\n        }\n"
     "        let state = fields.get(\"state\").cloned().unwrap_or_default();\n"),
    ("why a token was refused is not said", "provider", IDENTITY,
     "            crate::production::say(&format!(\"a sign-in's token was refused: {why}\"));\n", ""),
    ("why the provider signed no one in is not said", "provider", IDENTITY,
     "            crate::production::say(&format!(\"a sign-in was not completed: {why}\"));\n", ""),
    ("a page keeps the policy it was first rendered with", "provider", PRERENDER,
     "            if now.0 == forms {\n", "            if now.0 == forms || true {\n"),
    ("a page of another policy is the one a browser holds", "provider", PRERENDER,
     "Representation::of(form.encoding, form.bytes.clone(), &headers)",
     "Representation::of(form.encoding, form.bytes.clone(), &self.headers)"),
    ("a page's policy is of another origin than it is kept under", "provider", MAIN,
     "        let policy = self.policy_for_with(&needs, script, forms.clone());\n",
     "        let _ = forms;\n"
     "        let policy = self.policy_for_with(&needs, script, self.identity.sign_in_origin());\n"),
    ("a page's policy waits for the provider", "provider", IDENTITY,
     "        crate::csp::origin_of(&accounts.provider.authorization_endpoint())\n",
     "        let _ = accounts.provider.ready();\n"
     "        crate::csp::origin_of(&accounts.provider.authorization_endpoint())\n"),
    ("the provider is not asked as the server starts", "provider", IDENTITY,
     "                while provider.ready().is_err() {\n",
     "                while false && provider.ready().is_err() {\n"),
    ("a provider that did not answer as the server started is not asked again", "provider",
     IDENTITY,
     "                    wait = (wait * 2).min(ASKED_AGAIN_AT_LAST);\n",
     "                    wait = (wait * 2).min(ASKED_AGAIN_AT_LAST);\n                    break;\n"),
    ("another provider's answer is taken", "provider", IDENTITY,
     "        Some(issuer) => *issuer == provider.issuer(),\n",
     "        Some(issuer) => !issuer.is_empty(),\n"),
    ("an answer that names no one is anyone's", "provider", IDENTITY,
     "        None => !provider.names_itself(),\n", "        None => true,\n"),
    ("an account is asked for of any provider", "provider", IDENTITY,
     "    if sign_up && provider.makes_accounts() {\n", "    if sign_up {\n"),
    ("an address's own query is lost", "provider", IDENTITY,
     "    let and = if endpoint.contains('?') { '&' } else { '?' };\n",
     "    let (endpoint, and) = (endpoint.split('?').next().unwrap_or_default(), '?');\n"),
    ("a development server signs in at a public origin", "provider", IDENTITY,
     "                is_not_a_public_development(deployment)?;\n                let provider",
     "                let provider"),
]


# How long one run of the tests may take. Past it the run is invalid.
TIMEOUT = 1200


def run_tests(name):
    suite = SUITES[name]
    try:
        child = producer_process.run(suite["command"], cwd=ROOT, timeout=TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"INVALID test producer: {type(error).__name__}", flush=True)
        return None
    print(child.stdout, flush=True)
    return cargo_assertion_results.validate(child.returncode, child.stdout, root=ROOT,
                                            sources=suite["sources"], expected=suite["names"])


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "a deployment signs its readers in through its OpenID provider (ADR-0450)",
              "commands": {name: suite["command"] for name, suite in SUITES.items()},
              "producer_sha256": digest(Path(__file__)),
              "sources": before, "baseline": {}, "controls": [], "restored": False,
              "valid": False}
    try:
        for name, suite in SUITES.items():
            baseline = run_tests(name)
            report["baseline"][name] = baseline._asdict() if baseline else None
            if (not baseline or not baseline.valid or baseline.failed
                    or baseline.passed != len(suite["names"])):
                print(f"the {name} suite's baseline:")
                print("FAIL: the unmutated baseline is not green; no control can mean anything")
                mutation_baseline.explain()
                return 1
        for name, suite, path, anchor, replacement in MUTANTS:
            original = path.read_text()
            if original.count(anchor) != 1 or anchor == replacement:
                print(f"INVALID anchor: {name}")
                report["error"] = f"anchor: {name}"
                return 1
            with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
                result = run_tests(suite)
            restored = digest(path) == before[str(path.relative_to(ROOT))]
            killed = bool(restored and result and result.valid and result.failed > 0)
            report["controls"].append({"name": name, "killed": killed, "restored": restored,
                                       "native": result._asdict() if result else None})
            print(f"{name}: {'KILLED' if killed else 'INVALID OR SURVIVED'}"
                  + (f" ({result.failed} of {result.passed + result.failed} tests fail)"
                     if killed else ""), flush=True)
            if not killed:
                return 1
        report["valid"] = True
    finally:
        report["restored"] = all(digest(path) == before[str(path.relative_to(ROOT))]
                                 for path in files)
        report["valid"] = report["valid"] and report["restored"]
        if args.report:
            args.report.write_text(json.dumps(report, indent=2) + "\n")
        killed = sum(control["killed"] for control in report["controls"])
        print(f"{killed} of {len(MUTANTS)} mutants killed; valid={report['valid']}, "
              f"restored={report['restored']}", flush=True)
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    sys.exit(main())
