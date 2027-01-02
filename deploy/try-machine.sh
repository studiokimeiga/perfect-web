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

step "a machine as Ubuntu ships it"
# GitHub's comes with a PostgreSQL that is not Ubuntu's, and with an nginx.
mapfile -t THEIRS < <(dpkg-query -W -f '${db:Status-Status} ${Package}\n' 'postgresql*' 'nginx*' 'libpq*' 2> /dev/null \
  | sed -n 's/^installed //p')
[ "${#THEIRS[@]}" = 0 ] || sudo DEBIAN_FRONTEND=noninteractive apt-get purge -y -q "${THEIRS[@]}" > /dev/null
sudo sh -c 'rm -rf /etc/nginx /etc/postgresql /var/lib/postgresql; grep -rl postgresql.org /etc/apt/sources.list.d | xargs -r rm -f'
ok "without ${THEIRS[*]:-anything of theirs}"
# Some of GitHub's have a program of GitHub's own at port 443 of a loopback
# address, which is part of how they reach the network and is left alone. The
# proxy asks for the port at every address, so there it is told of the
# machine's own only. No rented machine has one: `setup.sh` is as it is.
HELD="$(ss -Hltn 'sport = :443' | awk '{print $4}' | tr '\n' ' ')"
at_its_own_address() {
  local out="$WORK/its-own-$(basename "$1")"
  rm -rf other && mkdir other
  tar -xzf "$1" -C other
  sed -i "s/listen 443 ssl/listen $ADDRESS:443 ssl/" other/machine/nginx.conf
  [ "$(grep -c "listen $ADDRESS:443 ssl" other/machine/nginx.conf)" = 2 ] || return 1
  tar -C other -czf "$out" .
  rm -rf other
  echo "$out"
}
if [ -n "$HELD" ]; then
  tr ' ' '\n' <<< "${HELD% }" | grep -qv '^127\.' && fail "port 443 is held at $HELD, not at loopback addresses alone"
  NOTES="$(at_its_own_address "$NOTES")"
  KIOKUN="$(at_its_own_address "$KIOKUN")"
  ok "GitHub's own program is at ${HELD% }: the proxy takes $ADDRESS alone"
fi

step "a machine set up"
mkdir release && tar -xzf "$NOTES" -C release
sudo release/machine/setup.sh "$DOMAIN" --database PW_TABLES_DATABASE_URL
# GitHub's machine asks for them by a list of mirrors: each of them Ubuntu's.
MIRRORS=/etc/apt/apt-mirrors.txt
if [ -f "$MIRRORS" ] && grep -oE 'https?://[^/[:space:]]+' "$MIRRORS" | grep -vE '[/.]ubuntu\.com$'; then
  fail "a mirror is not Ubuntu's"
fi
for package in nginx postgresql-18; do
  apt-cache policy "$package" | grep -A1 -F '***' \
    | grep -Eq "(ubuntu\.com/ubuntu/?|mirror\+file:$MIRRORS) [a-z]+(-updates|-security)?/main " \
    || fail "$package is not from Ubuntu's main archive: $(apt-cache policy "$package")"
  ok "$package: $(dpkg-query -W -f '${Version}' "$package"), of Ubuntu's main archive"
done
is "connections its proxy takes" 8192 "$(sudo nginx -T 2> /dev/null | sed -nE 's/^\s*worker_connections ([0-9]+);/\1/p')"
is "files its proxy may open" 32768 \
  "$(sudo sed -nE 's/^Max open files +([0-9]+) .*/\1/p' "/proc/$(pgrep -o -f 'nginx: worker')/limits")"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 \
  -subj /CN=front -keyout front.key -out front.pem 2> /dev/null
