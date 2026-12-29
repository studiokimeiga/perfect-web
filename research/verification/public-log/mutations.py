#!/usr/bin/env python3
"""Require the unmodified checker and then three precisely identified leaks.

Mutate only a disposable archive of committed HEAD. A failed build, skipped
test, unrelated diagnostic, or missing anchor cannot satisfy a control.
"""
from pathlib import Path
import os
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
CHECK = Path("compiler/pw-core/src/check.rs")
LABELS = Path("compiler/pw-core/src/labels.rs")
MUTATIONS = [
    (
        "explicit-flow",
        CHECK,
        "            if label.is_public() {\n                continue;\n            }\n            refused = true;\n",
        "            if !label.holds_a_secret() {\n                continue;\n            }\n            refused = true;\n",
        "unexpected acceptance: log.public((left == right))",
    ),
    (
        "conditional-value",
        LABELS,
        "                let l = self.label(body, *then).join(&self.label(body, *cond));\n",
        "                let _ = cond;\n                let l = self.label(body, *then);\n",
        "unexpected acceptance: log.public((if (left == right) { true } else { false }))",
    ),
    (
        "conditional-presence",
        CHECK,
        "        let Some((condition, cause)) = labels.condition(id) else {\n",
        "        let Some((condition, cause)) = labels.condition(id).filter(|_| false) else {\n",
        r"unexpected acceptance: if (left == right) {\nlog.public(true)\n}",
    ),
]


def run(tree, witness=None):
    r = subprocess.run(
        ["cargo", "test", "--locked", "-p", "pw-core", "--test",
         "formal_public_log", "--", "--exact", "public_log_admission_matches_model",
         "--nocapture"],
        cwd=tree, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        env={**os.environ, "CARGO_TERM_COLOR": "never"},
    )
    log = r.stdout
    checked = "checked 119 distinct programs: 60 model accepts, 59 model rejects" in log
    if witness is None:
        ok = r.returncode == 0 and "1 passed; 0 failed" in log and checked
    else:
        ok = (r.returncode == 101 and "0 passed; 1 failed" in log and checked
              and witness in log and "admission mismatch(es)" in log
              and "wrong rejection:" not in log and "unexpected rejection:" not in log)
    if not ok:
        raise SystemExit(f"Expected {witness or 'green baseline'}\n{log}")
    print(log[-4000:], flush=True)


def main():
    rev = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    print(f"Testing committed source {rev}", flush=True)
    with tempfile.TemporaryDirectory(prefix="pw-public-log-") as tmp:
        tree = Path(tmp)
        with tempfile.TemporaryFile() as archive:
            subprocess.run(["git", "archive", rev], cwd=ROOT, stdout=archive, check=True)
            archive.seek(0)
            subprocess.run(["tar", "-xf", "-", "-C", tmp], stdin=archive, check=True)
        run(tree)
        for name, relative, anchor, replacement, witness in MUTATIONS:
            path = tree / relative
            original = path.read_text()
            if original.count(anchor) != 1:
                raise SystemExit(f"{name}: expected exactly one source anchor")
            try:
                path.write_text(original.replace(anchor, replacement, 1))
                run(tree, witness)
                print(f"{name}: confirmed {witness}", flush=True)
            finally:
                path.write_text(original)
        print("All three controls exposed the designated leak", flush=True)


if __name__ == "__main__":
    main()
