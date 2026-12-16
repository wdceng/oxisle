# shellcheck shell=bash
# shellcheck disable=SC2154 # the settings, read before it, and a line's parts, set by its caller
# What the runs share, loaded by the project's ci/lib.sh (templates/lib.sh)
# once its settings are read: a results line's parts and its way to the
# log, a hash's verdict (merge.sh reads it), nextest's summary read and the
# advisories' line. The caller sets `root`, the checkout's folder. The
# functions project scripts call are an API (README.md): a change to one is
# a new pinned version.

# This copy's folder: the pinned shared CI the scripts run from.
ci_home=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)

# Every setting the project's ci/settings.sh sets (templates/settings.sh
# names each and its readers); one unset stops the load with their names.
ci_settings='ci_name ci_shared_url ci_log_mac ci_log ci_run_mac ci_lane
  ci_app ci_app_sources ci_run_repo ci_run_origin ci_remote ci_main
  ci_check_target ci_wasm_package ci_wasm_features ci_e2e ci_lint_paths
  ci_shellcheck_skip ci_browser_paths ci_battery ci_carry_paths ci_npm
  ci_locks'
ci_unset=''
for ci_setting in $ci_settings; do
  [[ -n ${!ci_setting+x} ]] || ci_unset="$ci_unset $ci_setting"
done
if [[ -n $ci_unset ]]; then
  echo "ci/settings.sh: not set:$ci_unset (shared CI's templates/settings.sh names each)" >&2
  return 1
fi

# The date and time a line opens with.
stamp() {
  date '+%Y-%m-%d %H:%M'
}

# The Mac a line names, its chip read from the machine ("Apple M5 Pro" is
# M5); "-" where there is none to read.
mac_of() {
  local chip
  chip=$(sysctl -n machdep.cpu.brand_string 2>/dev/null || true)
  if [[ $chip =~ (M[0-9]+) ]]; then
    echo "${BASH_REMATCH[1]}"
  else
    echo "-"
  fi
}

# Whether this is the Mac run.sh runs on.
on_run_mac() {
  [[ $(mac_of) == "$ci_run_mac" ]]
}

# The branch a line names: CI_BRANCH, else the checkout's own, else "-"
# (a detached hash).
branch_of() {
  local branch=${CI_BRANCH:-$(git -C "$root" branch --show-current)}
  echo "${branch:--}"
}

# Whether a branch is one the runs and the merge take: a task's
# (e<N>t<M>…) or the instruction files' (claude-…).
is_task_branch() {
  [[ $1 =~ ^e[0-9]+t[0-9]+ || $1 =~ ^claude- ]]
}

# A Mac's ssh alias: its chip's name in lower case. Plain bash 3.2 too.
alias_of() {
  tr '[:upper:]' '[:lower:]' <<<"$1"
}

# Lines from stdin appended to the results log: here on the Mac that
# keeps it, over ssh from any other, never into a log of this Mac's own.
# One that does not get there is said and the run goes on.
to_log() {
  local log=${E2E_RESULTS_LOG:-$ci_log}
  if [[ $(mac_of) == "$ci_log_mac" ]]; then
    cat >>~/"$log"
  else
    # The log's path made here, quoted for the other side's shell.
    # shellcheck disable=SC2029
    ssh "$(alias_of "$ci_log_mac")" "cat >> ~/$(printf '%q' "$log")"
  fi || echo "the results log not reached: its lines are in this output" >&2
}

# A run's line, `line <run> <verdict> <what it counted>`, to this output
# and the log, in the one shape, and kept in `ci_said` for the hash's
# mark: the caller sets `hash`, `branch` and `where`; a red one sets `red`.
ci_said=''
line() {
  local text
  text="$(stamp) $hash $branch $1 $where $2: $3"
  # shellcheck disable=SC2034 # run.sh exits with it
  [[ $2 != red ]] || red=1
  ci_said="$ci_said$text"$'\n'
  echo "$text"
  echo "$text" | to_log
}

