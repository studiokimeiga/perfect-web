#!/usr/bin/env bash
# **A machine set up, released to and brought back, for real** (ADR-0447): on
# a throwaway Ubuntu 26.04 machine, which this changes for good. It refuses any
# other: `.github/workflows/machine.yml` runs it on one of GitHub's.
#
#   deploy/try-machine.sh NOTES.tar.gz KIOKUN.tar.gz
#
# The two releases are `deploy/package.sh`'s: of `deploy/try`, a page of notes
# that anyone may leave, and of kiokun.com. Cloudflare's part, which is to show
# its own certificate, is played by one made here.
set -euo pipefail

NOTES="$(realpath "${1:?usage: deploy/try-machine.sh NOTES.tar.gz KIOKUN.tar.gz}")"
KIOKUN="$(realpath "${2:?usage: deploy/try-machine.sh NOTES.tar.gz KIOKUN.tar.gz}")"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ "${GITHUB_ACTIONS:-}" != true ] || [ "${RUNNER_ENVIRONMENT:-}" != github-hosted ]; then
  echo "try-machine.sh: this sets up the machine it runs on: a throwaway one of GitHub's only" >&2
  exit 1
fi

DOMAIN=try.example
WORK="$(mktemp -d)"
cd "$WORK"

step() { printf '\n== %s\n' "$*"; }
ok() { echo "   $*"; }
fail() {
  echo "FAIL: $*"
  sudo journalctl -u pleris -n 40 --no-pager -o cat || true
  exit 1
}
is() { [ "$2" = "$3" ] && ok "$1: $3" || fail "$1: $3, not $2"; }

# As Cloudflare asks: over TLS, to the machine's own address, with a
# certificate.
ADDRESS="$(ip -4 route get 192.0.2.1 | sed -n 's/.* src \([0-9.]*\).*/\1/p')"
ask() {
  local path="$1"
  shift
  curl -s --max-time 20 --resolve "$DOMAIN:443:$ADDRESS" --cacert site.pem \
    --cert front.pem --key front.key "$@" "https://$DOMAIN$path"
}
status() { ask "$1" -o /dev/null -w '%{http_code}' || true; }
# A note left as a page's press leaves one.
leave() {
  ask /command/notes.app.leave -b jar -c jar -o /dev/null -w '%{http_code}' \
    -H 'content-type: application/json' -H "origin: https://$DOMAIN" \
    -H "pw-interaction: $(cat /proc/sys/kernel/random/uuid)" \
    --data "[{\"id\":\"$1\",\"text\":\"$1\"}]"
}
notes() { ask / | sed 's/<!--[^>]*-->//g' | grep -o '<li>[^<]*' | sed 's/<li>//' | sort | tr '\n' ' '; }
# The release in $1, as another commit's, `change`d in its folder.
as_another() {
  local from="$1" commit="$2" change="$3"
  rm -rf other && mkdir other
  tar -xzf "$from" -C other
  echo "$commit" > other/commit
  (cd other && eval "$change")
  tar -C other -czf "$commit.tar.gz" .
  rm -rf other
}

step "a machine set up"
mkdir release && tar -xzf "$NOTES" -C release
sudo release/machine/setup.sh "$DOMAIN" --database PW_TABLES_DATABASE_URL
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 \
  -subj /CN=front -keyout front.key -out front.pem 2> /dev/null
sudo cp front.pem /etc/pleris/tls/front.pem
sudo cat /etc/pleris/tls/site.pem > site.pem
sudo systemctl restart nginx
KEPT="$(sudo sha256sum /etc/pleris/secrets.env /etc/pleris/settings.env /etc/pleris/tls/*)"
sudo release/machine/setup.sh "$DOMAIN" --database PW_TABLES_DATABASE_URL > /dev/null
is "set up again, what it was told and its keys are as they were" "$KEPT" \
  "$(sudo sha256sum /etc/pleris/secrets.env /etc/pleris/settings.env /etc/pleris/tls/*)" > /dev/null
