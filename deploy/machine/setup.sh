#!/usr/bin/env bash
# **A machine made ready for one Pleris program** (ADR-0447). Run on it, as
# root, from an unpacked release; run again, it changes only what differs.
#
#   machine/setup.sh DOMAIN [--database NAME]...
#
#   --database NAME   the program keeps something: a database is made for it,
#                     named to the host by NAME (PW_TABLES_DATABASE_URL), and
#                     kept a copy of each night. Said once: run again, it knows
#
# Ubuntu 26.04 LTS. Everything it installs is Ubuntu's own, from its main
# archive, and updates itself: nginx, and PostgreSQL 18 where there is a
# database. The database is reached by its socket, as the service's own user:
# there is no password to keep.
set -euo pipefail

DOMAIN="${1:?usage: setup.sh DOMAIN [--database NAME]...}"
shift
DATABASES=()
# What a production host does not start with (ADR-0460), whoever names it.
by_hand() {
  echo "setup.sh: $1 is for development and tests, and no production host starts with it:" \
    "use PW_TABLES_DATABASE_URL, for tables the program declares" >&2
}
while [ "$#" -gt 0 ]; do
  case "$1 ${2:-}" in
    "--database PW_TABLES_DATABASE_URL") DATABASES+=("$2"); shift 2 ;;
    "--database PW_STORE_DATABASE_URL") by_hand PW_STORE_DATABASE_URL; exit 2 ;;
    "--database PW_FEED_DATABASE_URL") by_hand PW_FEED_DATABASE_URL; exit 2 ;;
    *) echo "setup.sh: \`$1 ${2:-}\` is nothing it knows" >&2; exit 2 ;;
  esac
done
LABEL='[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?'
[[ "$DOMAIN" =~ ^$LABEL(\.$LABEL)+$ ]] || { echo "setup.sh: \`$DOMAIN\` is no domain" >&2; exit 2; }
[ "$(id -u)" = 0 ] || { echo "setup.sh: it is run as root" >&2; exit 1; }
# shellcheck disable=SC1091 # the machine's own
. /etc/os-release
[ "$ID $VERSION_ID" = "ubuntu 26.04" ] || { echo "setup.sh: this is $ID $VERSION_ID, not Ubuntu 26.04" >&2; exit 1; }
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SETTINGS=/etc/pleris/settings.env
SECRETS=/etc/pleris/secrets.env
# There while the program may still run under the name it had before.
MOVED=/etc/pleris/.moved
for name in PW_STORE_DATABASE_URL PW_FEED_DATABASE_URL; do
  if grep -Eqs "^$name=." "$SETTINGS" "$SECRETS"; then
    by_hand "$name"
    echo "setup.sh: take it out of /etc/pleris. Nothing has changed, and what it kept is where it was" >&2
    exit 1
  fi
done
if grep -qs '^PW_TABLES_DATABASE_URL=' "$SETTINGS"; then DATABASES+=(PW_TABLES_DATABASE_URL); fi
export DEBIAN_FRONTEND=noninteractive

echo "== what it runs on"
apt-get update -q
apt-get install -y -q --no-install-recommends nginx openssl ufw unattended-upgrades \
  ${DATABASES[0]:+postgresql-18}
# Its own updates, each night.
printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' \
  > /etc/apt/apt.conf.d/20auto-upgrades

echo "== its user, and where its releases are"
id pleris > /dev/null 2>&1 \
  || useradd --system --home-dir /var/lib/pleris --no-create-home --shell /usr/sbin/nologin pleris
install -d -m 0755 /opt/pleris /opt/pleris/releases /etc/pleris
install -d -m 0700 /etc/pleris/tls

echo "== what it is told"
ORIGIN="PW_ORIGIN=https://$DOMAIN"
if [ ! -s "$SETTINGS" ]; then
  # The port is the proxy's and `pleris-switch`'s too.
  printf '%s\nPW_IDENTITY=none\nPORT=8080\n' "$ORIGIN" > "$SETTINGS"
elif ! grep -qxF "$ORIGIN" "$SETTINGS"; then
  # Another name than it had: each address it writes is of the new one, once it
  # is started again, whichever run of this comes to that.
  touch "$MOVED"
  { echo "$ORIGIN"; grep -v '^PW_ORIGIN=' "$SETTINGS" || true; } > "$SETTINGS.new"
  mv "$SETTINGS.new" "$SETTINGS"
fi
if ! grep -Eqs '^PW_SESSION_KEYS=.' "$SECRETS"; then
  # The key that signs its sessions, made here and kept nowhere else. Whole
  # before it is one: a host refuses to start with none, or with half of one.
  KEY="$(openssl rand 32 | basenc --base64url -w0 | tr -d =)"
  [ "${#KEY}" = 43 ] || { echo "setup.sh: no key could be made" >&2; exit 1; }
  (umask 077; { grep -vs '^PW_SESSION_KEYS=' "$SECRETS" || true; echo "PW_SESSION_KEYS=$KEY"; } > "$SECRETS.new")
  mv "$SECRETS.new" "$SECRETS"
