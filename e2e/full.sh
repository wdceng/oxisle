#!/usr/bin/env bash
# A full run of the browser tests, this Mac's half (the maintainer's call,
# 2026-12-01; as an islands app on this stack runs its own):
#
#   e2e/full.sh test|dev
#
# Three rounds, each Mac going on to its next as soon as its own half of a
# round is done, never waiting for the other:
#
#   round  test machine                          development Mac
#   1      high: iphone, ipad-air, the four      high: android, then
#          desktop browsers at once              android-tablet
#   2      low: iphone-low, ipad-air-low,        low: android-low, then
#          firefox-low, chrome-low               android-tablet-low
#   3      beta: the four at once                apps: app-android-17,
#                                                then app-ios-27, then
#                                                app-ipad-27
#
# The halves are run.sh's (E2E_HALF). Run in a checkout of its own at the
# commit to test (the test machine's `<project>-ci`, the development Mac's
# spare checkout, never the maintainer's folder), in the background, its
# output to a file as it goes. Each lane's line goes into the results log
# (docs/testing.md, The results log) as its round ends: green where it
# booted, ran tests and none failed, red otherwise, a lane that did not
# boot, passed fewer than none or ran none included (shared CI's
# `lane-lines`);
# then the round's own line with run.sh's exit, green only where every
# lane was green and run.sh exited 0, red otherwise (no lane said a word
# among them); then "full <half> done", each line naming this Mac by its
# chip.
# Each line written by shared CI's `line` (`$ci_bin`, ci/lib.sh), as its
# runs write their own; the log's Mac and file are xtask/src/main.rs's. On the test
# half, Safari and its Technology Preview are quit first (a lane refuses
# while either is open), unless another run of the browser tests drives
# them.
set -euo pipefail
# The lanes' builds in the checkout's own target/, never a folder the
# caller's settings name.
unset CARGO_TARGET_DIR

half=${1:-}
if [[ ! $half =~ ^(test|dev)$ ]]; then
  echo "usage: e2e/full.sh test|dev" >&2
  exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# shellcheck source=ci/lib.sh
source "$root/ci/lib.sh"

# The bar running now, stopped with this script: a TERM or a Ctrl-C reaches
# it, never left running alone.
child=
shown=
out=
stop() {
  if [[ -n $child ]]; then
    kill -TERM "$child" 2>/dev/null || true
    wait "$child" 2>/dev/null || true
  fi
  [[ -z $shown ]] || kill "$shown" 2>/dev/null || true
  rm -f "$out"
  exit 130
}
trap stop INT TERM

# A round: its bar run, its output shown as it comes and kept, each lane's
# `== <lane>: …` line logged green or red, then the round's line with
# run.sh's exit: green only where every lane was green and run.sh exited
# 0, red otherwise.
round() {
  local name=$1 bar=$2 status=0 lines lane verdict counts all_green=1
  shift 2
  out=$(mktemp)
  "$@" e2e/run.sh "$bar" >"$out" 2>&1 &
  child=$!
  tail -n +1 -f "$out" &
  shown=$!
  wait "$child" || status=$?
  child=
  # tail's last read, a second at most behind the file, then it stops.
  sleep 1
  kill "$shown" 2>/dev/null || true
  wait "$shown" 2>/dev/null || true
  shown=
  lines=$("$ci_bin" lane-lines "$out")
  # Each `line` exits 1 on a red one: said, and the rounds go on.
  while read -r lane verdict counts; do
    [[ -n $lane ]] || continue
    [[ $verdict == green ]] || all_green=0
    "$ci_bin" line "$lane" "$verdict" "$counts" || true
  done <<<"$lines"
  if [[ -z $lines ]]; then
    "$ci_bin" line round red "$name, no lane ran, exit $status" || true
  elif ((all_green && status == 0)); then
    "$ci_bin" line round green "$name, exit $status"
  else
    "$ci_bin" line round red "$name, exit $status" || true
  fi
  rm -f "$out"
  out=
}

# Safari and its Technology Preview quit on the test half, unless another
# run of the browser tests, in any checkout, drives them: a bash running
# e2e/run.sh, never a shell or an ssh that only names it.
if [[ $half == test ]] && ! pgrep -f '^([^ ]*/)?bash ([^ ]*/)?e2e/run\.sh ' >/dev/null; then
  for app in Safari "Safari Technology Preview"; do
    # Asked only of an app that runs: AppleScript may start one to quit it.
    if pgrep -xq "$app"; then
      osascript -e "quit app \"$app\"" >/dev/null 2>&1 || true
    fi
  done
fi

if [[ $half == test ]]; then
  round "1 high" high env E2E_HALF=test
  round "2 low" low env E2E_HALF=test
  round "3 beta" beta env
else
  round "1 high" high env E2E_HALF=dev
  round "2 low" low env E2E_HALF=dev
  round "3 apps" apps env
fi
"$ci_bin" line full "done" "the $half half"