ok "set up again, its keys and settings are as they were"
is "who may read its secrets" "root 600" "$(sudo stat -c '%U %a' /etc/pleris/secrets.env)"

step "a first release"
FIRST="$(cat release/commit)"
sudo pleris-switch "$NOTES"
is "its page" 200 "$(status /)"
HEAD="$(ask / -D - -o /dev/null)"
grep -qi '^strict-transport-security: max-age=31536000' <<< "$HEAD" || fail "no HSTS: $HEAD"
grep -qi '^content-encoding' <<< "$HEAD" && fail "a reader's page is packed: $HEAD"
grep -q '^HTTP/2 200' <<< "$HEAD" || fail "not HTTP/2: $HEAD"
ok "over HTTP/2, with HSTS, as the host wrote it"
RUNTIME="$(ask / | grep -o '/pw-runtime[^"]*' | head -1)"
[ -n "$RUNTIME" ] || fail "its page names no runtime"
ask "$RUNTIME" -D - -o /dev/null -H 'accept-encoding: br' | grep -qi '^content-encoding: br' \
  || fail "the runtime is not packed"
ok "$RUNTIME, packed"
for path in /bench/clock /metrics /dev-idp/authorize /build/contracts.json; do
  is "$path" 404 "$(status "$path")"
done
is "a note left" 202 "$(leave first)"
is "the notes" "first " "$(notes)"

step "who may ask"
curl -s --resolve "$DOMAIN:443:$ADDRESS" --cacert site.pem -o /dev/null -w '%{http_code}' \
  "https://$DOMAIN/" > anyone || true
is "one that is not Cloudflare" 400 "$(cat anyone)"
curl -sk --resolve "other.example:443:$ADDRESS" --cert front.pem --key front.key \
  https://other.example/ -o /dev/null && fail "another name was answered"
ok "another name: no answer"
for port in 80 8080 5432; do
  curl -s --max-time 3 "http://$ADDRESS:$port/" -o /dev/null && fail "port $port answers"
  ok "port $port: no answer"
done

step "a page's stream, as it is said"
# It is told of a note while it is open, not once it has ended.
DOC="$(ask / -b jar -c jar | sed -n 's/.*{"cursor":\([0-9]*\).*/\1/p')"
(ask "/stream?doc=$DOC&since=0&mode=stream&hold=long" -b jar -N > stream.txt || true) &
sleep 2
is "a note left" 202 "$(leave second)"
for _ in $(seq 20); do grep -q second stream.txt && break; sleep 0.5; done
grep -q second stream.txt || fail "it was not told while it was open: $(head -c 400 stream.txt)"
ok "told of it while it was open"
kill %1 2> /dev/null || true
wait

step "a new release"
NEXT=1111111111111111111111111111111111111111
as_another "$NOTES" "$NEXT" true
sudo pleris-switch "$NEXT.tar.gz"
is "what runs" "/opt/pleris/releases/$NEXT" "$(readlink -f /opt/pleris/current)"
is "the notes" "first second " "$(notes)"

step "one that does not start"
BROKEN=2222222222222222222222222222222222222222
as_another "$NOTES" "$BROKEN" 'rm site/delivery.json'
if sudo pleris-switch "$BROKEN.tar.gz" 2> said; then fail "it was put in place"; fi
sed 's/^/   /' said
grep -q 'a production deployment is refused' said || fail "it does not say why"
is "what runs" "/opt/pleris/releases/$NEXT" "$(readlink -f /opt/pleris/current)"
is "the notes" "first second " "$(notes)"

step "the way back"
sudo pleris-switch "$FIRST"
is "what runs" "/opt/pleris/releases/$FIRST" "$(readlink -f /opt/pleris/current)"
is "the notes" "first second " "$(notes)"

step "a host that ends by itself"
sudo systemctl kill -s KILL pleris
for _ in $(seq 40); do [ "$(status /)" = 200 ] && break; sleep 0.5; done
is "its page" 200 "$(status /)"