# The advisories of the tree in this folder (advisories.mjs, over the
# settings' ci_locks, npm's where ci_npm), its output kept in the file
# given, as a run's line: green while only accepted ones remain, else red
# with its ids or "no answer". run.sh's at each hash, watch.sh's on main
# daily.
advisories() {
  local out=$1 status=0 last
  CI_LOCKS=$ci_locks CI_NPM=$ci_npm node "$ci_home/advisories.mjs" >"$out" 2>&1 || status=$?
  last=$(tail -1 "$out")
  if ((status == 0)) && [[ $last == "green: "* ]]; then
    line advisories green "${last#green: }"
  elif [[ $last == "red: "* ]]; then
    line advisories red "${last#red: } ($out)"
  else
    line advisories red "no answer, exit $status ($out)"
  fi
}

# Whether a path from stdin, one a line, matches one of the globs given.
any_matches() {
  local file glob
  while read -r file; do
    for glob in "$@"; do
      # shellcheck disable=SC2254 # a glob of the settings', matched as one
      case $file in
        $glob) return 0 ;;
      esac
    done
  done
  return 1
}

# The paths from stdin, one a line, that match none of the globs given.
not_matching() {
  local file
  while read -r file; do
    [[ -z $file ]] || any_matches "$@" <<<"$file" || echo "$file"
  done
}

# The awk function that reads a run line's lane filter (`; filter <word>`,
# run.sh's lane line), "" where it names none: the one parse of it.
ci_filter_of='function filter_of(line) { return match(line, /; filter [^ ;]+/) ? substr(line, RSTART + 9, RLENGTH - 9) : "" }'

# A mark's run lines from stdin, an earlier run's first, each run kept by
# its part and its filter (`; filter <words>`): a later line of the same
# part and filter takes the earlier one's place, another filter's stays;
# in the order each part and filter first ran.
latest_lines() {
  awk "$ci_filter_of"' NF {
      key = $5 " " filter_of($0)
      if (!(key in text)) order[++n] = key
      text[key] = $0
    }
    END { for (i = 1; i <= n; i++) print text[order[i]] }'
}

# A hash's verdict, the first line of its mark (`git notes --ref=ci`, by
# run.sh): `green: …`, `red: …`, or `waiting: …` where its lane note's
# filter has not run; nothing where it has none.
verdict_of() {
  git -C "$root" notes --ref=ci show "$1" 2>/dev/null | head -1 || true
}

# The red line of a browser change run with no lane note: run.sh writes
# it, the watcher reads it.
lane_not_run='a browser change, its lane not run'

# Whether a hash's mark is red for its lane not run alone, and a lane note
# now names a filter: the watcher runs it once more.
lane_note_came() {
  local filter
  filter=$(git -C "$root" notes --ref=ci-lane show "$1" 2>/dev/null | head -1 || true)
  [[ -n $filter && $filter != none ]] || return 1
  git -C "$root" notes --ref=ci show "$1" 2>/dev/null | sed '1,/^$/d' |
    awk -v gone=" red: $lane_not_run" '$7 == "red:" { red = 1; if (!index($0, gone)) other = 1 }
      END { exit !(red && !other) }'
}

# A browser run's `== <lane>: …` lines in its output as "lane verdict
# counts", read from the checkout's root: green where the lane booted (its
# target/e2e/<lane>/boot.txt says so), ran tests and none failed; red
# where it did not boot (its summary may be the last run's), passed fewer
# than none, or did not run (no summary), the tests that failed named from
# its target/e2e/<lane>/nextest.txt. Judged on the Mac the lane ran on, in
# its checkout: anywhere else every lane reads "did not boot".
lane_lines() {
  local lane passed flaky failed counts boot_file names
  sed -nE 's/^== ([a-z0-9-]+): ((-?[0-9]+) passed, ([0-9]+) flaky, ([0-9]+) failed.*)$/\1 \3 \4 \5 \2/p; s/^== ([a-z0-9-]+): (did not run.*)$/\1 0 0 0 \2/p' "$1" |
    while read -r lane passed flaky failed counts; do
      boot_file=target/e2e/$lane/boot.txt
      if ! grep -qs '^booted' "$boot_file"; then
        echo "$lane red did not boot ($boot_file)"
      elif ((failed == 0 && passed >= 0 && passed + flaky > 0)); then
        echo "$lane green $counts"
      else
        names=$(failed_names "target/e2e/$lane/nextest.txt")
        echo "$lane red $counts${names:+; $names}"
      fi
    done
}

