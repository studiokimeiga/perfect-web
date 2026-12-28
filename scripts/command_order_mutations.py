#!/usr/bin/env python3
"""Mutation controls for ADR-0305: a page's commands run in the order it sent
them.

Each mutant undoes one piece:
- the server's: a command run without waiting for the one it names; one run
  whose named one never came, or was answered early, or is still running;
  the wait not waited, or never ended; a command closed unrun, or answered
  early, taken for one that ran; another session's command taken for the
  one named; one in flight let go past the bound; a session forgotten that
  keeps its commands' order; an early answer that is no refusal; and the end
  of every wait (ADR-0460): commands that wait for themselves, one that runs
  waited for with no end, any number that wait or are under way, a place not
  given back; a press run each time it is sent; a GET's body waited for;
- the runtime's: a command that names none before it, or the first and not
  the latest; an early answer taken for a failure; one sent again at once,
  or naming the one before it again; a command kept unanswered after its
  answer; one whose answer never settles what waits for it; and one the host is
  too busy for sent again at once, or without end; and one that may have run told
  as one that did not, or the other way about; one the host does not know the outcome
  of told as one that failed.

The server's must fail its tests (`order::`, and the command route's over
HTTP), or the deployed host's (`tests/production.rs`); the runtime's, `e2e/command-order.spec.mjs` in Chromium. Run from the
repository root; `just e14-command-order` records the output. The source is
restored after every mutant, whatever happens.
"""

import os
import pathlib
import re
import signal
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server/src/main.rs"
ORDER = ROOT / "spikes/own-renderer/server/src/order.rs"
RUNTIME = ROOT / "spikes/own-renderer/public/pw-runtime.mjs"

