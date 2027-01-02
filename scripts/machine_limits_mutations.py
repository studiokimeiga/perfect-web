#!/usr/bin/env python3
"""ADR-0460: what one reader may ask of the proxy in front of a host, as whom a
copy of its database is put back, and which database a machine is set up with.

Each control undoes one limit of `deploy/machine/nginx.conf`, or who it is held
to, the user of `backup.sh`'s restore, or a refusal of `setup.sh`'s, and
`scripts/tests/test_machine_scripts.py` must then fail at an assertion of its own. That nginx holds to what the file says, only
`deploy/try-machine.sh` shows, on a machine of GitHub's.

The unmutated baseline must pass, and the file is restored and checked by digest
after each. Run from the repository root.
"""
import hashlib
from pathlib import Path
import re
import subprocess
import sys

import mutation_source

ROOT = Path(__file__).resolve().parent.parent
NGINX = ROOT / "deploy/machine/nginx.conf"
BACKUP = ROOT / "deploy/machine/backup.sh"
SETUP = ROOT / "deploy/machine/setup.sh"
TESTS = [sys.executable, "-m", "unittest", "test_machine_scripts.Proxy", "test_machine_scripts.Setup",
         "test_machine_scripts.Backup.test_one_is_put_back_as_the_programs_own_user"]
HOW_MANY = 13

# (what, file, anchor, replacement)
MUTANTS = [
    ("one that says no address is not counted", NGINX,
     '    "" $remote_addr;\n', ""),
    ("each address of an IPv6 network is a reader", NGINX,
     '    "~*^(?<pleris_whole>([0-9a-f]{1,4}:){4})" $pleris_whole;\n', ""),
    ("each address of one written short is a reader", NGINX,
     '    "~*^(?<pleris_short>([0-9a-f]{1,4}:){1,3}):" $pleris_short;\n', ""),
    ("networks that begin alike are one reader", NGINX,
     '"~*^(?<pleris_whole>([0-9a-f]{1,4}:){4})"', '"~*^(?<pleris_whole>([0-9a-f]{1,4}:){3})"'),
    ("everyone is one reader", NGINX,
     "    default $http_cf_connecting_ip;\n", "    default $remote_addr;\n"),
    ("a limit is held to Cloudflare's machine", NGINX,
     "limit_req_zone $pleris_reader zone=pleris_pressed:10m",
     "limit_req_zone $remote_addr zone=pleris_pressed:10m"),
    ("one reader opens any number of streams", NGINX,
     "        limit_conn pleris_streams 256;\n", ""),
    ("one reader presses as often as it likes", NGINX,
     "        limit_req zone=pleris_pressed burst=500 nodelay;\n", ""),
    ("one reader signs in as often as it likes", NGINX,
     "        limit_req zone=pleris_signed burst=200 nodelay;\n", ""),
    ("a class cannot sign in at once", NGINX,
     "zone=pleris_signed burst=200", "zone=pleris_signed burst=20"),
    ("a class cannot open a page at once", NGINX,
     "zone=pleris_loaded burst=5000", "zone=pleris_loaded burst=1000"),
    ("what a page runs is counted with its pages", NGINX,
     "limit_req zone=pleris_loaded burst=5000 nodelay;", "limit_req zone=pleris_asked burst=5000 nodelay;"),
    ("a page of the program's is taken for a file", NGINX,
     r"|[^/]+\.(mjs|js|wasm|css|woff2?)$) {", r"|.+\.(mjs|js|wasm|css|woff2?)$) {"),
    ("what was compiled for a page is counted with its pages", NGINX,
     "(bundle|computed|handler|speculation)/", "(bundle|computed|speculation)/"),
    ("one reader sends any number of files", NGINX,
     "        limit_conn pleris_sending 16;\n", ""),
    ("a request is passed on before its body is here", NGINX,
     "    proxy_request_buffering on;\n", "    proxy_request_buffering off;\n"),
    ("a body may be of any size", NGINX,
     "    client_max_body_size 64k;\n", "    client_max_body_size 0;\n"),
    ("an upload is kept here until all of it came", NGINX,
     "        proxy_request_buffering off;\n", ""),
    ("one address asks for as many files at once as it did", NGINX,
     "limit_conn pleris_loading 256;", "limit_conn pleris_loading 1024;"),
    ("whoever looks at an image is counted as sending one", NGINX,
     '    default "";\n', "    default $pleris_reader;\n"),
    ("a copy is put back as the database's own user", BACKUP,
     "runuser -u pleris -- pg_restore", "runuser -u postgres -- pg_restore"),
    ("an adapter written by hand is set up", SETUP,
     '    "--database PW_STORE_DATABASE_URL") by_hand PW_STORE_DATABASE_URL; exit 2 ;;\n',
     '    "--database PW_STORE_DATABASE_URL") DATABASES+=("$2"); shift 2 ;;\n'),
    ("one that the settings name is left there", SETUP,
     "for name in PW_STORE_DATABASE_URL PW_FEED_DATABASE_URL; do", "for name in PW_STORE_DATABASE_URL; do"),
    ("one that the secrets name is left there", SETUP,
     '"^$name=." "$SETTINGS" "$SECRETS"', '"^$name=." "$SETTINGS"'),
    ("the address that the settings name is said", SETUP,
     '    by_hand "$name"\n', '    by_hand "$(grep -hs "^$name=." "$SETTINGS" "$SECRETS")"\n'),
    ("a machine set up before forgets its database", SETUP,
     '; then DATABASES+=(PW_TABLES_DATABASE_URL); fi', '; then :; fi'),
]


def run_tests():
    """How many failed at an assertion, or None where the run says nothing."""
    child = subprocess.run(TESTS, cwd=ROOT / "scripts/tests", capture_output=True, text=True,
                           timeout=300)
    said = child.stderr
    ran = re.search(r"^Ran (\d+) tests? in", said, re.M)
    failed = re.search(r"^FAILED \((.*)\)$", said, re.M)
    if not ran or int(ran[1]) != HOW_MANY or "errors=" in (failed[1] if failed else ""):
        print(said)
        return None
    return len(re.findall(r"^FAIL: ", said, re.M))


def digest():
    return hashlib.sha256(NGINX.read_bytes() + BACKUP.read_bytes() + SETUP.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    before = digest()
    if run_tests() != 0:
        print("FAIL: the unmutated baseline is not green; no control can mean anything")
        mutation_baseline.explain()
        return 1
    print(f"baseline: {HOW_MANY} passed")
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1 or anchor == replacement:
            print(f"INVALID anchor: {what}")
            return 1
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            failed = run_tests()
        if digest() != before or not failed:
            print(f"{what}: INVALID OR SURVIVED")
            return 1
        print(f"{what}: KILLED ({failed} of {HOW_MANY} tests fail)")
    print(f"{len(MUTANTS)} of {len(MUTANTS)} mutants killed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