sudo cp front.pem /etc/pleris/tls/front.pem
sudo cat /etc/pleris/tls/site.pem > site.pem
sudo systemctl restart nginx
# Root's to list, as what is in its folder of keys is.
kept() { sudo sh -c 'sha256sum /etc/pleris/*.env /etc/pleris/tls/*'; }
# As one that was cut off once left it.
sudo sed -i 's/^PW_SESSION_KEYS=.*/PW_SESSION_KEYS=/' /etc/pleris/secrets.env
sudo release/machine/setup.sh "$DOMAIN" > /dev/null
is "a key that was empty, in characters" 43 "$(sudo sed -n 's/^PW_SESSION_KEYS=//p' /etc/pleris/secrets.env | tr -d '\n' | wc -c)"
KEPT="$(kept)"
sudo release/machine/setup.sh "$DOMAIN" > /dev/null
[ "$(kept)" = "$KEPT" ] || fail "set up again, its keys or its settings are others"
ok "set up again, its keys and settings are as they were"
is "who may read its secrets" "root 600" "$(sudo stat -c '%U %a' /etc/pleris/secrets.env)"

step "a first release"
FIRST="$(cat release/commit)"
sudo pleris-switch "$NOTES"
is "its page" 200 "$(status /)"
# Once there is a host for it to name: one that is not there is a fault too.
SAID="$(sudo systemd-analyze verify --man=no /etc/systemd/system/pleris.service \
  /etc/systemd/system/pleris-backup.service /etc/systemd/system/pleris-backup.timer 2>&1 | grep -i pleris || true)"
[ -z "$SAID" ] || fail "its service says what this systemd does not know: $SAID"
ok "each word of its service is one that this systemd knows"
HEAD="$(ask / -D - -o /dev/null)"
grep -qi '^strict-transport-security: max-age=31536000' <<< "$HEAD" || fail "no HSTS: $HEAD"
grep -qi '^content-encoding' <<< "$HEAD" && fail "a reader's page is packed: $HEAD"
grep -q '^HTTP/2 200' <<< "$HEAD" || fail "not HTTP/2: $HEAD"
ok "over HTTP/2, with HSTS, as the host wrote it"
RUNTIME="$(ask / | grep -o '/pw-runtime[^"]*' | sort -u | sed -n 1p || true)"
[ -n "$RUNTIME" ] || fail "its page names no runtime"
HEAD="$(ask "$RUNTIME" -D - -o /dev/null -H 'accept-encoding: br')"
grep -qi '^content-encoding: br' <<< "$HEAD" || fail "the runtime is not packed: $HEAD"
ok "$RUNTIME, packed"
for path in /bench/clock /metrics /dev-idp/authorize /build/contracts.json; do
  is "$path" 404 "$(status "$path")"
done
is "a note left" 202 "$(leave first)"
is "the notes" "first " "$(notes)"

step "what its operator alone may ask for"
is "a note to take down" 202 "$(leave wrong)"
is "the notes" "first wrong " "$(notes)"
is "asked for by a press" 404 "$(ask /command/notes.app.strike -b jar -c jar -o /dev/null -w '%{http_code}' \
  -H 'content-type: application/json' -H "origin: https://$DOMAIN" \
  -H "pw-interaction: $(cat /proc/sys/kernel/random/uuid)" --data '["wrong"]')"
came() { local how=0; "$@" > /dev/null 2>&1 || how=$?; echo "$how"; }
is "asked for by another of the machine's users" 2 "$(came /opt/pleris/current/pleris-operate notes.app.strike '"wrong"')"
is "the notes" "first wrong " "$(notes)"
is "asked for by root" 0 "$(came sudo pleris-operate --name strike-1 notes.app.strike '"wrong"')"
is "the notes" "first " "$(notes)"
is "asked again under its name" 0 "$(came sudo pleris-operate --name strike-1 notes.app.strike '"wrong"')"
is "asked for as another" 1 "$(came sudo pleris-operate notes.app.strike '"wrong"')"
is "who may enter where it asks" "pleris 700" "$(sudo stat -c '%U %a' /run/pleris)"

step "moved to another name, and back"
runs_as() {
  sudo cat "/proc/$(systemctl show pleris -P MainPID)/environ" | tr '\0' '\n' | sed -n 's/^PW_ORIGIN=//p'
}
# Its proxy does not start at first, as with a certificate that is not whole.
echo nonsense | sudo tee /etc/nginx/conf.d/zz.conf > /dev/null
if sudo /opt/pleris/machine/setup.sh moved.example > /dev/null 2>&1; then fail "it is ready, and its proxy is not"; fi
sudo rm /etc/nginx/conf.d/zz.conf
sudo /opt/pleris/machine/setup.sh moved.example > /dev/null 2>&1
is "the name it runs under, once that is put right" https://moved.example "$(runs_as)"
sudo /opt/pleris/machine/setup.sh "$DOMAIN" > /dev/null
is "the name it runs under" "https://$DOMAIN" "$(runs_as)"
[ "$(kept)" = "$KEPT" ] || fail "under its own name again, its keys or its settings are others"
for _ in $(seq 40); do [ "$(status /)" = 200 ] && break; sleep 0.5; done
is "the notes" "first " "$(notes)"

