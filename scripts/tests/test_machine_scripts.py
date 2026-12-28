"""`deploy/machine/switch.sh` and `backup.sh` (ADR-0447), run whole in a folder
of their own, with a program for each of the machine's that they call; and
`setup.sh`, as far as the first thing it would install.

What the scripts do on a real machine, `deploy/try-machine.sh` tries on one of
GitHub's. Here is what is hard to bring about there: a disk that is full at a
given step, a terminal that goes away, a copy that fails three nights.
"""
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tarfile
import tempfile
import textwrap
import time
import unittest

MACHINE = Path(__file__).resolve().parents[2] / "deploy/machine"

A, B, C, D, E = (letter * 40 for letter in "abcde")

# A release's `kind` says how its host does: `good`, `ends` (it ends as it
# starts, and is started again), or `mute` (it runs, and never says it serves).
STUBS = {
    "id": '[ "${1:-}" = -un ] && echo "${AS:-postgres}" || echo 0',
    "apt-get": 'echo "apt-get $*" >> "$TRIED/asked"; [ "$1" != install ]',
    "flock": '[ -z "${BUSY:-}" ]',
    "systemctl": """
        echo "$*" >> "$TRIED/asked"
        case "$1" in
          restart) cat "$TRIED/opt/current/kind" > "$TRIED/runs" ;;
          stop) echo none > "$TRIED/runs" ;;
          show) if [ "$4" = ActiveState ]; then
                  case "$(cat "$TRIED/runs")" in none) echo inactive ;; ends) echo activating ;; *) echo active ;; esac
                  exit
                fi
                [ "$(cat "$TRIED/runs")" != ends ] || echo again >> "$TRIED/ended"
                cat "$TRIED/ended" 2> /dev/null | wc -l ;;
          is-failed) exit 1 ;;
        esac""",
    "curl": '[ "$(cat "$TRIED/runs")" = good ]',
    "journalctl": "echo 'why it ended'",
    "mv": """
        if [ "$1" = -T ]; then
          [ "$2" != "${NO_MOVE_OF:-}" ] || { echo "mv: no" >&2; exit 1; }
          exec python3 -c 'import os, sys; os.rename(*sys.argv[1:])' "$2" "$3"
        fi
        exec /bin/mv "$@\"""",
    "ln": """
        [ -z "${NO_ROOM:-}" ] || { echo "ln: No space left on device" >&2; exit 1; }
        exec /bin/ln "$@\"""",
    "runuser": 'export AS="$2"; shift 3; exec "$@"',
    "df": 'printf "Avail\\n%s\\n" "${FREE:-99999999999}"',
    "stat": "echo 1",
    "pg_dump": """
        for a; do case "$a" in --file=*) echo a copy > "${a#--file=}" ;; esac; done
        [ -z "${NO_COPY:-}" ]""",
    "pg_restore": """
        echo "$AS: pg_restore $*" >> "$TRIED/asked"
        [ -z "${BAD_COPY:-}" ]""",
    "createdb": """
        [ ! -e "$TRIED/restored" ] || { echo "createdb: it already exists" >&2; exit 1; }
        touch "$TRIED/restored\"""",
    "dropdb": 'rm -f "$TRIED/restored"',
    "psql": """
        case "$*" in
          *RENAME*) [ -z "${IN_USE:-}" ] || exit 1; rm "$TRIED/restored"; echo renamed >> "$TRIED/asked"
                    sleep "${SLOW:-0}" ;;
          *) echo 1000 ;;
        esac""",
}


def heeds_signals():
    """As a terminal starts it: bash traps no signal that whoever started it
    ignores, as a job put in the background does the first of these."""
    for number in (signal.SIGINT, signal.SIGHUP):
        signal.signal(number, signal.SIG_DFL)


