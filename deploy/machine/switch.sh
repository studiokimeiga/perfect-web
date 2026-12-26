#!/usr/bin/env bash
# **A release put in place of the one that runs** (ADR-0447), and the last that
# served put back where it does not serve, or where this is stopped before it
# does. On the machine, as root:
#
#   pleris-switch RELEASE.tar.gz     the release in this file
#   pleris-switch COMMIT             one that is still here: the way back
#
# For the seconds between the two, the proxy says that nothing answers.
set -euo pipefail

HOME_OF=/opt/pleris
RELEASES="$HOME_OF/releases"
CURRENT="$HOME_OF/current"
# The commits that served and are kept, the last to serve last.
SERVED="$HOME_OF/served"
GIVEN="${1:?usage: pleris-switch RELEASE.tar.gz | COMMIT}"
say() { echo "pleris-switch: $*" >&2; }
[ "$(id -u)" = 0 ] || { say "it is run as root"; exit 1; }
# One at a time.
exec 9> /run/pleris-switch.lock
flock -n 9 || { say "another is under way"; exit 1; }
if [ -e "$CURRENT" ] && [ ! -L "$CURRENT" ]; then
  say "$CURRENT is no link: nothing here made it"
  exit 1
fi

answers() { curl -sf --max-time 2 -o /dev/null http://127.0.0.1:8080/_pw/health; }

# Those that served and are still here, the last to serve last. What runs now
# and says that it serves is the last, though the machine went off before that
# was written.
those_that_served() {
  local runs commit
  runs="$(readlink "$CURRENT" || true)"
  answers || runs=
  runs="${runs##*/}"
  { grep -vx "${runs:-none}" "$SERVED" || true; echo "$runs"; } | while read -r commit; do
    [ -z "$commit" ] || [ ! -d "$RELEASES/$commit" ] || echo "$commit"
  done
}

# The release whose link is `$1`, in place: it runs, and says that it serves,
# within two minutes. Each step says itself where it failed: `set -e` does not
# hold in what an `if` asks.
serves() {
  mv -T "$1" "$CURRENT" || return 1
  systemctl reset-failed pleris 2> /dev/null || true
  systemctl restart pleris || return 1
  local until=$((SECONDS + 120)) ended
  ended="$(systemctl show pleris -P NRestarts)"
  while [ "$SECONDS" -lt "$until" ]; do
    # The one asked is the one started: the last had ended before it.
    answers && return 0
    # One that ended is not waited for, though it is started again.
    [ "$(systemctl show pleris -P NRestarts)" = "$ended" ] || return 1
    systemctl is-failed -q pleris && return 1
    sleep 0.5
  done
  return 1
}

put_back() {
  if [ -z "$BEFORE" ]; then
    systemctl stop pleris
    rm -f "$CURRENT"
    say "there is none before it"
  elif serves "$CURRENT.back"; then
    say "$BEFORE is back"
  else
    say "$BEFORE, the last that served, does not serve either"
  fi
}

NEW=
# This run put it here, or tries it.
MINE=
SWITCHING=
# However this ends, a machine is left with a release that served.
finish() {
  local code=$?
  trap - EXIT
  trap '' HUP INT TERM PIPE
  set +e
  [ -z "$SWITCHING" ] || put_back
  # One that never served is no way back, and takes no place of one that is.
  [ -z "$MINE" ] || grep -qx "$COMMIT" "$SERVED" || rm -rf "${RELEASES:?}/$COMMIT"
  rm -rf ${NEW:+"$NEW"} "$SERVED.new" "$CURRENT.new" "$CURRENT.back"
  exit "$code"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 141' PIPE
trap 'exit 143' TERM

# What one that was cut off left: no other is under way.
rm -rf "$RELEASES"/.new.*
touch "$SERVED"
those_that_served > "$SERVED.new"
mv "$SERVED.new" "$SERVED"

if [ -f "$GIVEN" ]; then
  NEW="$(mktemp -d "$RELEASES/.new.XXXXXX")"
  tar -xzf "$GIVEN" -C "$NEW" --no-same-owner --no-same-permissions
  COMMIT="$(cat "$NEW/commit")"
  [[ "$COMMIT" =~ ^[0-9a-f]{40}$ ]] || { say "it names no commit"; exit 1; }
  chmod 0755 "$NEW"
  if [ -d "$RELEASES/$COMMIT" ]; then
    diff -r "$NEW" "$RELEASES/$COMMIT" > /dev/null \
      || { say "another release of $COMMIT is here: \`pleris-switch $COMMIT\` is that one"; exit 1; }
  else
    MINE=yes
    mv -T "$NEW" "$RELEASES/$COMMIT"
  fi
else
  COMMIT="$GIVEN"
  [[ "$COMMIT" =~ ^[0-9a-f]{40}$ ]] && [ -d "$RELEASES/$COMMIT" ] \
    || { say "no release $COMMIT is here"; exit 1; }
fi

# All that needs room on the disk is written before anything changes: from here
# on, each step is a rename. Three are kept.
BEFORE="$(tail -n 1 "$SERVED")"
{ { grep -vx "$COMMIT" "$SERVED" || true; } | tail -n 2; echo "$COMMIT"; } > "$SERVED.new"
ln -sfn "$RELEASES/$COMMIT" "$CURRENT.new"
[ -z "$BEFORE" ] || ln -sfn "$RELEASES/$BEFORE" "$CURRENT.back"

if ! diff -r "$RELEASES/$COMMIT/machine" "$HOME_OF/machine" > /dev/null 2>&1; then
  say "$COMMIT sets a machine up otherwise than this one is: unpack it, and run its machine/setup.sh"
fi

SINCE="$(date '+%Y-%m-%d %H:%M:%S')"
MINE=yes
SWITCHING=yes
if ! serves "$CURRENT.new"; then
  say "$COMMIT does not serve. It said:"
  journalctl -u pleris --since "$SINCE" --no-pager -o cat | tail -20 >&2 || true
  exit 1
fi
mv "$SERVED.new" "$SERVED"
SWITCHING=
for at in "$RELEASES"/*; do
  grep -qx "$(basename "$at")" "$SERVED" || rm -rf "$at"
done
echo "pleris-switch: $COMMIT serves"