step "who may ask"
curl -s --resolve "$DOMAIN:443:$ADDRESS" --cacert site.pem -o /dev/null -w '%{http_code}' \
  "https://$DOMAIN/" > anyone || true
is "one that is not Cloudflare" 400 "$(cat anyone)"
curl -sk --resolve "other.example:443:$ADDRESS" --cert front.pem --key front.key \
  https://other.example/ -o /dev/null && fail "another name was answered"
ok "another name: no answer"
curl -sk --resolve "$DOMAIN:443:$ADDRESS" -H 'Host: other.example' "https://$DOMAIN/" \
  -o /dev/null -w '%{http_code}' > anyone || true
# Misdirected (RFC 9110 §15.5.20): nginx's own answer, and not the program's.
is "another name, once it is let in by its own" 421 "$(cat anyone)"
# Another machine, as far as its firewall can tell: what a machine asks of
# itself, no firewall stops.
sudo ip netns add other
sudo ip link add to-other type veth peer name eth0 netns other
sudo ip addr add 10.99.0.1/24 dev to-other
sudo ip link set to-other up
sudo ip -n other addr add 10.99.0.2/24 dev eth0
sudo ip -n other link set eth0 up
sudo ip -n other route add default via 10.99.0.1
reached() { timeout 3 bash -c "exec 3<> /dev/tcp/$ADDRESS/$1" 2> /dev/null; }
reached_from_afar() { sudo ip netns exec other timeout 3 bash -c "exec 3<> /dev/tcp/$ADDRESS/$1" 2> /dev/null; }
python3 -m http.server 9999 --bind 0.0.0.0 > /dev/null 2>&1 &
OPEN=$!
for _ in $(seq 20); do reached 9999 && break; sleep 0.5; done
reached 9999 || fail "nothing listens at the port that shows the firewall"
reached_from_afar 443 || fail "port 443 is not reached from another machine"
ok "port 443: open to other machines"
reached_from_afar 9999 && fail "a port that a program opened is open to other machines"
ok "a port that a program opened: closed to them"
kill "$OPEN"
for port in 80 8080 5432; do
  reached "$port" && fail "port $port listens on the machine's own address"
  reached_from_afar "$port" && fail "port $port is reached from another machine"
  ok "port $port: no one listens there"
done

step "how much one may ask"
# Of one address, as Cloudflare says it: each of $2 requests for $3, and how many
# were refused.
refused_of() {
  local from="$1" times="$2" path="$3"
  ask "$path?[1-$times]" -H "CF-Connecting-IP: $from" -o /dev/null -w '%{http_code}\n' | grep -c '^429$' || true
}
[ "$(refused_of 198.51.100.7 400 /sign-in)" -ge 50 ] || fail "one address signs in as often as it likes"
ok "one address, signing in 400 times at once: refused"
is "refused of another's twenty" 0 "$(refused_of 198.51.100.8 20 /sign-in)"
is "refused of its own twenty pages" 0 "$(refused_of 198.51.100.7 20 /)"
[ "$(refused_of 2001:db8:1:2::1 400 /sign-in)" -ge 50 ] || fail "one IPv6 address signs in as often as it likes"
[ "$(refused_of 2001:db8:1:2:a:b:c:d 20 /sign-in)" -ge 1 ] || fail "another address of its network is another reader"
ok "one IPv6 network, by two of its addresses: refused"
is "refused of another network's twenty" 0 "$(refused_of 2001:db8:1:3::1 20 /sign-in)"
is "refused of a hundred readers of one address, a page and two to sign in each" 0 \
  "$(($(refused_of 198.51.100.9 100 /) + $(refused_of 198.51.100.9 200 /sign-in)))"
