"""`deploy/machine/switch.sh` and `backup.sh` (ADR-0447), run whole in a folder
of their own, with a program for each of the machine's that they call.

What the scripts do on a real machine, `deploy/try-machine.sh` tries on one of
GitHub's. Here is what is hard to bring about there: a disk that is full at a
given step, a terminal that goes away, a copy that fails three nights.
"""
import os
from pathlib import Path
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
    "runuser": 'shift 3; exec "$@"',
    "df": 'printf "Avail\\n%s\\n" "${FREE:-99999999999}"',
    "stat": "echo 1",
    "pg_dump": """
        for a; do case "$a" in --file=*) echo a copy > "${a#--file=}" ;; esac; done
        [ -z "${NO_COPY:-}" ]""",
    "pg_restore": """
        echo "pg_restore $*" >> "$TRIED/asked"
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


if __name__ == "__main__":
    unittest.main()
