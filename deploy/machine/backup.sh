#!/usr/bin/env bash
# **A copy of what the program keeps** (ADR-0447), each night, as the
# database's own user, and the last fourteen kept:
#
#   systemctl start pleris-backup       one now
#   pleris-backup --restore FILE        what a copy holds, in place of what is
#                                       there, as root, the program stopped
#
# They are on the same machine: a copy off it is its owner's.
set -euo pipefail

AT=/var/backups/pleris
if [ "${1:-}" = --restore ]; then
  FILE="$(realpath "${2:?usage: pleris-backup --restore FILE}")"
  [ "$(id -u)" = 0 ] || { echo "pleris-backup: a copy is put back as root" >&2; exit 1; }
  if systemctl is-active -q pleris; then
    echo "pleris-backup: the program runs: systemctl stop pleris" >&2
    exit 1
  fi
  # Beside what is there first, whole or not at all; then in its place, and
  # what was there is kept under another name.
  WAS="pleris_until_$(date -u +%Y%m%d%H%M%S)"
  runuser -u postgres -- createdb -O pleris pleris_restored
  if ! runuser -u postgres -- pg_restore --exit-on-error --single-transaction \
    -d pleris_restored < "$FILE"; then
    runuser -u postgres -- dropdb pleris_restored
    echo "pleris-backup: $FILE could not be put back; nothing has changed" >&2
    exit 1
  fi
  runuser -u postgres -- psql -v ON_ERROR_STOP=1 -q --single-transaction \
    -c "ALTER DATABASE pleris RENAME TO $WAS" -c "ALTER DATABASE pleris_restored RENAME TO pleris"
  echo "pleris-backup: put back; what was there is the database $WAS"
  exit 0
fi

NAME="$AT/pleris-$(date -u +%Y%m%dT%H%M%SZ).dump"
pg_dump --format=custom --file="$NAME.part" pleris
# Read whole before it is one: a copy that cannot be read is none.
pg_restore --file=/dev/null "$NAME.part"
mv "$NAME.part" "$NAME"
# shellcheck disable=SC2012 # each name is made above
ls -1t "$AT"/pleris-*.dump | tail -n +15 | xargs -r rm -f
echo "pleris-backup: $NAME, $(stat -c %s "$NAME") bytes"
