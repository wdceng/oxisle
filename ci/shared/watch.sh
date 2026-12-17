#!/usr/bin/env bash
# The runs a push starts (README.md, The watcher), so none is left to a
# session's memory. Run every 2 minutes by launchd on the run Mac
# (templates/watch.plist), by the shared CI main pins, in the run Mac's
# checkout:
#
#   bash ci/lib.sh watch origin/main
#
# Each pass fetches origin and starts the hash's own pinned run.sh on the
# oldest tip of a task's branch (e<N>t<M>…) or the instruction files'
# (claude-…) that has no verdict, one waiting for its lane note's filter
# (a run by hand of another filter came first), or one red for its lane
# not run alone whose lane note came after, that main does not hold, and
# that this watcher never started (target/ci/watch-tried.txt, by hash, and
# by its lane note too where it waits or is red, so a start that fails is
# not tried again every pass); a tip with no ci/pin is never started, said
# once, and one its ci/lib.sh refused (exit 2) gets one red `run` line
# from here. One run a pass, its output in
# target/ci/watch-<hash>.txt; none while a run holds the checkout's lock,
# none on battery where the settings' ci_battery says wait, none on
# another Mac. A pass that starts no run audits main's advisories, once a
# day. It never merges. Exits 2 on a wrong call. Plain bash 3.2 too.
set -euo pipefail
# The runs' builds in the checkout's own target/, never a folder the
# caller's settings name.
unset CARGO_TARGET_DIR

self=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/watch.sh
args=("$@")
rev=${1:-}
if [[ -z $rev ]] || (($# > 1)); then
  echo "usage: bash ci/lib.sh watch <the revision its settings come from>, from the run Mac's checkout" >&2
  exit 2
fi
if ! root=$(git rev-parse --show-toplevel 2>/dev/null); then
  echo "watch.sh: run it from the run Mac's checkout" >&2
  exit 2
fi
cd "$root"
if ! git fetch -q --prune origin 2>/dev/null; then
  echo "watch.sh: origin not fetched" >&2
  exit 1
fi
git fetch -q origin "+refs/notes/ci-lane:refs/notes/ci-lane" 2>/dev/null || true
if ! lib=$(git show "$rev:ci/lib.sh" 2>/dev/null); then
  echo "watch.sh: no ci/lib.sh at $rev" >&2
  exit 2
fi
ci_rev=$rev
# shellcheck source=templates/lib.sh
source /dev/stdin <<<"$lib" || exit 2
ci_pinned_only "$self" "${args[@]}"

if ! on_run_mac; then
  echo "$(stamp) on $(mac_of), the runs are on $ci_run_mac: nothing started"
  exit 0
fi
if [[ $ci_battery == wait ]] && grep -q "'Battery Power'" < <(pmset -g batt 2>/dev/null | head -1); then
  echo "$(stamp) on battery: nothing started, waiting for power"
  exit 0
fi
# A live run holds the lock (shlock -f exits 0): the next pass looks again.
lock=$root/target/ci/run.pid
if [[ -e $lock ]] && /usr/bin/shlock -f "$lock" 2>/dev/null; then
  exit 0
fi
mkdir -p "$root/target/ci"
tried=$root/target/ci/watch-tried.txt
touch "$tried"

while read -r full ref; do
  branch=${ref#refs/remotes/origin/}
  is_task_branch "$branch" || continue
  hash=$(git rev-parse --short=8 "$full")
  key=$hash
  case $(verdict_of "$hash") in
    "") ;;
    # Keyed by its lane note too: a hand run of another filter can leave
    # waiting a hash this watcher already ran red.
    waiting:*)
      key="$hash $(git notes --ref=ci-lane show "$hash" 2>/dev/null | head -1 || true)"
      ;;
    red:*)
      lane_note_came "$hash" || continue
      key="$hash $(git notes --ref=ci-lane show "$hash" | head -1)"
      ;;
    *) continue ;;
  esac
  ! git merge-base --is-ancestor "$full" "origin/$ci_main" || continue
  ! grep -qxF "$key" "$tried" || continue
  echo "$key" >>"$tried"
  # The hash's own ci/lib.sh, copied out of the checkout the run changes,
  # starts the run.sh the hash pins.
  copy=${TMPDIR:-/tmp}/$ci_name-lib-$hash.sh
  if ! git cat-file -e "$hash:ci/pin" 2>/dev/null || ! git show "$hash:ci/lib.sh" >"$copy" 2>/dev/null; then
    echo "$(stamp) $hash $branch: no ci/pin or ci/lib.sh at it, not started"
    continue
  fi
  echo "$(stamp) $hash $branch: run started"
  status=0
  bash "$copy" run "$hash" "$branch" </dev/null >"$root/target/ci/watch-$hash.txt" 2>&1 || status=$?
  rm -f "$copy"
  # A run that never loaded its pinned CI (a clone, a pin or a setting
  # failed) wrote no line of its own: its red `run` line here, once.
  if ((status == 2)); then
    where=$(mac_of)
    line run red "did not run: its ci/lib.sh refused it (target/ci/watch-$hash.txt)" || true
  fi
  echo "$(stamp) $hash $branch: run ended, exit $status"
  exit 0
done < <(git for-each-ref --sort=committerdate --format='%(objectname) %(refname)' refs/remotes/origin/)

# No run this pass: main's advisories, the day's first such pass alone,
# so a quiet main is audited between pushes. Its day written first (a
# failing audit waits for the next day), main's tip in a worktree of its
# own, the checkout's tree untouched; a line in the log, no mark.
day=$(date '+%Y-%m-%d')
daily=$root/target/ci/advisories-day.txt
if [[ $(cat "$daily" 2>/dev/null || true) != "$day" ]]; then
  echo "$day" >"$daily"
  hash=$(git rev-parse --short=8 "origin/$ci_main")
  branch=$ci_main
  where=$(mac_of)
  tree=$root/target/ci/advisories-main
  git worktree remove --force "$tree" 2>/dev/null || true
  if git worktree add -q --detach "$tree" "$hash" 2>/dev/null; then
    (cd "$tree" && advisories "$root/target/ci/advisories-$day.txt") || true
    git worktree remove --force "$tree" 2>/dev/null || true
  else
    echo "$(stamp) $hash $branch: no worktree for its advisories"
  fi
fi