class Machine(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = Path(folder.name).resolve()
        self.opt = self.at / "opt"
        (self.opt / "releases").mkdir(parents=True)
        self.copies = self.at / "copies"
        self.copies.mkdir()
        (self.at / "runs").write_text("none\n")
        (self.at / "asked").write_text("")
        stubs = self.at / "bin"
        stubs.mkdir()
        for name, body in STUBS.items():
            (stubs / name).write_text("#!/bin/bash\n" + textwrap.dedent(body).strip() + "\n")
            (stubs / name).chmod(0o755)
        self.env = dict(os.environ, TRIED=str(self.at), PATH=f"{stubs}:{os.environ['PATH']}")
        for name in ("switch.sh", "backup.sh"):
            script = (MACHINE / name).read_text()
            for there, here in (("/opt/pleris", self.opt), ("/run/pleris-switch.lock", self.at / "lock"),
                                ("/var/backups/pleris", self.copies), ("SECONDS + 120", "SECONDS + 3")):
                script = script.replace(there, str(here))
            (self.at / name).write_text(script)

    def start(self, script, *words, **said):
        return subprocess.Popen(["bash", str(self.at / script), *words], cwd=self.at,
                                env=dict(self.env, **said), text=True, preexec_fn=heeds_signals,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def run_script(self, script, *words, **said):
        child = self.start(script, *words, **said)
        words, _ = child.communicate(timeout=60)
        return child.returncode, words

    def release(self, commit, kind="good"):
        """The release of `commit`, packed, whose host does as `kind` says."""
        folder = self.at / f"made-{commit[0]}-{kind}"
        folder.mkdir(exist_ok=True)
        (folder / "commit").write_text(commit + "\n")
        (folder / "kind").write_text(kind + "\n")
        packed = folder.with_suffix(".tar.gz")
        with tarfile.open(packed, "w:gz") as archive:
            archive.add(folder, ".")
        return str(packed)

    def comes_to(self, holds):
        until = time.monotonic() + 30
        while not holds():
            self.assertLess(time.monotonic(), until, "it came to nothing")
            time.sleep(0.05)

    def switched(self, commit, kind="good", **said):
        return self.run_script("switch.sh", self.release(commit, kind), **said)

    def kept(self):
        return sorted(p.name[0] for p in (self.opt / "releases").iterdir())

    def current(self):
        return (self.opt / "current").readlink().name

    def left_over(self):
        return sorted(p.name for p in self.opt.iterdir()
                      if p.name not in ("releases", "current", "served"))


class Switch(Machine):
    def test_the_last_three_that_served_are_kept(self):
        for commit in (A, B, C, D):
            code, said = self.switched(commit)
            self.assertEqual(code, 0, said)
        self.assertEqual((self.kept(), self.current()), (["b", "c", "d"], D))
        code, said = self.run_script("switch.sh", B)
        self.assertEqual((code, self.current()), (0, B), said)
        self.assertEqual(self.switched(E)[0], 0)
        self.assertEqual(self.kept(), ["b", "d", "e"], "c served longest ago")

    def test_releases_that_never_served_push_out_none_that_did(self):
        self.switched(A)
        self.switched(B)
        for commit in (C, D):
            code, said = self.switched(commit, "ends")
            self.assertEqual(code, 1, said)
            self.assertIn("why it ended", said)
            self.assertIn(f"{B} is back", said)
        self.assertEqual((self.kept(), self.current()), (["a", "b"], B))
        self.assertEqual(self.switched(E)[0], 0)
        self.assertEqual(self.run_script("switch.sh", A)[0], 0, "the way back")

    def test_with_no_room_nothing_changes_and_nothing_is_said_to_serve(self):
        self.switched(A)
        (self.at / "asked").write_text("")
        code, said = self.switched(B, NO_ROOM="yes")
        self.assertEqual((code, self.current()), (1, A), said)
        self.assertNotIn("serves", said)
        self.assertNotIn("restart", (self.at / "asked").read_text())

    def test_a_link_that_cannot_be_moved_is_not_a_release_that_serves(self):
        self.switched(A)
        code, said = self.switched(B, NO_MOVE_OF=str(self.opt / "current.new"))
        self.assertEqual((code, self.current()), (1, A), said)
        self.assertNotIn(f"{B} serves", said)
        self.assertEqual((self.at / "runs").read_text(), "good\n")

    def test_a_current_that_is_a_folder_is_refused(self):
        (self.opt / "current").mkdir()
        code, said = self.switched(A)
        self.assertEqual(code, 1, said)
        self.assertIn("is no link", said)

    def test_one_that_is_stopped_midway_puts_back_what_served(self):
        self.switched(A)
        for number, commit in ((signal.SIGHUP, B), (signal.SIGINT, C), (signal.SIGTERM, D)):
            with self.subTest(number):
                child = self.start("switch.sh", self.release(commit, "mute"))
                self.comes_to(lambda: (self.at / "runs").read_text() == "mute\n")
                child.send_signal(number)
                said, _ = child.communicate(timeout=60)
                self.assertEqual(child.returncode, 128 + number, said)
                self.assertEqual((self.current(), self.kept()), (A, ["a"]), said)
                self.assertEqual((self.at / "runs").read_text(), "good\n")
                self.assertEqual(self.left_over(), [])

    def test_one_that_was_killed_is_not_taken_for_one_that_served(self):
        self.switched(A)
        child = self.start("switch.sh", self.release(B, "mute"))
        self.comes_to(lambda: (self.at / "runs").read_text() == "mute\n")
        child.kill()
        child.communicate(timeout=60)
        self.assertEqual(self.current(), B, "nothing could put it back")
        (self.opt / "releases/.new.left").mkdir()
        code, said = self.switched(C, "ends")
        self.assertEqual((code, self.current()), (1, A), said)
        self.assertEqual(self.switched(D)[0], 0)
        self.assertEqual((self.kept(), self.left_over()), (["a", "d"], []))

    def test_a_first_release_that_does_not_serve_leaves_none(self):
        code, said = self.switched(A, "ends")
        self.assertEqual(code, 1, said)
        self.assertIn("there is none before it", said)
        self.assertFalse((self.opt / "current").is_symlink())
        self.assertEqual((self.at / "runs").read_text(), "none\n")

    def test_another_release_of_a_commit_is_refused(self):
        self.switched(A)
        code, said = self.switched(A, "ends")
        self.assertEqual((code, self.current()), (1, A), said)
        self.assertIn("another release of", said)

    def test_two_at_once_are_refused(self):
        code, said = self.switched(A, BUSY="yes")
        self.assertEqual(code, 1, said)
        self.assertIn("another is under way", said)

    def test_one_that_never_says_it_serves_is_not_waited_for_for_ever(self):
        self.switched(A)
        code, said = self.switched(B, "mute")
        self.assertEqual((code, self.current(), self.kept()), (1, A, ["a"]), said)

    def test_what_runs_and_serves_is_a_way_back_though_that_was_not_written(self):
        gone = "f" * 40
        # The machine went off as the first was tried; or the record is lost,
        # has a line that is empty, or names one that is gone.
        for record in ("", None, "\n", f"{A}\n\n", f"{gone}\n", f"{A}\n{gone}\n"):
            with self.subTest(record):
                self.switched(A)
                served = self.opt / "served"
                served.unlink() if record is None else served.write_text(record)
                code, said = self.switched(B, "ends")
                self.assertEqual((code, self.current(), self.kept()), (1, A, ["a"]), said)
                self.assertIn(f"{A} is back", said)
                self.assertEqual((self.at / "runs").read_text(), "good\n")

    def test_the_way_back_is_the_last_that_is_still_here(self):
        for commit in (A, B):
            self.switched(commit)
        # Neither runs, and the later of the two is gone.
        (self.at / "runs").write_text("none\n")
        shutil.rmtree(self.opt / "releases" / B)
        code, said = self.switched(C, "ends")
        self.assertEqual((code, self.current()), (1, A), said)

    def test_one_that_was_never_tried_is_not_kept(self):
        self.switched(A)
        for commit in (B, C):
            self.assertEqual(self.switched(commit, NO_ROOM="yes")[0], 1)
        self.assertEqual((self.kept(), self.left_over()), (["a"], []))

    def test_it_says_first_that_a_machine_is_set_up_otherwise(self):
        code, said = self.switched(A, "ends")
        self.assertEqual(code, 1, said)
        self.assertLess(said.index("run its machine/setup.sh"), said.index("does not serve"))


class Backup(Machine):
    def names(self):
        return sorted(p.name for p in self.copies.iterdir() if p.name != ".lock")

    def test_fourteen_are_kept(self):
        for day in range(1, 21):
            old = self.copies / f"pleris-202601{day:02}T032000Z.dump"
            old.write_text("a copy")
            os.utime(old, (day, day))
        code, said = self.run_script("backup.sh")
        self.assertEqual(code, 0, said)
        kept = self.names()
        self.assertEqual(len(kept), 14)
        self.assertEqual(kept[0], "pleris-20260108T032000Z.dump")

    def test_one_that_fails_leaves_nothing_and_takes_nothing(self):
        for day in range(1, 21):
            (self.copies / f"pleris-202601{day:02}T032000Z.dump").write_text("a copy")
        before = self.names()
        for why in ("NO_COPY", "BAD_COPY"):
            with self.subTest(why):
                code, said = self.run_script("backup.sh", **{why: "yes"})
                self.assertNotEqual(code, 0, said)
                self.assertEqual(self.names(), before)

    def test_what_one_that_was_cut_off_left_is_cleared(self):
        (self.copies / "pleris-20260101T032000Z.dump.part").write_text("half")
        code, said = self.run_script("backup.sh")
        self.assertEqual(code, 0, said)
        self.assertEqual([n for n in self.names() if n.endswith(".part")], [])

    def test_a_disk_with_little_room_is_left_to_the_database(self):
        code, said = self.run_script("backup.sh", FREE=str(1 << 30))
        self.assertEqual((code, self.names()), (1, []), said)
        self.assertIn("no copy is made", said)

    def test_root_is_told_how_one_is_made(self):
        code, said = self.run_script("backup.sh", AS="root")
        self.assertEqual((code, self.names()), (1, []), said)
        self.assertIn("systemctl start pleris-backup", said)
        self.assertFalse((self.copies / ".lock").exists())

    def test_one_that_cannot_be_put_back_changes_nothing_and_can_be_tried_again(self):
        copy = self.copies / "a.dump"
        copy.write_text("a copy")
        for why in ("BAD_COPY", "IN_USE"):
            with self.subTest(why):
                code, said = self.run_script("backup.sh", "--restore", str(copy), **{why: "yes"})
                self.assertNotEqual(code, 0, said)
                self.assertIn("nothing has changed", said)
                self.assertFalse((self.at / "restored").exists())
        (self.at / "restored").write_text("what one that was cut off left")
        code, said = self.run_script("backup.sh", "--restore", str(copy))
        self.assertEqual(code, 0, said)
        self.assertIn("put back; what was there is the database pleris_until_", said)

    def test_one_is_put_back_as_the_programs_own_user(self):
        copy = self.copies / "a.dump"
        copy.write_text("a copy")
        code, said = self.run_script("backup.sh", "--restore", str(copy))
        self.assertEqual(code, 0, said)
        asked = [line for line in (self.at / "asked").read_text().splitlines() if "pg_restore" in line]
        self.assertEqual(len(asked), 1, asked)
        self.assertTrue(asked[0].startswith("pleris: "), asked)
        self.assertIn("--no-owner", asked[0])

    def test_none_is_put_back_under_a_program_that_runs_or_is_being_started(self):
        copy = self.copies / "a.dump"
        copy.write_text("a copy")
        code, said = self.run_script("backup.sh", "--restore", str(copy), BUSY="yes")
        self.assertEqual(code, 1, said)
        # The second of them ends each time it is started, and is started again.
        for runs in ("good", "ends"):
            (self.at / "runs").write_text(f"{runs}\n")
            code, said = self.run_script("backup.sh", "--restore", str(copy))
            self.assertEqual(code, 1, said)
            self.assertIn("systemctl stop pleris", said)
        self.assertNotIn("renamed", (self.at / "asked").read_text())

    def test_none_is_put_back_where_there_is_no_room_for_it(self):
        copy = self.copies / "a.dump"
        copy.write_text("a copy")
        code, said = self.run_script("backup.sh", "--restore", str(copy), FREE=str(1 << 30))
        self.assertEqual(code, 1, said)
        self.assertIn("nothing has changed", said)
        self.assertNotIn("pg_restore", (self.at / "asked").read_text())

    def test_one_that_is_stopped_as_it_is_put_in_place_says_that_it_is(self):
        copy = self.copies / "a.dump"
        copy.write_text("a copy")
        child = self.start("backup.sh", "--restore", str(copy), SLOW="1")
        self.comes_to(lambda: "renamed" in (self.at / "asked").read_text())
        child.send_signal(signal.SIGTERM)
        said, _ = child.communicate(timeout=60)
        self.assertEqual(child.returncode, 0, said)
        self.assertNotIn("nothing has changed", said)
        self.assertIn("put back; what was there is the database pleris_until_", said)


class Setup(Machine):
    """Which databases a machine is set up with (ADR-0460). It ends where it would
    install something: `apt-get` does not."""

    HERE = "postgresql://u:hidden@localhost/x"

    def setUp(self):
        super().setUp()
        self.etc = self.at / "etc"
        self.etc.mkdir()
        (self.at / "os-release").write_text('ID=ubuntu\nVERSION_ID="26.04"\n')
        script = (MACHINE / "setup.sh").read_text()
        for there, here in (("/etc/pleris/", f"{self.etc}/"), ("/etc/os-release", self.at / "os-release")):
            script = script.replace(there, str(here))
        (self.at / "setup.sh").write_text(script)

    def installs(self):
        return [line for line in (self.at / "asked").read_text().splitlines() if "install" in line]

    def test_an_adapter_written_by_hand_is_not_set_up(self):
        for name in ("PW_STORE_DATABASE_URL", "PW_FEED_DATABASE_URL"):
            with self.subTest(name):
                code, said = self.run_script("setup.sh", "a.example", "--database", name)
                self.assertEqual(code, 2, said)
                self.assertIn(f"{name} is for development", said)
                self.assertIn("use PW_TABLES_DATABASE_URL", said)
                self.assertEqual((self.at / "asked").read_text(), "")

    def test_nor_where_the_machines_settings_name_one(self):
        for name in ("PW_STORE_DATABASE_URL", "PW_FEED_DATABASE_URL"):
            for file in ("settings.env", "secrets.env"):
                with self.subTest(name, file=file):
                    (self.etc / file).write_text(f"PORT=8080\n{name}={self.HERE}\n")
                    code, said = self.run_script("setup.sh", "a.example")
                    (self.etc / file).unlink()
                    self.assertEqual(code, 1, said)
                    self.assertIn(f"{name} is for development", said)
                    self.assertIn("use PW_TABLES_DATABASE_URL", said)
                    self.assertNotIn("hidden", said)
                    self.assertEqual((self.at / "asked").read_text(), "")

    def test_the_database_of_a_programs_tables_is(self):
        """Named as it is run, or in the settings of a machine set up before."""
        self.run_script("setup.sh", "a.example", "--database", "PW_TABLES_DATABASE_URL")
        (self.etc / "settings.env").write_text(f"PW_TABLES_DATABASE_URL={self.HERE}\n")
        self.run_script("setup.sh", "a.example")
        # One said to be empty is not said, to a host.
        (self.etc / "settings.env").write_text("PW_STORE_DATABASE_URL=\n")
        self.run_script("setup.sh", "a.example")
        installs = self.installs()
        self.assertEqual(["postgresql-18" in line for line in installs], [True, True, False], installs)


class Proxy(unittest.TestCase):
    """`deploy/machine/nginx.conf`'s limits (ADR-0460), as it says them. That nginx
    holds to them, `deploy/try-machine.sh` tries."""

    FILES = r"~ ^/(pw-handlers$|(bundle|computed|handler|speculation)/|[^/]+\.(mjs|js|wasm|css|woff2?)$)"

    def setUp(self):
        self.said = re.sub(r"(?m)^\s*#.*$", "", (MACHINE / "nginx.conf").read_text())

    def reader(self, header, remote="203.0.113.1"):
        """Who `$pleris_reader` is, as nginx's `map` works it out."""
        body = re.search(r"map \$http_cf_connecting_ip \$pleris_reader \{\n(.*?)\n\}", self.said, re.S)[1]
        rows = [line.strip().rstrip(";").rsplit(" ", 1) for line in body.splitlines()]
        value = {"$remote_addr": remote, "$http_cf_connecting_ip": header}
        for key, answer in rows:
            if key.strip('"') == header:
                return value[answer]
        for key, answer in rows:
            if key.startswith('"~*'):
                found = re.search(key[3:-1].replace("?<", "?P<"), header, re.I)
                if found:
                    return found[answer[1:]]
        return value[dict(rows)["default"]]

    def locations(self):
        return dict(re.findall(r"location ([^{]+) \{\n(.*?)\n    \}", self.said, re.S))

    def test_each_address_is_a_reader(self):
        self.assertEqual(self.reader("198.51.100.7"), "198.51.100.7")
        self.assertNotEqual(self.reader("198.51.100.7"), self.reader("198.51.100.8"))
        self.assertEqual(self.reader("::1"), "::1")

    def test_one_that_says_no_address_is_counted_all_the_same(self):
        self.assertEqual(self.reader(""), "203.0.113.1")

    def test_an_ipv6_network_is_one_reader(self):
        for one, same, other in (
            ("2001:db8:1:2::1", "2001:DB8:1:2:a:b:c:d".lower(), "2001:db8:1:3::1"),
            ("2001:db8::1", "2001:db8::a:b:c:d", "2001:db9::1"),
            ("2001:db8:1::5", "2001:db8:1::a:b:c", "2001:db8:2::5"),
        ):
            self.assertEqual(self.reader(one), self.reader(same))
            self.assertNotEqual(self.reader(one), self.reader(other))

    def test_whatever_is_passed_on_is_limited(self):
        zones = dict(re.findall(r"limit_(?:conn|req)_zone (\S+) zone=(\w+):", self.said))
        self.assertEqual(list(zones), ["$pleris_reader", "$pleris_sender"])
        locations = self.locations()
        self.assertEqual(list(locations), ["/", "/stream", "/command/", self.FILES, "/uploads/", "~ ^/sign-(in|up)(/|$)"])
        for where, body in locations.items():
            self.assertIn("proxy_pass http://127.0.0.1:8080;", body)
            open_at_once = "pleris_loading 256" if where == self.FILES else "pleris_open 512"
            self.assertIn(f"limit_conn {open_at_once};", body, where)
            self.assertRegex(body, r"limit_req zone=\w+ burst=\d+ nodelay;", where)
        self.assertIn("limit_conn pleris_streams 256;", locations["/stream"])
        self.assertEqual(self.said.count("proxy_pass"), len(locations))
        asked = [re.search(r"limit_req zone=(\w+)", body)[1] for where, body in locations.items() if where != "/uploads/"]
        self.assertEqual(len(set(asked)), len(asked), "each has a count of its own")

    def test_a_request_is_whole_before_the_host_has_it(self):
        """But for an upload, which the host reads at a pace of its own."""
        whole = ["proxy_request_buffering on;", "client_max_body_size 64k;", "client_body_buffer_size 64k;"]
        as_it_comes = ["proxy_request_buffering off;", "client_max_body_size 0;"]
        about_bodies = r"(?:proxy_request_buffering|client_max_body_size|client_body_buffer_size) \w+;"
        locations = self.locations()
        for where, body in locations.items():
            self.assertEqual(re.findall(about_bodies, body), as_it_comes if where == "/uploads/" else [], where)
        self.assertEqual(sorted(re.findall(about_bodies, self.said)), sorted(whole + as_it_comes))
        host = (MACHINE.parent.parent / "spikes/own-renderer/server/src/main.rs").read_text()
        self.assertIn("const MAX_BODY: usize = 64 * 1024;", host)

    def test_one_address_holds_well_under_what_the_host_takes(self):
        """Whatever it asks for: each request is in one of these."""
        host = (MACHINE.parent.parent / "spikes/own-renderer/server/src/connections.rs").read_text()
        takes = int(re.search(r"const AT_MOST: usize = (\d+);", host)[1])
        self.assertEqual(sorted(set(re.findall(r"limit_conn (pleris_(?:open|loading) \d+);", self.said))),
                         ["pleris_loading 256", "pleris_open 512"])
        self.assertLessEqual(256 + 512, takes * 3 // 8)

    def test_one_address_sends_a_quarter_of_the_uploads(self):
        """And those it looks at are not counted as sent."""
        self.assertIn("limit_conn pleris_sending 16;", self.locations()["/uploads/"])
        self.assertRegex(self.said, r'map \$request_method \$pleris_sender \{\s+POST \$pleris_reader;\s+default "";\s+\}')

    def test_what_a_page_runs_has_a_share_of_its_own(self):
        """And nothing that a reader's words or a program's pages are asked at."""
        is_file = re.compile(self.FILES.removeprefix("~ "))
        for path in ("/pw-runtime.mjs", "/pw-runtime-device.mjs", "/pw-handlers", "/app.css", "/notes.wasm",
                     "/bundle/a.app.Home.mjs", "/computed/a.app.Home~ui.mjs", "/handler/0123456789abcdef.mjs",
                     "/speculation/a.app.Home.mjs"):
            self.assertTrue(is_file.search(path), path)
        for path in ("/", "/pw-read", "/pw-handlers/a", "/stream", "/command/a.mjs", "/word/a.css", "/a.png", "/a.css/b",
                     "/uploads/a.css", "/sign-in", "/bundle", "/note/1"):
            self.assertFalse(is_file.search(path), path)

    def test_a_class_behind_one_address_is_let_in(self):
        """Two hundred readers who load a page and its files, open its stream, press
        and send an image at once, and a hundred who sign in."""
        bursts = [int(n) for n in re.findall(r"burst=(\d+)", self.said)]
        come = (200 * 5, 200, 200, 200 * 25, 200 * 5, 100 * 2)
        self.assertEqual(len(bursts), len(come))
        for burst, comes in zip(bursts, come):
            self.assertGreaterEqual(burst, comes)


if __name__ == "__main__":
    unittest.main()