# (what, suite, file, anchor, replacement)
MUTANTS = [
    (
        "a command is run without waiting for the one it names",
        "server",
        SERVER,
        # Re-anchored by track store-accounts: the wait follows the stale
        # check, for a command no kept answer answered (Q3).
        '                && let Some(after) = header("pw-after")\n',
        '                && let Some(after) = header("pw-after").filter(|_| false)\n',
    ),
    (
        "one whose named one never came runs, past the wait",
        "server",
        ORDER,
        # Re-anchored by ADR-0460: one deadline for each thing waited for.
        "            if now >= until {\n"
        "                break Turn::Early;\n",
        "            if now >= until {\n"
        "                break Turn::Run;\n",
    ),
    (
        "one whose named one was answered early runs",
        "server",
        ORDER,
        "            Some(Fate::Early) => return Turn::Early,\n",
        "            Some(Fate::Early) => return Turn::Run,\n",
    ),
    (
        "one whose named one is still running runs",
        "server",
        ORDER,
        "                Some(Fate::Here) => began + self.runs,\n",
        "                Some(Fate::Here) => break Turn::Run,\n",
    ),
    (
        "the wait for the named one is not waited",
        "server",
        ORDER,
        "        let deadline = began + self.wait;\n",
        "        let deadline = began;\n",
    ),
    (
        "the wait for the named one has no end",
        "server",
        ORDER,
        "        let deadline = began + self.wait;\n",
        "        let deadline = began + self.wait + Duration::from_secs(30);\n",
    ),
    (
        "a command answered early is taken for one that ran",
        "server",
        SERVER,
        '                    if let Some(arrival) = arrival {\n                        arrival.early();\n                    }\n',
        '                    drop(arrival);\n',
    ),
    (
        # Re-anchored by ADR-0381: a command held before it runs vanishes by
        # the same lines, so the drop's are named by its comment.
        "a command closed unrun is taken for one that ran",
        "server",
        SERVER,
        '                    // Never run: what follows it waits for it to be sent again.\n                    if let Some(arrival) = arrival {\n                        arrival.vanish();\n                    }\n',
        '                    // Never run: what follows it waits for it to be sent again.\n                    drop(arrival);\n',
    ),
    (
        "another session's command is taken for the one named",
        "server",
        ORDER,
        "        (self.fates.get(session))\n"
        "            .and_then(|kept| kept.iter().find(|(i, _)| i == interaction))\n",
        "        let _ = session;\n"
        "        (self.fates.values().flatten())\n"
        "            .find(|(i, _)| i == interaction)\n",
    ),
    (
        "a command in flight is let go past the bound",
        "server",
        ORDER,
        "                    .position(|(i, fate)| *fate != Fate::Here && !named(i))\n",
        "                    .position(|(i, _)| !named(i))\n",
    ),
    (
        "one that others wait for is let go before they hear of it",
        "server",
        ORDER,
        "                    .position(|(i, fate)| *fate != Fate::Here && !named(i))\n",
        "                    .position(|(i, fate)| *fate != Fate::Here && (true || !named(i)))\n",
    ),
    # --- every wait ends (ADR-0460) -----------------------------------------
    (
        "a command waits for itself",
        "server",
        ORDER,
        "            if one == interaction {\n",
        "            if one == interaction && one != after {\n",
    ),
    (
        "commands wait for each other",
        "server",
        ORDER,
        "            next.extend(named.filter(|name| seen.insert(name)));\n",
        "            let _ = named.filter(|name| seen.insert(name)).count();\n",
    ),
    (
        "only two that wait for each other are found",
        "server",
        ORDER,
        "            next.extend(named.filter(|name| seen.insert(name)));\n",
        "            next.extend(named.filter(|name| *name == interaction && seen.insert(name)));\n",
    ),
    (
        "any command that waits for one that waits is taken for a ring",
        "server",
        ORDER,
        "            if one == interaction {\n",
        "            if one == interaction || one != after {\n",
    ),
    (
        "one that runs is waited for with no end",
        "server",
        ORDER,
        "                Some(Fate::Here) => began + self.runs,\n",
        "                Some(Fate::Here) => now + self.runs,\n",
    ),
    (
        "one that runs is waited for no longer than one that is not here",
        "server",
        ORDER,
        "                Some(Fate::Here) => began + self.runs,\n",
        "                Some(Fate::Here) => deadline,\n",
    ),
    (
        "any number of a session's commands are under way",
        "server",
        ORDER,
        "of_session >= OF_A_SESSION || commands",
        "commands",
    ),
    (
        "any number of the host's commands wait",
        "server",
        ORDER,
        "        if commands.waiting_in_all >= self.host_waits {\n",
        "        if false {\n",
    ),
    (
        "a place is not given back in its session",
        "server",
        ORDER,
        "            waiting.retain(|w| w.number != number);\n",
        "",
    ),
    (
        "a place is not given back in the host",
        "server",
        ORDER,
        "        self.waiting_in_all -= 1;\n",
        "",
    ),
    (
        "any number of the host's commands are under way",
        "server",
        ORDER,
        " || commands.under_way_in_all >= self.host_commands {",
        " {",
    ),
    (
        "a command answered is still under way in its session",
        "server",
        ORDER,
        "            *left -= 1;\n",
        "",
    ),
    (
        "a command answered is still under way in the host",
        "server",
        ORDER,
        "        commands.under_way_in_all -= 1;\n",
        "",
    ),
    (
        "a small host runs no command",
        "server",
        ORDER,
        "    (connections / 8).max(1)\n",
        "    connections / 8\n",
    ),
    (
        "every command under way may wait",
        "server",
        ORDER,
        "            host_waits: commands_among(connections) / 2,\n",
        "            host_waits: commands_among(connections),\n",
    ),
    (
        "a command under way is not counted",
        "server",
        SERVER,
        "            let Some(_under_way) = server.order.under_way(&session) else {\n",
        "            let Some(_) = server.order.under_way(&session) else {\n",
    ),
    (
        "one past those under way is not told that it ran nothing",
        "server",
        SERVER,
        '                let busy = serde_json::json!({ "committed": false, "early": true, "busy": true });\n',
        '                let busy = serde_json::json!({ "committed": false });\n',
    ),
    # --- a press is run once, whatever its command declares (ADR-0460) -------
    (
        "a press of a command that declares nothing runs each time it is sent",
        "server",
        SERVER,
        "            (None, Some(_)) => \"its press\",\n            (None, None) => {\n",
        "            (None, _) => {\n",
    ),
    # --- a request that says it has a body (ADR-0460) ------------------------
    (
        "a GET's body is waited for",
        "process",
        SERVER,
        '    if method == "GET" && length > 0 {\n',
        '    if method == "GET" && length > 1 << 20 {\n',
    ),
    (
        "a deployment's order does not know its connections",
        "process",
        SERVER,
        "order::Order::default().among(connections);",
        "order::Order::default();",
    ),
    (
        "one past those that may wait is run",
        "process",
        SERVER,
        "let turn @ (order::Turn::Early | order::Turn::Busy) =",
        "let turn @ order::Turn::Early =",
    ),
    (
        "one is not known by its own name",
        "process",
        SERVER,
        ".follow(&session, interaction.as_deref(), &after)",
        ".follow(&session, None, &after)",
    ),
    (
        "a session forgotten keeps its commands' fates",
        "server",
        ORDER,
        "        commands.fates.remove(session);\n",
        "        let _ = (&mut commands, session);\n",
    ),
    (
        "a session forgotten for idleness keeps its commands' order",
        "server",
        SERVER,
        "            self.order.forget(session);\n",
        "",
    ),
    (
        "an early answer is answered as a commit's",
        "browser",
        SERVER,
        "                respond_json(&mut stream, 409, &session, fresh, &early.to_string());\n",
        "                respond_json(&mut stream, 202, &session, fresh, &early.to_string());\n",
    ),
    (
        "a command names none before it",
        "browser",
        RUNTIME,
        '          ...(after && { "pw-after": after }),\n',
        "",
    ),
    (
        "a command names the first unanswered, not the latest",
        "browser",
        RUNTIME,
        "  const after = [...unanswered.keys()].at(-1);\n",
        "  const after = [...unanswered.keys()].at(0);\n",
    ),
    (
        "an early answer is taken for a failure",
        "browser",
        RUNTIME,
        "    if (response.status === 409) {\n",
        "    if (false) {\n",
    ),
    (
        # Re-anchored by ADR-0381: a send given up while the one before it is
        # unanswered waits its turn by the same lines, so the early answer's
        # are named by the line before them.
        "an early answer is sent again at once",
        "browser",
        RUNTIME,
        "        REPORT: log.push(`${component} sent again: the one before it had not arrived`);\n"
        "        await Promise.all(before);\n",
        "        REPORT: log.push(`${component} sent again: the one before it had not arrived`);\n",
    ),
    (
        # Re-anchored by ADR-0381, as above.
        "an early answer is sent again naming the one before it",
        "browser",
        RUNTIME,
        "        REPORT: log.push(`${component} sent again: the one before it had not arrived`);\n"
        "        await Promise.all(before);\n"
        "        after = undefined;\n",
        "        REPORT: log.push(`${component} sent again: the one before it had not arrived`);\n"
        "        await Promise.all(before);\n",
    ),
    (
        "one the host is too busy for is sent again without end",
        "browser",
        RUNTIME,
        '          if (busy > 2) throw new Unreachable(component, "busy", lost);\n',
        "",
    ),
    (
        "one the host is too busy for is told as failed at once",
        "browser",
        RUNTIME,
        '          if (busy > 2) throw new Unreachable(component, "busy", lost);\n',
        '          throw new Unreachable(component, "busy", lost);\n',
    ),
    (
        "one that may have run before the host was too busy is told as never sent",
        "browser",
        RUNTIME,
        'throw new Unreachable(component, "busy", lost);',
        'throw new Unreachable(component, "busy");',
    ),
    (
        "one that may have run before the host refused it is told that it failed",
        "browser",
        RUNTIME,
        "      else if (lost) throw new Unreachable(component, `HTTP ${response.status}`, lost);\n",
        "",
    ),
    (
        "one that may have run before the host kept nothing of it is told that it failed",
        "browser",
        RUNTIME,
        '    if (lost && answer.committed !== true && ',
        '    if (false && answer.committed !== true && ',
    ),
    (
        "one answered an error once its first sending was lost is told as one that may have run",
        "browser",
        RUNTIME,
        '    if (lost && answer.committed !== true && answer.result?.$case !== "err") {\n',
        '    if (lost && answer.committed !== true) {\n',
    ),
    (
        "one the host kept nothing of at its one sending is told as one that may have run",
        "browser",
        RUNTIME,
        '    if (lost && answer.committed !== true && ',
        '    if (answer.committed !== true && ',
    ),
    (
        "one whose only send had no answer is told as never sent",
        "browser",
        RUNTIME,
        "attempt >= retry.max) throw new Unreachable(component, error, lost);",
        "attempt >= retry.max) throw new Unreachable(component, error, lost > 1);",
    ),
    (
        "the network is asked after a send has failed, and not as it begins",
        "browser",
        RUNTIME,
        "      if (leaves || response || ",
        "      if (navigator.onLine || ",
    ),
    (
        "one sent with no network is told as one that may have run",
        "browser",
        RUNTIME,
        "      if (leaves || response || unheard.signal.aborted) lost += 1;\n",
        "      lost += 1;\n",
    ),
    (
        "one whose outcome the host does not know is told that it failed",
        "browser",
        RUNTIME,
        '      if (said?.outcome === "unknown") failed.says = PLATFORM_SAYS.unknown;\n      // Of this send alone: one before it may have run.\n      else if (lost)',
        '      if (lost)',
    ),
    (
        "one that ran as its session changed is told to reload alone",
        "server",
        SERVER,
        "Reload the page. Look before trying again.",
        "Reload the page.",
    ),
    (
        "one that surely did not run is told as one that may have",
        "browser",
        RUNTIME,
        "    this.says = perhaps ? PLATFORM_SAYS.perhaps : PLATFORM_SAYS.unreachable;\n",
        "    this.says = PLATFORM_SAYS.perhaps;\n",
    ),
    (
        "one the host is too busy for is sent again without a pause",
        "browser",
        RUNTIME,
        "setTimeout(resolve, resendDelay({ jitter: true }, busy++))",
        "setTimeout(resolve, 0 * busy++)",
    ),
    (
        "a command is kept unanswered after its answer",
        "browser",
        RUNTIME,
        "    unanswered.delete(interaction);\n",
        "",
    ),
    (
        "an answer settles nothing that waits for it",
        "browser",
        RUNTIME,
        "    answered();\n",
        "",
    ),
]