# What a browser asks for as it opens the page: each file that the page names, at
# the version it names it at.
ask / > page.html
grep -oE '"/(pw-handlers|(bundle|computed|handler|speculation)/[^"/]+|[^"/]+\.(mjs|js|wasm|css|woff2?))(\?b=[0-9a-f]+)?"' page.html \
  | tr -d '"' | sort -u > files.txt
grep -q '^/pw-runtime' files.txt || fail "its page names no runtime: $(cat files.txt)"
while read -r file; do
  is "of the page's own, $file" 200 "$(ask "$file" -H 'CF-Connecting-IP: 198.51.100.10' -o /dev/null -w '%{http_code}')"
done < files.txt
# A class of two hundred opens it at once: each file as many times, some at the
# same moment.
{ for _ in $(seq 200); do sed "s|.*|url = \"https://$DOMAIN&\"\noutput = \"/dev/null\"|" files.txt; done; } > class.txt
CLASS="$(curl -s --max-time 60 --parallel --parallel-max 100 --resolve "$DOMAIN:443:$ADDRESS" --cacert site.pem \
  --cert front.pem --key front.key -H 'CF-Connecting-IP: 198.51.100.11' -w '%{http_code}\n' -K class.txt | sort | uniq -c | xargs || true)"
is "of a class that opens the page at once, each of its files" "$((200 * $(wc -l < files.txt))) 200" "$CLASS"

step "what one address may hold of the host"
# How many requests of the proxy's the host has in hand: also those whose sender
# has gone, where the proxy has closed its side and the host has not yet.
in_hand() { ss -Htn state established state close-wait "( sport = :8080 )" | wc -l; }
# The most of them in $1 seconds, looked at four times a second.
most_in_hand() {
  local most=0 now
  for _ in $(seq $(($1 * 4))); do
    now="$(in_hand)"
    [ "$now" -le "$most" ] || most="$now"
    sleep 0.25
  done
  echo "$most"
}
# Each says it has a body, and sends none of it: two hundred at once, for the
# file each page needs, for a page, and as a press.
for asks in "GET $RUNTIME?" "GET /?" "POST /command/notes.app.leave?"; do
  ask "${asks#* }[1-200]" --http1.1 --parallel --parallel-max 200 --max-time 6 -X "${asks%% *}" \
    -H 'CF-Connecting-IP: 198.51.100.12' -H 'content-length: 100' -o /dev/null > /dev/null 2>&1 &
  UNSENT=$!
  MOST="$(most_in_hand 4)"
  [ "$MOST" -le 20 ] || fail "${asks% *}: the host waits for $MOST bodies that do not come"
  ok "${asks%%\?*}, two hundred with bodies that do not come: $MOST in the host's hand"
  is "a page of another's meanwhile" 200 "$(ask / -H 'CF-Connecting-IP: 198.51.100.13' -o /dev/null -w '%{http_code}')"
  wait "$UNSENT" || true
done
# Presses that are given up on after half a second, while the table they write is
# held for four: a command is run though whoever sent it has gone, so each stays
# in the host's hand until its turn.
sudo -u postgres psql -q pleris -c 'BEGIN; LOCK TABLE "Notes" IN EXCLUSIVE MODE; SELECT pg_sleep(4); COMMIT' > /dev/null &
HELD=$!
sleep 0.5
ask "/command/notes.app.leave?[1-400]" --parallel --parallel-max 400 --max-time 0.5 -o /dev/null \
  -H 'CF-Connecting-IP: 198.51.100.14' -H 'content-type: application/json' -H "origin: https://$DOMAIN" \
  --data '[{"id":"first","text":"first"}]' > /dev/null 2>&1 || true
NOW="$(in_hand)"
[ "$NOW" -ge 20 ] || fail "the presses did not wait for the table: $NOW in the host's hand"
[ "$NOW" -le 300 ] || fail "$NOW presses given up on are in the host's hand"
ok "presses given up on: $NOW of 400 in the host's hand"
is "a page of another's while they wait" 200 \
  "$(ask / -H 'CF-Connecting-IP: 198.51.100.15' -o /dev/null -w '%{http_code}')"
