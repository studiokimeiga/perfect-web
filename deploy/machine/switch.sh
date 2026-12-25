#!/usr/bin/env bash
# **A release put in place of the one that runs** (ADR-0447), and the one
# before put back where it does not serve. On the machine, as root:
#
#   pleris-switch RELEASE.tar.gz     the release in this file
#   pleris-switch COMMIT             one that is still here: the way back
#
# For the seconds between the two, the proxy says that nothing answers.
set -euo pipefail

HOME_OF=/opt/pleris
GIVEN="${1:?usage: pleris-switch RELEASE.tar.gz | COMMIT}"
[ "$(id -u)" = 0 ] || { echo "pleris-switch: it is run as root" >&2; exit 1; }
# One at a time.
exec 9> /run/pleris-switch.lock
flock -n 9 || { echo "pleris-switch: another is under way" >&2; exit 1; }

if [ -f "$GIVEN" ]; then
  NEW="$(mktemp -d "$HOME_OF/releases/.new.XXXXXX")"
  trap 'rm -rf "$NEW"' EXIT
  tar -xzf "$GIVEN" -C "$NEW" --no-same-owner --no-same-permissions
  COMMIT="$(cat "$NEW/commit")"
  [[ "$COMMIT" =~ ^[0-9a-f]{40}$ ]] || { echo "pleris-switch: it names no commit" >&2; exit 1; }
  chmod 0755 "$NEW"
  if [ -d "$HOME_OF/releases/$COMMIT" ]; then
    diff -r "$NEW" "$HOME_OF/releases/$COMMIT" > /dev/null \
      || { echo "pleris-switch: another release of $COMMIT is here" >&2; exit 1; }
  else
    mv -T "$NEW" "$HOME_OF/releases/$COMMIT"
  fi
else
  COMMIT="$GIVEN"
  [[ "$COMMIT" =~ ^[0-9a-f]{40}$ ]] && [ -d "$HOME_OF/releases/$COMMIT" ] \
    || { echo "pleris-switch: no release $COMMIT is here" >&2; exit 1; }
fi

BEFORE="$(readlink "$HOME_OF/current" || true)"

# The release at `$1` runs, and says that it serves, within a minute.
serves() {
  ln -sfn "$1" "$HOME_OF/current.new"
  mv -T "$HOME_OF/current.new" "$HOME_OF/current"
  systemctl reset-failed pleris 2> /dev/null || true
  systemctl restart pleris || return 1
  for _ in $(seq 120); do
    # The one asked is the one started: the last had ended before it.
    curl -sf --max-time 2 -o /dev/null http://127.0.0.1:8080/_pw/health && return 0
    systemctl is-failed -q pleris && return 1
    sleep 0.5
  done
  return 1
}

SINCE="$(date '+%Y-%m-%d %H:%M:%S')"
if serves "$HOME_OF/releases/$COMMIT"; then
  # The three last are kept, and whatever runs.
  # shellcheck disable=SC2012 # each name is a commit's
  touch "$HOME_OF/releases/$COMMIT"
  ls -1t "$HOME_OF/releases" | tail -n +4 | while read -r old; do
    rm -rf "${HOME_OF:?}/releases/$old"
  done
  echo "pleris-switch: $COMMIT serves"
  exit 0
fi
echo "pleris-switch: $COMMIT does not serve. It said:" >&2
journalctl -u pleris --since "$SINCE" --no-pager -o cat | tail -20 >&2
if [ -z "$BEFORE" ]; then
  systemctl stop pleris
  rm -f "$HOME_OF/current"
  echo "pleris-switch: there is none before it" >&2
elif serves "$BEFORE"; then
  echo "pleris-switch: $(basename "$BEFORE") is back" >&2
else
  echo "pleris-switch: $(basename "$BEFORE"), the one before, does not serve either" >&2
fi
exit 1