CARGO = {
    "server": [
        "cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--",
        "order::", "a_pages_command", "a_session_forgotten_takes_its_commands_order",
        "tests::under_way::", "tests::sent_again::",
        "logout_after_commit_refuses_private_delivery",
    ],
    # The host as it is deployed, over HTTP.
    "process": [
        "cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--test",
        "production", "--", "commands_that_name_each_other_are_answered",
        "a_deployment_keeps_connections_for_the_commands_that_run",
        "a_get_with_a_body_is_not_waited_for",
    ],
}
BROWSER = ["e2e/command-order.spec.mjs", "--project=chromium"]

# How long one command may run. Past the bound it is killed with everything
# it started, and the run counts as failing.
BOUND = 900


def bounded(cmd, **kw):
    """(output, returncode), or (output, None) when it ran past the bound."""
    p = subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, **kw)
    try:
        out, _ = p.communicate(timeout=BOUND)
        return out, p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        out, _ = p.communicate()
        return out, None


def cargo_tests(suite):
    """(built, passed, failed) over the suite's tests."""
    out, code = bounded(CARGO[suite], cwd=ROOT)
    if code is None:
        return True, 0, 1
    found = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
    if not found:
        return False, 0, 0
    return True, sum(int(p) for p, _ in found), sum(int(f) for _, f in found)