wait "$HELD" || fail "the table was not held"
for _ in $(seq 40); do [ "$(in_hand)" -le 5 ] && break; sleep 0.5; done
[ "$(in_hand)" -le 5 ] || fail "the host still has $(in_hand) in hand"
ok "presses given up on: ended, each in its turn"
is "a press after them" 202 "$(leave first)"
is "the notes" "first " "$(notes)"

step "a page's stream, as it is said"
# It is told of a note while it is open, not once it has ended.
DOC="$(ask / -b jar -c jar | sed -n 's/.*{"cursor":\([0-9]*\).*/\1/p')"
(ask "/stream?doc=$DOC&since=0&mode=stream&hold=long" -b jar -N > stream.txt || true) &
STREAM=$!
sleep 2
is "a note left" 202 "$(leave second)"
for _ in $(seq 20); do grep -q second stream.txt && break; sleep 0.5; done
grep -q second stream.txt || fail "it was not told while it was open: $(head -c 400 stream.txt)"
ok "told of it while it was open"
kill "$STREAM" 2> /dev/null || true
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

step "one that serves, though that was not written"
# As a machine that went off between the two leaves it.
sudo truncate -s 0 /opt/pleris/served
if sudo pleris-switch "$BROKEN.tar.gz" 2> said; then fail "it was put in place"; fi
is "what runs" "/opt/pleris/releases/$NEXT" "$(readlink -f /opt/pleris/current)"
is "its page" 200 "$(status /)"
printf '%s\n' "$FIRST" "$NEXT" | sudo tee /opt/pleris/served > /dev/null

step "one that is stopped before it serves"
MUTE=6666666666666666666666666666666666666666
as_another "$NOTES" "$MUTE" 'printf "#!/bin/sh\nexec sleep 600\n" > pleris-host'
sudo pleris-switch "$MUTE.tar.gz" 2> said &
SWITCH=$!
for _ in $(seq 40); do [ "$(readlink /opt/pleris/current)" = "/opt/pleris/releases/$MUTE" ] && break; sleep 0.25; done
is "what is tried" "/opt/pleris/releases/$MUTE" "$(readlink /opt/pleris/current)"
sudo kill -HUP "$(pgrep -o -f 'bash /usr/local/sbin/pleris-switch')"
if wait "$SWITCH"; then fail "it was put in place"; fi
sed 's/^/   /' said
is "what runs" "/opt/pleris/releases/$NEXT" "$(readlink -f /opt/pleris/current)"
is "its page" 200 "$(status /)"

step "the way back"
sudo pleris-switch "$FIRST"
is "what runs" "/opt/pleris/releases/$FIRST" "$(readlink -f /opt/pleris/current)"
is "the notes" "first second " "$(notes)"

step "the last three that served"
FOURTH=4444444444444444444444444444444444444444
FIFTH=5555555555555555555555555555555555555555
for commit in "$FOURTH" "$FIFTH"; do
  as_another "$NOTES" "$commit" true
  sudo pleris-switch "$commit.tar.gz"
done
is "those kept" "$(printf '%s\n' "$FIRST" "$FOURTH" "$FIFTH" | sort)" "$(ls -A /opt/pleris/releases | sort)"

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
is "while it is stopped" 502 "$(status /note/canary-reader)"
sudo grep -q ' 502, the host said' /var/log/nginx/pleris.log || fail "that it was is in no log"
sudo sh -c "head -c 300 '$COPY'" > half.dump
if sudo pleris-backup --restore half.dump 2> said; then fail "half a copy was put back"; fi
grep -q 'nothing has changed' said || fail "it does not say what became of it: $(cat said)"
ok "half a copy: refused"
sudo -u postgres psql -q pleris -c 'SELECT pg_sleep(12)' > /dev/null &
sleep 1
if sudo pleris-backup --restore "$COPY" 2> said; then fail "put back under one who reads it"; fi
grep -q 'nothing has changed' said || fail "it does not say what became of it: $(cat said)"
ok "under one who reads it: refused"
wait
sudo pleris-backup --restore "$COPY"
sudo systemctl start pleris
for _ in $(seq 40); do [ "$(status /)" = 200 ] && break; sleep 0.5; done
is "the notes" "first second " "$(notes)"
is "a note left since" 202 "$(leave fourth)"
is "whose its tables are" pleris "$(sudo -u postgres psql pleris -tAc \
  "SELECT DISTINCT tableowner FROM pg_tables WHERE schemaname NOT IN ('pg_catalog', 'information_schema')")"