fi
chown root:root "$SETTINGS" "$SECRETS"
chmod 0644 "$SETTINGS"
chmod 0600 "$SECRETS"

if [ "${#DATABASES[@]}" -gt 0 ]; then
  echo "== its database"
  systemctl enable -q --now postgresql
  as_postgres() { runuser -u postgres -- "$@"; }
  [ "$(as_postgres psql -tAc "SELECT 1 FROM pg_roles WHERE rolname = 'pleris'")" = 1 ] \
    || as_postgres createuser pleris
  [ "$(as_postgres psql -tAc "SELECT 1 FROM pg_database WHERE datname = 'pleris'")" = 1 ] \
    || as_postgres createdb -O pleris pleris
  for name in "${DATABASES[@]}"; do
    grep -q "^$name=" "$SETTINGS" \
      || echo "$name=postgresql://pleris@%2Fvar%2Frun%2Fpostgresql/pleris" >> "$SETTINGS"
  done
  install -d -m 0700 -o postgres -g postgres /var/backups/pleris
  install -m 0755 "$HERE/backup.sh" /usr/local/sbin/pleris-backup
  install -m 0644 "$HERE/pleris-backup.service" "$HERE/pleris-backup.timer" /etc/systemd/system/
fi

echo "== its proxy"
# Until the owner puts a certificate there, one that no one trusts: nginx does
# not start without, and Cloudflare does not accept it.
if [ ! -f /etc/pleris/tls/site.pem ]; then
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 30 \
    -subj "/CN=$DOMAIN" -addext "subjectAltName=DNS:$DOMAIN" \
    -keyout /etc/pleris/tls/site.key -out /etc/pleris/tls/site.pem 2> /dev/null
fi
[ -f /etc/pleris/tls/front.pem ] || cp /etc/pleris/tls/site.pem /etc/pleris/tls/front.pem
openssl x509 -in /etc/pleris/tls/site.pem -noout -checkhost "$DOMAIN" | grep -q 'does match' \
  || echo "setup.sh: /etc/pleris/tls/site.pem is not for $DOMAIN: Cloudflare refuses it" >&2
rm -f /etc/nginx/sites-enabled/default
sed "s/PLERIS_DOMAIN/$DOMAIN/" "$HERE/nginx.conf" > /etc/nginx/conf.d/pleris.conf
# Past what the host takes, each of them here twice: it is the host that says
# it is full, and keeps room for a press (ADR-0446). Ubuntu's 768 would be
# full first, and refuse a press as it does a page.
sed -i -E 's/^([[:space:]]*worker_connections)[[:space:]]+[0-9]+;/\1 8192;/' /etc/nginx/nginx.conf
grep -Eq '^[[:space:]]*worker_connections 8192;' /etc/nginx/nginx.conf \
  || { echo "setup.sh: /etc/nginx/nginx.conf names no worker_connections" >&2; exit 1; }
install -d -m 0755 /etc/systemd/system/nginx.service.d
printf '[Service]\nLimitNOFILE=32768\n' > /etc/systemd/system/nginx.service.d/pleris.conf
systemctl daemon-reload
nginx -t -q
systemctl enable -q nginx
# Its configuration reads well by now: what keeps it from starting is said only
# as it starts, and is often another program at its port.
systemctl restart nginx || {
  journalctl -u nginx -n 20 --no-pager -o cat >&2 || true
  echo "setup.sh: nginx does not start. At port 443 now:" >&2
  ss -Hltnp 'sport = :443' >&2 || true
  exit 1
}

echo "== its service"
install -m 0644 "$HERE/pleris.service" /etc/systemd/system/pleris.service
install -m 0755 "$HERE/switch.sh" /usr/local/sbin/pleris-switch
# The one of the release that runs (ADR-0454).
ln -sfn /opt/pleris/current/pleris-operate /usr/local/sbin/pleris-operate
# What it was set up from: `pleris-switch` says when a release's is another. It
# is run from there too, to move the program to another name.
if ! [ "$HERE" -ef /opt/pleris/machine ]; then
  rm -rf /opt/pleris/machine
  cp -R "$HERE" /opt/pleris/machine
fi
systemctl daemon-reload
systemctl enable -q pleris
[ "${#DATABASES[@]}" = 0 ] || systemctl enable -q --now pleris-backup.timer
if [ -e "$MOVED" ]; then
  systemctl try-restart pleris
  rm -f "$MOVED"
fi

echo "== who may reach it: SSH, and HTTPS"
ufw allow OpenSSH > /dev/null
# And where its SSH is on another port, that one: its owner is on it.
sshd -T 2> /dev/null | sed -n 's/^port //p' | while read -r port; do
  ufw allow "$port/tcp" > /dev/null
done || true
ufw allow 443/tcp > /dev/null
ufw --force enable > /dev/null
echo "setup.sh: ready for $DOMAIN"