def browser_tests(_suite="browser"):
    """(built, passed, failed) for the browser tests, after a build: the page,
    and the server the suite runs, which `run.sh` does not build."""
    built = subprocess.run(
        ["bash", "spikes/own-renderer/run.sh"],
        cwd=ROOT,
        env={**os.environ, "BUILD_ONLY": "1"},
        capture_output=True,
        text=True,
    )
    if built.returncode != 0:
        return False, 0, 0
    server = subprocess.run(
        ["cargo", "build", "--quiet", "--locked", "-p", "pw-dev-server"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if server.returncode != 0:
        return False, 0, 0
    out, code = bounded(
        ["pnpm", "exec", "playwright", "test", *BROWSER, "--reporter=line"],
        cwd=ROOT / "spikes/own-renderer",
    )
    if code is None:
        return True, 0, 1
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out)
    passed = sum(int(n) for n in re.findall(r"(\d+) passed", out))
    failed = sum(int(n) for n in re.findall(r"(\d+) failed", out))
    return passed + failed > 0, passed, failed


SUITES = {"server": cargo_tests, "process": cargo_tests, "browser": browser_tests}


def main():
    # `--suites server,process` runs those alone, as a partial run says it is.
    chosen = sys.argv[2].split(",") if sys.argv[1:2] == ["--suites"] else [*SUITES]
    mutants = [m for m in MUTANTS if m[1] in chosen]
    import mutation_baseline  # keeps what each command says, for a red baseline
    # Stopped from outside, the source is still restored: SIGTERM raises
    # here, and the `finally` below runs.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    for suite in chosen:
        run = SUITES[suite]
        built, passed, failed = run(suite)
        print(f"baseline ({suite}): {passed} passed, {failed} failed", flush=True)
        if not built or failed or not passed:
            print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
            mutation_baseline.explain()
            return 1

    survivors = 0
    for what, suite, path, anchor, replacement in mutants:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = SUITES[suite](suite)
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what} [{suite}]: {verdict}", flush=True)
    # The page and the server are built again from the restored source.
    if "browser" in chosen:
        browser_tests()

    left = f" (of {len(MUTANTS)}: {', '.join(chosen)} alone)" if mutants != MUTANTS else ""
    print(f"{len(mutants) - survivors} of {len(mutants)} mutants killed{left}")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