sudo -u postgres sh -c 'cd /var/backups/pleris && for day in $(seq 10 29); do cp "$1" "pleris-202001${day}T032000Z.dump" && touch -d "2020-01-$day" "pleris-202001${day}T032000Z.dump"; done' - "$COPY"
sudo systemctl start pleris-backup
is "copies kept" 14 "$(sudo sh -c 'ls /var/backups/pleris/*.dump | wc -l')"
sudo test -f "$COPY" || fail "the last good copy is not among them"
systemctl is-enabled pleris nginx postgresql pleris-backup.timer | sort -u | tr '\n' ' ' > enabled
is "what starts with the machine" "enabled " "$(cat enabled)"

step "its log"
is "one note's page" 200 "$(status /note/canary-reader)"
sudo journalctl -u pleris --no-pager -o cat > log
grep -q 'GET /note/{id}: 200' log || fail "a request is not logged by its route"
if sudo grep -rq canary-reader /var/log/nginx log; then fail "what a reader asked for is in a log"; fi
KEY="$(sudo sed -n 's/^PW_SESSION_KEYS=//p' /etc/pleris/secrets.env)"
if sudo grep -rqF -e "$KEY" log /var/log/nginx; then fail "its key is in a log"; fi
if sudo test -s /var/log/nginx/access.log; then fail "nginx logs what it is asked: $(sudo head -3 /var/log/nginx/access.log)"; fi
ok "each request by its route; no address and no key"

step "what it may do"
systemd-analyze security --no-pager --threshold=25 pleris > may \
  || { cat may; fail "it may do more than it should"; }
tail -1 may

step "kiokun.com's program, on what the smallest machine gives it"
sudo install -d /srv/kiokun/app
sudo cp -R "$ROOT/examples/kiokun/data/han-1char-3" /srv/kiokun/output_dictionary
# The sample's rows, to the size of kiokun.com's: 55 MB.
sudo python3 - "$ROOT/examples/kiokun/data/search-sample.csv" /srv/kiokun/output_search_index.csv <<'PY'
import sys
head, rows = open(sys.argv[1], encoding="utf-8").read().split("\n", 1)
rows *= 55 * (1 << 20) // len(rows.encode()) + 1
open(sys.argv[2], "w", encoding="utf-8").write(head + "\n" + rows)
PY
for file in src/lib/japanese-labels.json src/lib/generated/search-aliases.json static/game_data/component_glosses.json; do
  sudo install -D -m 0644 /dev/stdin "/srv/kiokun/app/$file" <<< '{}'
done
printf 'KIOKUN_DATA=/srv/kiokun/output_dictionary\nKIOKUN_APP=/srv/kiokun/app\nKIOKUN_CACHE=/var/cache/pleris\n' \
  | sudo tee -a /etc/pleris/settings.env > /dev/null
# 75 and 85 parts in a hundred of the 1.9 GiB that a machine of 2 can use, as
# pleris.service gives it there, and one processor.
HIGH=1459
sudo systemctl set-property --runtime pleris "MemoryHigh=${HIGH}M" MemoryMax=1654M MemorySwapMax=0 CPUQuota=100%
as_another "$KIOKUN" 3333333333333333333333333333333333333333 true
SECONDS=0
sudo pleris-switch 3333333333333333333333333333333333333333.tar.gz
ok "it serves after $SECONDS seconds, its index made, of the 120 it is given"
ENTRY="$(cd "$ROOT/examples/kiokun/data/han-1char-3" && find . -type f | sort | head -1)"
WORD="$(basename "$ENTRY" .json.deflate)"
is "the page of $WORD" 200 "$(status "/word/$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$WORD")")"
is "a search" 200 "$(status '/search?q=hito')"
PEAK=$(($(systemctl show pleris -P MemoryPeak) / 1048576))
# With what the system keeps of the files it reads, which it gives up when it
# must: so not a bound, but whether it was ended for it is.
ok "$PEAK MiB at most, with the files it read, of the $HIGH it may take before it is slowed"
is "times it was ended" 0 "$(systemctl show pleris -P NRestarts)"

printf '\ntry-machine.sh: OK\n'
