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
say() { echo "pleris-backup: $*" >&2; }
# Room in the folder $1 for a database of $2 bytes and 1 GiB to spare: the one
# that is there writes to the same disk, and stops where that is full.
is_room() {
  local free
  free="$(df --output=avail -B1 "$1" | tail -n 1)"
  [ "$free" -ge "$(($2 + (1 << 30)))" ] && return
  say "$((free >> 20)) MiB are free, of a database of $(($2 >> 20)) and 1024 to spare"
  return 1
}
SIZE_OF="SELECT pg_database_size('pleris')"
if [ "${1:-}" = --restore ]; then
  FILE="$(realpath "${2:?usage: pleris-backup --restore FILE}")"
  [ "$(id -u)" = 0 ] || { say "a copy is put back as root"; exit 1; }
  # `pleris-switch` starts the program: none is under way until this is done.
  exec 9> /run/pleris-switch.lock
  flock -n 9 || { say "a release is being put in place"; exit 1; }
  # One that goes on ending is started again, and is not `active` meanwhile.
  case "$(systemctl show pleris -P ActiveState)" in
    inactive | failed) ;;
    *) say "the program runs, or is about to: systemctl stop pleris"; exit 1 ;;
  esac
  as_postgres() { PGOPTIONS=--client-min-messages=warning runuser -u postgres -- "$@"; }
  # Beside what is there first, whole or not at all; then in its place, and
  # what was there is kept under another name. One that was cut off left the
  # first behind.
  as_postgres dropdb --if-exists pleris_restored
  undone() {
    as_postgres dropdb --if-exists pleris_restored || true
    say "$FILE is not put back, and nothing has changed"
  }
  trap undone EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
  is_room "$(as_postgres psql -tAc 'SHOW data_directory')" "$(as_postgres psql -tAc "$SIZE_OF")"
  WAS="pleris_until_$(date -u +%Y%m%d%H%M%S)"
  as_postgres createdb -O pleris pleris_restored
  # As the program's own user, whose tables these are, and not the database's: a
  # copy holds what the program made, functions among it, and what is put back
  # runs some of them (ADR-0460).
  runuser -u pleris -- pg_restore --no-owner --exit-on-error --single-transaction \
    -d pleris_restored < "$FILE"
  # Refused where anyone still reads what is there. Nothing stops this step:
  # what is said after it is what it did.
  trap '' HUP INT TERM
  as_postgres psql -v ON_ERROR_STOP=1 -q --single-transaction \
    -c "ALTER DATABASE pleris RENAME TO $WAS" -c "ALTER DATABASE pleris_restored RENAME TO pleris"
  trap - EXIT
  echo "pleris-backup: put back; what was there is the database $WAS"
  exit 0
fi

# A file that root made here would stop each night's copy after it.
[ "$(id -un)" = postgres ] || { say "one now is \`systemctl start pleris-backup\`"; exit 1; }
# One at a time; and what one that was cut off left is no copy.
exec 9> "$AT/.lock"
flock -n 9 || { say "another is under way"; exit 1; }
rm -f "$AT"/pleris-*.dump.part
is_room "$AT" "$(psql -d pleris -tAc "$SIZE_OF")" || { say "no copy is made"; exit 1; }
NAME="$AT/pleris-$(date -u +%Y%m%dT%H%M%SZ).dump"
trap 'rm -f "$NAME.part"' EXIT
trap 'exit 143' TERM
pg_dump --format=custom --file="$NAME.part" pleris
# Read whole before it is one: a copy that cannot be read is none.
pg_restore --file=/dev/null "$NAME.part"
mv "$NAME.part" "$NAME"
# shellcheck disable=SC2012 # each name is made above
ls -1t "$AT"/pleris-*.dump | tail -n +15 | xargs -r rm -f
echo "pleris-backup: $NAME, $(stat -c %s "$NAME") bytes"
