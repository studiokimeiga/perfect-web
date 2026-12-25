#!/usr/bin/env bash
# **A machine made ready for one Pleris program** (ADR-0447). Run on it, as
# root, from an unpacked release; run again, it changes only what differs.
#
#   machine/setup.sh DOMAIN [--database NAME]...
#
#   --database NAME   the program keeps something: a database is made for it,
#                     named to the host by NAME (PW_TABLES_DATABASE_URL), and
#                     kept a copy of each night
#
# Ubuntu 26.04 LTS. Everything it installs is Ubuntu's own, from its main
# archive, and updates itself: nginx, and PostgreSQL 18 where there is a
# database. The database is reached by its socket, as the service's own user:
# there is no password to keep.
set -euo pipefail

DOMAIN="${1:?usage: setup.sh DOMAIN [--database NAME]...}"
shift
DATABASES=()
while [ "$#" -gt 0 ]; do
  case "$1 ${2:-}" in
    "--database PW_TABLES_DATABASE_URL" | "--database PW_STORE_DATABASE_URL" | "--database PW_FEED_DATABASE_URL")
      DATABASES+=("$2"); shift 2 ;;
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
if [ ! -f /etc/pleris/settings.env ]; then
  printf 'PW_ORIGIN=https://%s\nPW_IDENTITY=none\nPORT=8080\n' "$DOMAIN" > /etc/pleris/settings.env
fi
if [ ! -f /etc/pleris/secrets.env ]; then
  # The key that signs its sessions, made here and kept nowhere else.
  (umask 077; printf 'PW_SESSION_KEYS=%s\n' "$(openssl rand 32 | basenc --base64url -w0 | tr -d =)" \
    > /etc/pleris/secrets.env)
fi
chown root:root /etc/pleris/settings.env /etc/pleris/secrets.env
chmod 0644 /etc/pleris/settings.env
chmod 0600 /etc/pleris/secrets.env

if [ "${#DATABASES[@]}" -gt 0 ]; then
  echo "== its database"
  systemctl enable -q --now postgresql
  as_postgres() { runuser -u postgres -- "$@"; }
  [ "$(as_postgres psql -tAc "SELECT 1 FROM pg_roles WHERE rolname = 'pleris'")" = 1 ] \
    || as_postgres createuser pleris
  [ "$(as_postgres psql -tAc "SELECT 1 FROM pg_database WHERE datname = 'pleris'")" = 1 ] \
    || as_postgres createdb -O pleris pleris
  for name in "${DATABASES[@]}"; do
    grep -q "^$name=" /etc/pleris/settings.env \
      || echo "$name=postgresql://pleris@%2Fvar%2Frun%2Fpostgresql/pleris" >> /etc/pleris/settings.env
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
rm -f /etc/nginx/sites-enabled/default
sed "s/PLERIS_DOMAIN/$DOMAIN/" "$HERE/nginx.conf" > /etc/nginx/conf.d/pleris.conf
nginx -t -q
systemctl enable -q nginx
systemctl restart nginx

echo "== its service"
install -m 0644 "$HERE/pleris.service" /etc/systemd/system/pleris.service
install -m 0755 "$HERE/switch.sh" /usr/local/sbin/pleris-switch
systemctl daemon-reload
systemctl enable -q pleris
[ "${#DATABASES[@]}" = 0 ] || systemctl enable -q --now pleris-backup.timer

echo "== who may reach it: SSH, and HTTPS"
ufw allow OpenSSH > /dev/null
ufw allow 443/tcp > /dev/null
ufw --force enable > /dev/null
echo "setup.sh: ready for $DOMAIN"