# The tests a nextest output names as failed after its summary (FAIL,
# TIMEOUT, a signal; `TRY 2 FAIL` where a lane retried it), comma-joined;
# nothing where there are none.
failed_names() {
  sed -n '/^ *Summary \[/,$p' "$1" 2>/dev/null |
    sed -nE 's/^ *(TRY [0-9]+ )?(FAIL|TIMEOUT|SIG[A-Z]+) \[[^]]*\] (\([^)]*\) )?//p' | sort -u | paste -sd, - || true
}

# nextest's last summary in a run's output as "passed flaky failed", a
# test that passed on its retry flaky alone; nothing where there is none.
# A run cut short ("12/40 tests run") counts the tests it never ran as
# failed, so it is never read green.
nextest_counts() {
  local line passed flaky failed
  line=$(grep -sE '^ *Summary \[' "$1" | tail -1 || true)
  [[ -n $line ]] || return 0
  passed=$(grep -oE '[0-9]+ passed' <<<"$line" | grep -oE '[0-9]+' || echo 0)
  flaky=$(grep -oE '[0-9]+ flaky' <<<"$line" | grep -oE '[0-9]+' || echo 0)
  failed=$(grep -oE '[0-9]+ (exec failed|failed|timed out)' <<<"$line" | grep -oE '^[0-9]+' | paste -sd+ - | bc || echo 0)
  if [[ $line =~ ([0-9]+)/([0-9]+)\ tests?\ run ]]; then
    failed=$((${failed:-0} + BASH_REMATCH[2] - BASH_REMATCH[1]))
  fi
  echo "$((passed - flaky)) $((flaky)) $((${failed:-0}))"
}

# A process and every process under it, stopped.
stop_tree() {
  local child
  for child in $(pgrep -P "$1" 2>/dev/null || true); do
    stop_tree "$child"
  done
  kill -TERM "$1" 2>/dev/null || true
}

# A run's step: the command run in the background and waited for, its pid
# in `stepping`, so the caller's exit trap stops it and what it started
# (`stop_tree`). Run in the foreground, a TERM to the script ran its trap
# only once the step ended, or stopped the step's first process alone,
# leaving a pipeline's others running.
stepping=
step() {
  "$@" &
  stepping=$!
  local status=0
  wait "$stepping" || status=$?
  stepping=
  return "$status"
}

# The step running, if any, stopped and waited for: for an exit trap.
stop_step() {
  if [[ -n $stepping ]]; then
    stop_tree "$stepping"
    wait "$stepping" 2>/dev/null || true
  fi
  stepping=
}

# A command given `$1` seconds: its own status, or 124 once it has run out
# of time and been stopped (macOS has no `timeout`). Every wait on a
# device's answer goes through it: a Simulator that never finishes booting
# or an emulator's hung `emu kill` would wait for good.
in_time() {
  local seconds=$1 waited=0 pid
  shift
  "$@" &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    if ((waited >= seconds * 2)); then
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      return 124
    fi
    sleep 0.5
    waited=$((waited + 1))
  done
  wait "$pid"
}

# The script running, run from this pinned copy: where it was started from
# another copy, the same script here takes its place, once. Called with
# the script's own path, made absolute before any `cd`, and its arguments.
ci_pinned_only() {
  local script=$1 self
  shift
  self=${script%/*}
  if [[ $self == "$ci_home" ]]; then
    # Not passed on: a run this one starts may be pinned elsewhere.
    unset CI_PINNED
    return 0
  fi
  if [[ -n ${CI_PINNED:-} ]]; then
    echo "${script##*/}: started from $self, pinned at $ci_home: not run" >&2
    exit 2
  fi
  CI_PINNED=1 exec bash "$ci_home/${script##*/}" "$@"
}
