#!/usr/bin/env python3
"""ADR-0396: what a production deployment refuses, and what it serves.

Each control undoes one rule:
- of the compiler (`compiler/pw-core/src/reserved.rs`): a page or an upload at
  a route the host answers itself, and what is under one;
- of the start (`spikes/own-renderer/server/src/production.rs`): each reason a
  deployment is refused for, before anything is opened, an address that may
  hold a password unsaid, `main` asking for them at all, and no port open until
  its database answers;
- of what it serves: the program's routes, its build's files and the platform's
  alone, by the method each is asked for with, for no session where it is none
  of them, uncached; a page where the development server has a route, and none
  where the host has one; no sign-in, said, and no session anyone's;
- of a failure: its cause kept from its reader, what failed logged, and none of
  the words of why;
- of its names: made with its own key, one key for each use;
- of a command where no one signs in: the program's to refuse, on each database
  layer, which has no session to hold it to.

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
import os
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
RULE = ROOT / "compiler/pw-core/src/reserved.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
SERVER = ROOT / "spikes/own-renderer/server"
MAIN = SERVER / "src/main.rs"
HOST = SERVER / "src/production.rs"
IDENTITY = SERVER / "src/identity.rs"

RULE_NAMES = [
    "a_page_at_a_path_of_its_own_is_not_reserved",
    "a_page_under_a_reserved_path_is_refused",
    "an_upload_under_a_reserved_path_is_refused",
]
HOST_NAMES = [
    "identity::tests::a_deployment_is_what_the_environment_states",
    "identity::invocation_tests::a_kept_session_is_no_ones_where_no_one_signs_in",
    "identity::tests::an_origin_is_a_scheme_a_host_and_a_port",
    "tests::prerender::a_page_where_the_development_server_has_a_route_is_the_programs",
    "tests::production_host::a_database_for_an_adapter_written_by_hand_is_refused",
    "tests::production_host::a_database_is_on_this_machine_or_refused",
    "tests::production_host::a_development_server_is_not_at_a_public_origin",
    "tests::production_host::a_dictionary_that_schedules_is_refused",
    "tests::production_host::a_key_made_for_one_use_is_no_others",
    "tests::production_host::a_page_and_a_command_that_stop_are_in_the_log",
    "tests::production_host::a_page_anywhere_is_not_where_the_hosts_routes_are",
    "tests::production_host::a_production_deployment_is_refused_a_build_that_is_not_its",
    "tests::production_host::a_production_deployment_is_refused_for_every_reason_at_once",
    "tests::production_host::a_production_deployment_serves_its_programs_routes",
    "tests::production_host::a_program_is_refused_where_what_it_keeps_would_be_lost",
    "tests::production_host::a_reader_is_told_what_failed_and_not_why",
    "tests::production_host::a_setting_that_is_no_text_is_refused",
    "tests::production_host::a_sign_in_where_there_is_none_is_said",
    "tests::production_host::each_route_of_the_servers_own_is_reserved",
    "tests::production_host::every_line_a_server_writes_goes_through_its_log",
    "tests::production_host::it_has_nothing_of_the_development_servers",
    "tests::production_host::it_says_that_it_serves_and_names_no_one",
    "tests::production_host::it_serves_the_files_its_build_sends_a_browser",
    "tests::production_host::it_serves_what_a_page_and_its_runtime_ask_for",
    "tests::production_host::the_index_is_kept_where_it_is_said",
    "tests::production_host::the_log_says_how_a_database_failed_and_none_of_its_words",
    "tests::production_host::what_failed_is_in_the_log_whoever_was_told",
    "tests::sign_in::what_a_provider_or_a_database_said_is_logged",
]
# Either names a throwaway one, where each test makes a schema of its own.
DATABASES = ["PW_TABLES_DATABASE_URL", "PW_STORE_DATABASE_URL", "PW_FEED_DATABASE_URL"]
DATABASE_NAMES = [
    "tests::production_host::on_postgres_a_command_its_database_refuses_is_in_the_log",
    "tests::production_host::on_postgres_a_feed_that_signs_no_one_in_runs_its_commands",
    "tests::production_host::on_postgres_a_store_that_signs_no_one_in_runs_its_commands",
    "tests::production_host::on_postgres_tables_that_sign_no_one_in_are_written",
]
PROCESS_NAMES = [
    "a_deployment_is_refused_a_setting_that_is_no_text",
    "a_deployment_does_not_listen_until_its_database_has_answered",
    "a_deployment_names_what_it_sends_with_its_own_key",
    "a_deployment_stated_whole_serves_its_program_alone",
    "a_deployment_that_must_not_start_says_every_reason_and_ends",
    "a_development_server_is_refused_at_a_public_origin",
]
FAILURE_NAMES = ["a_failure_is_one_only_where_a_database_failed_so"]
LIFETIME_NAMES = [
    "tests::second_host::a_deployment_states_how_long_its_sessions_live",
]
TEST = ["cargo", "test", "--quiet", "--locked", "-p"]
EXACT = ["--exact", "--test-threads=1", "--format=pretty"]
SUITES = {
    "rule": {
        "command": [*TEST, "pw-core", "--test", "reserved_routes", "--", *RULE_NAMES, *EXACT],
        "names": RULE_NAMES,
        "sources": [ROOT / "compiler/pw-core/tests/reserved_routes.rs"],
    },
    "host": {
        "command": [*TEST, "pw-dev-server", "--bin", "pw-dev-server", "--", *HOST_NAMES, *EXACT],
        "names": HOST_NAMES,
        # The files a failing test may fail in: its assertion's own.
        "sources": [IDENTITY, *(SERVER / "src/tests" / f"{name}.rs"
                                for name in ("prerender", "production_host", "sign_in"))],
    },
    "database": {
        "command": [*TEST, "pw-dev-server", "--bin", "pw-dev-server", "--", *DATABASE_NAMES, *EXACT],
        "names": DATABASE_NAMES,
        "sources": [SERVER / "src/tests/production_host.rs"],
    },
    "failures": {
        "command": [*TEST, "pw-table-postgres", "--test", "failed_lately", "--", *FAILURE_NAMES, *EXACT],
        "names": FAILURE_NAMES,
        "sources": [ROOT / "runtime/pw-table-postgres/tests/failed_lately.rs"],
    },
    "lifetimes": {
        "command": [*TEST, "pw-dev-server", "--bin", "pw-dev-server", "--", *LIFETIME_NAMES, *EXACT],
        "names": LIFETIME_NAMES,
        "sources": [SERVER / "src/tests/second_host.rs"],
    },
    "process": {
        "command": [*TEST, "pw-dev-server", "--test", "production", "--", *PROCESS_NAMES, *EXACT],
        "names": PROCESS_NAMES,
        "sources": [SERVER / "tests/production.rs"],
    },
}

# (what, suite, file, anchor, replacement)
MUTANTS = [
    # --- the compiler's rule ------------------------------------------------
    ("a route the host answers may be declared", "rule", CHECK,
     "        out.extend(crate::reserved::check(&u.hir));\n", ""),
    ("what is under such a path may be declared", "rule", RULE,
     "path == *r || (r.ends_with('/') && path.starts_with(r))", "path == *r"),
    ("what only begins as one may not be", "rule", RULE,
     "path == *r || (r.ends_with('/') && path.starts_with(r))", "path.starts_with(r)"),
    ("an upload may be at one", "rule", RULE,
     '            DeclKind::Upload => ["route", "serves"]\n', '            DeclKind::Upload => ["none", "neither"]\n'),
    ("an upload may be over one", "rule", RULE,
     "let takes = |r: &&str| r.starts_with(&under);", "let takes = |r: &&str| r.starts_with(&under) && false;"),
    # --- the start ----------------------------------------------------------
    ("an origin with no TLS is served", "host", HOST,
     '    if !deployment.origin.starts_with("https://") {\n', '    if deployment.origin.is_empty() {\n'),
    ("sessions nothing signs are served", "host", HOST,
     "    } else if let Err(why) = deployment.cookies() {\n        refused.push(why);\n    }\n", "    }\n"),
    ("a measurement's setting is kept", "host", HOST,
     '    if said("PW_FEED_TRANSACTIONS").is_some() {\n', '    if said("PW_FEED_TRANSACTIONS").is_some() && false {\n'),
    ("a setting it cannot run is found late", "host", HOST,
     "    refused.extend(unread(deployment, said));\n", "    let _ = unread;\n"),
    ("a database elsewhere is reached", "host", HOST,
     "is_some_and(|url| !is_on_this_machine(&url))", "is_some_and(|url| !is_on_this_machine(&url) && false)"),
    ("a database's address is said", "host", HOST,
     '            "{TABLES} is no database on this machine (its socket, or its loopback): this server \\\n'
     '             speaks to one without TLS"\n        ));\n',
     '            "{TABLES} is no database on this machine (its socket, or its loopback): this server \\\n'
     '             speaks to one without TLS: {:?}", said(TABLES)\n        ));\n'),
    # ADR-0460: the adapters written by hand are not a production deployment's.
    ("a database for an adapter written by hand is opened", "host", HOST,
     "BY_HAND.iter().filter(|name| said(name).is_some());", "BY_HAND.iter().filter(|name| said(name).is_some() && false);"),
    ("one of the two adapters written by hand is opened", "host", HOST,
     "BY_HAND.iter().filter(|name| said(name).is_some());", "BY_HAND.iter().skip(1).filter(|name| said(name).is_some());"),
    ("the address of a database for an adapter written by hand is said", "host", HOST,
     'use {TABLES}, for tables the program declares"\n', 'use {TABLES}, for tables the program declares: {:?}", said(name)\n'),
    ("a program is told to name a database it would be refused", "host", HOST,
     "        Some(name) if BY_HAND.contains(&name) => Some(format!(", "        Some(name) if BY_HAND.contains(&name) && false => Some(format!("),
    ("one host here is enough", "host", HOST,
     "names.iter().all(is_here)", "names.iter().any(is_here)"),
    ("where a host's name is said to be is not read", "host", HOST,
     "\n        && addresses.iter().all(|address| address.is_loopback())\n", "\n"),
    ("an address that names no host is here", "host", HOST,
     "    (!names.is_empty() || !addresses.is_empty())\n        && names", "    names"),
    ("an address that is no name is not here", "host", HOST,
     "(!names.is_empty() || !addresses.is_empty())", "!names.is_empty()"),
    ("a socket is no database here", "host", HOST,
     "        Host::Unix(_) => true,\n", "        Host::Unix(_) => false,\n"),
    ("the feed is kept in memory", "host", HOST,
     '            Some("PW_FEED_DATABASE_URL")\n', "            None\n"),
    ("the store is kept in memory", "host", HOST,
     '            Some("PW_STORE_DATABASE_URL")\n', "            None\n"),
    ("a scheduled run is kept in memory", "host", HOST,
     'self.imports("store:") || self.imports(SCHEDULES)', 'self.imports("store:")'),
    ("declared tables are kept in memory", "host", HOST,
     "            Some(TABLES)\n", "            None\n"),
    ("uploads are kept beside the build", "host", HOST,
     '        (!program.uploads.is_empty(), "PW_BLOB_DIR", LOST),\n', ""),
    ("an upload no one may send is taken", "host", HOST,
     '    if !program.uploads.is_empty() && said("PW_IDENTITY")', '    if false && said("PW_IDENTITY")'),
    ("an upload's limit that is none is found late", "host", HOST,
     "    refused.extend(crate::uploads::lowered_as_said(program.uploads.clone(), said).err());\n", ""),
    ("a session may be kept longer than there are dates", "lifetimes", IDENTITY,
     "Ok(n) if (1..=A_CENTURY).contains(&n) =>", "Ok(n) if n >= 1 =>"),
    ("a setting of any kind that is no text was not said", "host", HOST,
     "        .filter(|(_, value)| value.to_str().is_none())\n", "        .filter(|(_, value)| value.to_str().is_none() && false)\n"),
    ("anyone's setting is this server's", "host", HOST,
     "        .filter(|name| is_a_setting(name))\n", ""),
    ("a setting that is no text is not looked for", "process", MAIN,
     "        let mut refused = production::not_text(std::env::vars_os());\n", "        let mut refused = Vec::new();\n"),
    ("a development server is at a public origin", "host", IDENTITY,
     "    if deployment.development && !deployment.loopback() {\n",
     "    if deployment.development && !deployment.loopback() && false {\n"),
    ("only a development server has no sign-in", "host", IDENTITY,
     "    if deployment.development && !deployment.loopback() {\n",
     "    if !deployment.loopback() {\n"),
    ("the dictionary's index is in the checkout whatever is said", "host", SERVER / "src/kiokun.rs",
     '    said.map_or_else(\n', '    said.filter(|_| false).map_or_else(\n'),
    ("a place that is not there is taken", "host", HOST,
     "            Some(at) if !Path::new(&at).is_dir() => {\n",
     "            Some(at) if !Path::new(&at).is_dir() && false => {\n"),
    ("a program that keeps nothing is refused", "host", HOST,
     ".filter(|(needed, ..)| *needed)", ".filter(|(needed, ..)| *needed || true)"),
    ("the sample dictionary is served", "host", HOST,
     '    let is_kiokun = program.imports("kiokun:");\n', '    let is_kiokun = program.imports("kiokun:") && false;\n'),
    ("a dictionary's runs are lost", "host", HOST,
     "    if is_kiokun && program.database().is_none()", "    if false && program.database().is_none()"),
    ("a development build is served", "host", HOST,
     "    if !program.is_packaged {\n", "    if !program.is_packaged && false {\n"),
    ("a build that is not whole is served", "host", HOST,
     "        Err(why) => refused.push(why),\n", "        Err(_) => {}\n"),
    ("an empty PW_DEPLOYMENT is a development one", "host", IDENTITY,
     '            None | Some("development") => true,\n', '            None | Some("" | "development") => true,\n'),
    ("a setting that is no text was not said", "host", IDENTITY,
     'Err(std::env::VarError::NotUnicode(_)) => Err(format!("{name} is no text")),',
     "Err(std::env::VarError::NotUnicode(_)) => Ok::<_, String>(None),"),
    ("an origin's host may be anything", "host", IDENTITY,
     "    !host.is_empty() && host.bytes().all(is_in_a_name) &&", "    !host.is_empty() &&"),
    ("an origin's port may be anything", "host", IDENTITY,
     "port.is_none_or(is_port)", "port.is_none_or(|_| true)"),
    ("it starts whatever its environment", "process", MAIN,
     "    if !deployment.development {\n        production::hide_panics();\n",
     "    if !deployment.development && false {\n        production::hide_panics();\n"),
    ("a port that is none is another", "process", MAIN,
     '.unwrap_or_else(|| {\n                eprintln!("pw dev server: PORT is no port, a number from 1 to 65535");\n'
     "                std::process::exit(1);\n            }),\n", ".unwrap_or(3143),\n"),
    ("any port that is free is one", "process", MAIN, "p.parse().ok().filter(|port| *port > 0)", "p.parse().ok()"),
    ("a command that did not commit is not logged", "host", MAIN,
     '                production::log(&format!("`{component_id}` did not commit"), why);\n', "                let _ = why;\n"),
    ("one that was refused is logged as one that failed", "host", MAIN,
     "if let (Some(why), None) = (&answered.why, &answered.refused) {", "if let (Some(why), _) = (&answered.why, &answered.refused) {"),
    ("an attribute that cannot be computed is nought", "host", MAIN,
     '                .map_err(|e| format!("part `{path}`: {e}"))?\n', '                .unwrap_or(Some(Val::S64(0)))\n'),
    ("it listens before its database has answered", "process", MAIN,
     '    let feed = match std::env::var("PW_FEED_DATABASE_URL") {\n',
     '    let _early = TcpListener::bind(("127.0.0.1", port));\n'
     '    let feed = match std::env::var("PW_FEED_DATABASE_URL") {\n'),
    ("a refusal goes on", "process", HOST,
     "    std::process::exit(1);\n", ""),
    ("the first reason is the only one said", "process", HOST,
     "    for reason in reasons {\n", "    for reason in &reasons[..1] {\n"),
    # --- what it serves -----------------------------------------------------
    ("a production deployment is served as a development one", "process", MAIN,
     "                s.production = !deployment.development;\n", "                s.production = false;\n"),
    ("it serves what a development server does", "host", MAIN,
     "    if server.production && !production::serves(server, method, route) {\n",
     "    if server.production && !production::serves(server, method, route) && false {\n"),
    ("a refused request is given a session", "host", MAIN,
     '    respond(stream, code, "text/plain; charset=utf-8", "", false, line);\n',
     '    respond(stream, code, "text/plain; charset=utf-8", "", true, line);\n'),
    ("what it does not serve may be cached", "host", MAIN,
     '    respond(stream, code, "text/plain; charset=utf-8", "", false, line);\n',
     '    write_response(stream, code, "text/plain; charset=utf-8", "", line);\n'),
    ("a module that is not there may be cached", "host", MAIN,
     'let kept = if code == 200 { "" } else { PRIVATE };', 'let kept = if code == 0 { PRIVATE } else { "" };'),
    ("it does not say that it serves", "host", HOST, '    ("GET", HEALTH),\n', '    ("GET", "/"),\n'),
    ("the platform's routes are asked for by any method", "host", HOST,
     "PLATFORM.contains(&(method, route))", "PLATFORM.iter().any(|(_, r)| *r == route)"),
    ("a page is not served", "host", HOST,
     "                || server.page_route_at(route).is_some()\n", ""),
    ("a page is asked for by any method", "host", HOST,
     "    is_the_programs || PLATFORM", "    is_the_programs || server.page_route_at(route).is_some() || PLATFORM"),
    ("a page anywhere opens the host's own routes", "host", MAIN,
     "            .filter(|_| !production::is_the_hosts(path));\n", "            .filter(|_| true);\n"),
    ("a page anywhere is at the host's own routes", "host", MAIN,
     "        if production::is_the_hosts(path) {\n", "        if production::is_the_hosts(path) && false {\n"),
    ("the host's paths are its own alone", "host", HOST,
     "path == *r || (r.ends_with('/') && path.starts_with(*r))", "path == *r"),
    ("a page anywhere hides a file of the build", "host", MAIN,
     "            if !params.is_empty() && self.sends_a_file_at(path) {\n",
     "            if !params.is_empty() && self.sends_a_file_at(path) && false {\n"),
    ("a page anywhere hides a file of a development build", "host", MAIN,
     "(!self.production && !name.contains('/') && is_there())", "false"),
    ("a file of the build is not served", "host", HOST,
     "                || server.delivery.sent.contains(route)\n", ""),
    ("only a file named at its version is served", "host", HOST,
     "                || server.delivery.sent.contains(route)\n                || server.page",
     "                || server.delivery.files.contains(route)\n                || server.page"),
    ("what the compiler says to the host is served", "host", MAIN,
     '        "webmanifest" => "application/manifest+json",\n',
     '        "webmanifest" | "json" => "application/manifest+json",\n'),
    ("a handler's module is not served", "host", HOST,
     "            MODULES.iter().any(|under| route.starts_with(under))\n                || server", "            server"),
    ("a command is not served", "host", HOST,
     '            route.strip_prefix("/command/").is_some_and(|id| {\n',
     '            route.strip_prefix("/command/").is_some_and(|id| id.is_empty() && {\n'),
    ("any command's name is served", "host", HOST,
     "                server.components.contains_key(id)\n                    && server.is_command(id)\n"
     "                    && !server", "                !server"),
    ("a provider's route is served where there is none", "host", HOST,
     "(route == WEBHOOK && server.payments.get().is_some())", "route == WEBHOOK"),
    ("an upload is not served", "host", HOST,
     " || server.uploads.claims(method, route)\n", "\n"),
    ("the development server's menu hides a page", "host", MAIN,
     '        ("GET", "/menu") if routed.is_none() => {\n', '        ("GET", "/menu") => {\n'),
    ("the development server's pages hide a page", "host", MAIN,
     'if route.starts_with("/page/") && routed.is_none() => {\n', 'if route.starts_with("/page/") => {\n'),
    ("a deployment with no sign-in has guests", "host", IDENTITY,
     "        *self.mode.write().expect(\"mode\") = Mode::NoSignIn;\n        self.principals.set_accounts(true);\n",
     "        *self.mode.write().expect(\"mode\") = Mode::NoSignIn;\n        self.principals.set_accounts(false);\n"),
    ("a kept session is someone's where no one signs in", "host", IDENTITY,
     "self.0.kept.get().filter(|_| !self.signs_no_one_in())", "self.0.kept.get()"),
    ("a sign-in where there is none is not said", "host", IDENTITY,
     '            ("GET", _) if is_signing_in && self.has_no_sign_in() => Some(no_sign_in()),\n', ""),
    # --- what it says of a failure ------------------------------------------
    ("a reader is told why", "host", MAIN,
     "        if self.production {\n            what\n", "        if self.production && false {\n            what\n"),
    ("a page says itself why it failed", "host", MAIN,
     '.told(format!("`{}` cannot be shown", template.name), &why)',
     '.told(format!("`{}` cannot be shown: {why}", template.name), &why)'),
    ("a page that asks nothing says why it failed", "host", MAIN,
     'let why = server.told(format!("`{path}` cannot be shown"), &why);\n', ""),
    ("a page that moves nowhere says why", "host", MAIN,
     'server.told(format!("`{page}` cannot be moved"), &why)',
     'server.told(format!("`{page}` cannot be moved: {why}"), &why)'),
    ("a region that did not come is not logged", "host", MAIN,
     'production::log(&format!("`{resource}` was not answered"), why);', "let _ = (resource, why);"),
    ("a query that was not read again is not logged", "host", MAIN,
     'production::log("a query was not read again", &why);', "let _ = &why;"),
    ("a page not kept current is not logged", "host", MAIN,
     'production::log("an open page cannot be kept current", why);', "let _ = why;"),
    ("the log is told why, in its words", "host", HOST,
     '        Some(how) => say(&format!("{what}: {how}")),\n', '        Some(how) => say(&format!("{what}: {how}: {why}")),\n'),
    ("the log is told why, where no database failed", "host", HOST,
     "        None => say(what),\n", '        None => say(&format!("{what}: {why}")),\n'),
    ("the log does not say that its database failed", "host", HOST,
     '        Some(how) => say(&format!("{what}: {how}")),\n', "        Some(_) => say(what),\n"),
    ("a line is written beside the log, with its cause", "host", MAIN,
     'production::log("a pending upload was not inspected", &why);',
     'eprintln!("pw dev server: a pending upload was not inspected: {why}");'),
    ("a database with no room is one that refused", "host", HOST,
     '        Some("53") => "the database has no room: no connection, memory or disk left",\n', ""),
    ("a reader says that the database failed", "host", HOST,
     "        pw_table_postgres::failed_lately(code).then_some(code)\n", "        Some(code)\n"),
    ("a database's failure is not noted", "failures", ROOT / "runtime/pw-table-postgres/src/lib.rs",
     '    note_failure(e.code().map_or("", SqlState::code));\n', ""),
    ("any failure is a database's", "failures", ROOT / "runtime/pw-table-postgres/src/lib.rs",
     "    let at = failed.get(code);\n", "    let at = failed.get(code).or(Some(&Instant::now())).copied();\n"),
    ("a request writes a line of the log", "host", HOST,
     'let line = line.replace(char::is_control, " ");', "let line = line.to_string();"),
    ("a provider's refusal is told", "host", IDENTITY,
     'return Some(refused("the provider did not confirm it"));', "return Some(refused(&why));"),
    ("a database's words are told to who signs in", "host", IDENTITY,
     'return Some(refused("it could not be confirmed"));', "return Some(refused(&why));"),
    ("a database's words are told to who signs out", "host", IDENTITY,
     '"<p role=\\"alert\\">Sign-out was not completed.</p>",', "&why,"),
    ("a sign-in that did not start is not logged", "host", IDENTITY,
     'crate::production::log("a sign-in was not started", &why);', "let _ = &why;"),
    # --- its names ----------------------------------------------------------
    ("one key is made for every use", "host", IDENTITY,
     'let named = format!("pw.key.v1\\0{what}");', 'let named = format!("pw.key.v1\\0{}", what.len() * 0);'),
    ("its names are made with the published key", "process", MAIN,
     "        production::keyed_by(keys);\n", "        let _ = keys;\n"),
    ("its entries are named with the published key", "process", HOST,
     "            Some(keys) => pw_resource::ExplicitIdentityKey(keys.entries.clone()).identity_key(),\n",
     "            Some(_) => pw_resource::DevelopmentIdentityKey.identity_key(),\n"),
    ("its instances are named with the published key", "process", HOST,
     "        .map_or(DEVELOPMENT_INSTANCES, |keys| keys.instances.as_str())\n",
     "        .map_or(DEVELOPMENT_INSTANCES, |_| DEVELOPMENT_INSTANCES)\n"),
    # --- a command where no one signs in ------------------------------------
    ("a reader with no session is held to one", "database", IDENTITY,
     "matches!(self.reader, ReaderIdentity::Guest) || self.principals.signs_no_one_in()",
     "matches!(self.reader, ReaderIdentity::Guest)"),
    ("the feed looks for a session it has not", "database", SERVER / "src/feed_pg.rs",
     "        if actor.has_no_session() {\n", "        if false {\n"),
    ("the store looks for one", "database", SERVER / "src/store_pg.rs",
     "        if actor.has_no_session() {\n", "        if false {\n"),
    ("a commit looks for one", "database", SERVER / "src/hosts.rs",
     "    if actor.has_no_session() {\n", "    if false {\n"),
    ("a program's tables look for one", "database", SERVER / "src/tables_pg.rs",
     "        if actor.has_no_session() {\n            actor.ensure_local_current()?;\n",
     "        if false {\n            actor.ensure_local_current()?;\n"),
    ("a program's tables look for one again, having written nothing", "database", SERVER / "src/tables_pg.rs",
     "            Some(actor) if actor.has_no_session() => {\n", "            Some(actor) if false && actor.has_no_session() => {\n"),
    ("a program's tables do not ask who it is as they commit", "database", SERVER / "src/tables_pg.rs",
     "            && actor.has_no_session()\n            && let Err(e)", "            && false\n            && let Err(e)"),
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
    if not any(os.environ.get(name) for name in DATABASES):
        print("FAIL: no database is named (PW_TABLES_DATABASE_URL, PW_STORE_DATABASE_URL or")
        print("PW_FEED_DATABASE_URL); without one its tests pass doing nothing, and no control")
        print("of theirs can mean anything")
        return 1
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "what a production deployment refuses, and what it serves (ADR-0396)",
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