step "a copy, and what it holds put back"
sudo systemctl start pleris-backup
COPY="$(sudo sh -c 'ls -1t /var/backups/pleris/*.dump' | head -1)"
is "a note left after it" 202 "$(leave third)"
is "the notes" "first second third " "$(notes)"
if sudo pleris-backup --restore "$COPY" 2> /dev/null; then fail "put back under a program that runs"; fi
sudo systemctl stop pleris
sudo pleris-backup --restore "$COPY"
sudo systemctl start pleris
for _ in $(seq 40); do [ "$(status /)" = 200 ] && break; sleep 0.5; done
is "the notes" "first second " "$(notes)"
is "a note left since" 202 "$(leave fourth)"
systemctl is-enabled pleris nginx postgresql pleris-backup.timer | sort -u | tr '\n' ' ' > enabled
is "what starts with the machine" "enabled " "$(cat enabled)"

step "its log"
is "one note's page" 200 "$(status /note/canary-reader)"
sudo journalctl -u pleris --no-pager -o cat > log
grep -q 'GET /note/{id}: 200' log || fail "a request is not logged by its route"
if sudo grep -rq canary-reader /var/log/nginx log; then fail "what a reader asked for is in a log"; fi
KEY="$(sudo sed -n 's/^PW_SESSION_KEYS=//p' /etc/pleris/secrets.env)"
if sudo grep -rqF "$KEY" log /var/log/nginx; then fail "its key is in a log"; fi
ok "each request by its route; no address and no key"

step "what it may do"
systemd-analyze security --no-pager pleris | tail -1
systemd-analyze security --no-pager --threshold=25 pleris > /dev/null || fail "it may do more than it should"

step "kiokun.com's program, on what the smallest machine gives it"
sudo install -d /srv/kiokun/app
sudo cp -R "$ROOT/examples/kiokun/data/han-1char-3" /srv/kiokun/output_dictionary
# The sample's rows, past what is kept in memory: the index is a file.
sudo python3 - "$ROOT/examples/kiokun/data/search-sample.csv" /srv/kiokun/output_search_index.csv <<'PY'
import sys
head, rows = open(sys.argv[1], encoding="utf-8").read().split("\n", 1)
rows *= 5 * (1 << 20) // len(rows.encode()) + 1
open(sys.argv[2], "w", encoding="utf-8").write(head + "\n" + rows)
PY
for file in src/lib/japanese-labels.json src/lib/generated/search-aliases.json static/game_data/component_glosses.json; do
  sudo install -D -m 0644 /dev/stdin "/srv/kiokun/app/$file" <<< '{}'
done
printf 'KIOKUN_DATA=/srv/kiokun/output_dictionary\nKIOKUN_APP=/srv/kiokun/app\nKIOKUN_CACHE=/var/cache/pleris\n' \
  | sudo tee -a /etc/pleris/settings.env > /dev/null
# 75 and 85 parts in a hundred of 2 GiB, as pleris.service gives it there.
sudo systemctl set-property --runtime pleris MemoryHigh=1536M MemoryMax=1740M MemorySwapMax=0
as_another "$KIOKUN" 3333333333333333333333333333333333333333 true
sudo pleris-switch 3333333333333333333333333333333333333333.tar.gz
ENTRY="$(cd "$ROOT/examples/kiokun/data/han-1char-3" && find . -type f | sort | head -1)"
WORD="$(basename "$ENTRY" .json.deflate)"
is "the page of $WORD" 200 "$(status "/word/$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$WORD")")"
is "a search" 200 "$(status '/search?q=hito')"
PEAK=$(($(systemctl show pleris -P MemoryPeak) / 1048576))
ok "$PEAK MiB at most, of the 1536 it may take before it is slowed"
[ "$PEAK" -lt 1536 ] || fail "it takes all it may"

printf '\ntry-machine.sh: OK\n'
