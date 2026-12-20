#!/usr/bin/env bash
# The apps' lanes (docs/testing.md, "Browser tests"), shared CI's own
# command for them (xtask/src/main.rs, `own_command`), run through it:
#
#   cargo xtask lane app-android-17|app-ios-27|app-ipad-27 [cargo nextest's filter and flags]
#   cargo xtask lane apps [...]   (the three, one after another)
#
# Each app a debug build for the lane's site (src-tauri/app-for.sh), each
# on its platform's newest system alone, the lane named by its major
# (`app_systems` below; a new major renames its lane). `app-android-17`,
# the Android app on the Play image's emulator, its webview driven by the
# chromedriver of the webview's own version, which attaches to the running
# app; the system's side (what Android shows on top, its Back) through adb.
# `app-ios-27`, the iOS app on an iPhone Simulator of its own, driven by
# Appium's XCUITest driver, which starts it: its webview the page's
# context, the system's side the native one, WebDriverAgent on the lane's
# wda port (E2E_WDA_PORT). `app-ipad-27`, the same universal app on an iPad
# Simulator of its own, in the iPad's own layout, the same tests. Each runs
# the boot test and its app's own tests alone (e2e/tests/app.rs,
# app_ios.rs), which every browser lane leaves out. With
# E2E_APP_RELEASE=1, a lane on a release build, its starts and what R8 or a
# store's build could break alone, in target/e2e/<lane>-release/; run only
# when the maintainer calls the app lanes.
#
# The site, its Mailpit, the ports, the lane's hold and the summary are
# shared CI's words (`cargo xtask`, ci/shared/src/site.rs, lanes/); the
# app's build, its device, its starts and its driver are this script's.
# An app's lane runs alone (`alone`): its emulator or Simulator beside other
# devices stopped answering its driver. Android's beside one iOS lane at a
# time (`beside`), the iPhone's and the iPad's never together, each app
# built in its turn.

if ((BASH_VERSINFO[0] < 4)); then
  echo "e2e/apps.sh needs bash 4 or newer (Homebrew's), not $BASH_VERSION: run it from a login shell (zsh -l) or put /opt/homebrew/bin first in PATH" >&2
  exit 2
fi
set -euo pipefail
# The lanes' builds in the checkout's own target/, never a folder the
# caller's settings name.
unset CARGO_TARGET_DIR

browser=${1:?"usage: cargo xtask lane app-android-17|app-ios-27|app-ipad-27 [cargo nextest arguments]"}
shift
# An app's lane named by its system's major version (`app-ios-27`), `kind`
# its platform's lane with no number (`app-ios`).
kind=
app_system=
if [[ $browser =~ ^(app-android|app-ios|app-ipad)-([0-9]+)$ ]]; then
  kind=${BASH_REMATCH[1]}
  app_system=${BASH_REMATCH[2]}
fi
# The system each app's lane runs on, its platform's newest alone (the
# maintainer's call, 2026-12-09), the iOS Simulators' its runtime; the lane
# named by its major. A new major changes it here, in xtask/src/main.rs's
# table, in e2e/.config/nextest.toml's profiles and in tests/scripts.rs.
declare -A app_systems=([app-android]=17 [app-ios]=27.3 [app-ipad]=27.3)
app_lanes="app-android-${app_systems[app-android]%%.*} app-ios-${app_systems[app-ios]%%.*} app-ipad-${app_systems[app-ipad]%%.*}"
if [[ -z $kind || $app_system != "${app_systems[$kind]%%.*}" ]]; then
  echo "no app lane $browser: the apps' lanes are $app_lanes, each on its platform's newest system" >&2
  exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# Shared CI's binary (ci/lib.sh): its words, a step's stop, a command given
# its seconds.
# shellcheck source=ci/lib.sh
source "$root/ci/lib.sh"
e2e="$root/target/e2e"

# A command run as a step (shared CI's `step`), its process kept in
# `stepping` so the exit trap stops it: a foreground child gets no signal.
stepping=
run_step() {
  "$ci_bin" step -- "$@" &
  stepping=$!
  local status=0
  wait "$stepping" || status=$?
  stepping=
  return "$status"
}

# The lane's ports, shared CI's from its table.
read -r site smtp web driver_port wda_port < <("$ci_bin" lane-ports "$browser")
# The app's platform, the iPad's the iPhone's to the build and the install;
# WebDriverAgent's port an iOS app's alone.
app_platform=android
if [[ $kind != app-android ]]; then
  app_platform=ios
else
  wda_port=
fi
# An app's release build (E2E_APP_RELEASE=1, src-tauri/app-for.sh) keeps
# its files apart from its lane's debug run.
lane_name=$browser
if [[ ${E2E_APP_RELEASE:-} == 1 ]]; then
  lane_name+=-release
fi
lane="$e2e/$lane_name"
# The lane's boot, timed from here and said in its boot.txt: "booted" once
# its boot test passed, else "did not boot", whatever stopped it first.
booting=$SECONDS
mkdir -p "$lane"
# The last run's results too, so a lane stopped before its tests shows none.
rm -f "$lane/boot.txt" "$lane/boot-run.txt" "$lane/nextest.txt"
not_booted() {
  [[ -s $lane/boot.txt ]] || echo "did not boot $browser (target/e2e/$browser/run.txt)" >"$lane/boot.txt"
}
trap not_booted EXIT

# The lane's name held while it runs, so no other lane starts beside it nor
# it beside one (shared CI's `lane-hold`, `lane-beside`), and the site's
# build passes over it (E2E_HELD).
exec {hold}< <("$ci_bin" lane-hold "$browser" "$$")
read -r held <&"$hold" || held=
if [[ $held != held ]]; then
  echo "${held:-$browser is held by another run}" >&2
  exit 1
fi
export E2E_HELD="${E2E_HELD:+$E2E_HELD }$browser"
"$ci_bin" lane-beside "$browser"

# The device, by shared CI's table: `simulator <name>` or `emulator <avd>
# <port>`, its variable naming another.
read -r device_kind device_rest < <("$ci_bin" lane-device "$browser")
case $device_kind in
  simulator) device_name=$device_rest ;;
  emulator) read -r avd emulator_port <<<"$device_rest" ;;
  *)
    echo "no device for $browser in xtask/src/main.rs" >&2
    exit 1
    ;;
esac
android_sdk=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
adb="$android_sdk/platform-tools/adb"
device=
# Appium with its XCUITest driver (docs/prerequisites.md), on the loopback
# alone; the Android app's driver is its webview's, known once it booted.
driver=()
if [[ $app_platform == ios ]]; then
  driver=(appium server --address 127.0.0.1 --port "$driver_port")
  if ! command -v appium >/dev/null; then
    echo "no driver at appium (docs/prerequisites.md)" >&2
    exit 1
  fi
fi
# The app's id, Android's package and the iOS bundle id
# (src-tauri/tauri.conf.json), which the drivers attach to or start
# (e2e/src/browser.rs) and adb starts.
app_id=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["identifier"])' "$root/src-tauri/tauri.conf.json")

# The app built for the lane's site on `platform` (src-tauri/app-for.sh),
# its path printed. One app build at a time (shared CI's `lane-turn`), the
# lanes beside each other waiting their turn: the build's own process holds
# it, so it goes with the build. The build runs as a process of the lane's
# own, its id in the lane's `app-build.pid`, so a lane stopped mid-build
# stops it too (`stop`), never leaving it to write into the next lane's
# build.
built() {
  (
    # This subshell's own id, the build's once it execs: read here, since
    # inside `<(…)` it would be that substitution's.
    build_pid=$BASHPID
    exec {turn}< <("$ci_bin" lane-turn app-build "$build_pid")
    read -r said <&"$turn" || said=
    if [[ $said != held ]]; then
      echo "the app build's turn was not taken: ${said:-stopped}" >&2
      exit 1
    fi
    exec "$root/src-tauri/app-for.sh" "$1" "http://localhost:$site"
  ) >"$lane/app-path.txt" &
  echo "$!" >"$lane/app-build.pid"
  # Its status returned by hand: inside the caller's `$(…) ||`, errexit is
  # off, and a failed build would read as built.
  local status=0
  wait "$!" || status=$?
  rm -f "$lane/app-build.pid"
  ((status == 0)) || return "$status"
  cat "$lane/app-path.txt"
}

# The app started twice before the tests, as a person's update and a new
# phone's first launch: over the last green build kept here, then fresh,
# each watched 10 s, what came of it a line in the lane's started.txt,
# which the lane's own test reads (e2e/tests/app.rs, app_ios.rs,
# `the_app_starts_over_its_last_build_and_fresh`). The build is kept where
# the lane ends green, under the lane's own name.
kept="$e2e/kept/$kind"
built_app=
started() {
  echo "$1" >>"$lane/started.txt"
}

# The iOS app installed, five tries: just after its boot the Simulator's
# service once answered "(ipc/mig) server died".
ios_install() {
  local try said
  for try in 1 2 3 4 5; do
    said=$(xcrun simctl install "$device" "$1" 2>&1) && return 0
    if ((try == 5)); then
      echo "the iOS app would not install on $device_name: $(tail -1 <<<"$said")" >&2
      exit 1
    fi
    sleep 5
  done
}

# The iOS app launched and watched for 10 s, then ended; `1` says which
# start. A crash report of its own since the launch, or no process left.
ios_watch() {
  local what=$1 exe mark="$lane/started.mark" crash running
  exe=$(/usr/libexec/PlistBuddy -c 'Print CFBundleExecutable' "$built_app/Info.plist")
  touch "$mark"
  xcrun simctl launch "$device" "$app_id" >/dev/null 2>&1 || true
  sleep 10
  crash=$(find "$HOME/Library/Logs/DiagnosticReports" -newer "$mark" -name "$exe*" 2>/dev/null | head -1 || true)
  running=$(xcrun simctl spawn "$device" launchctl list 2>/dev/null |
    awk -v id="UIKitApplication:$app_id" 'index($3, id) == 1 && $1 ~ /^[0-9]+$/ { print $1 }' || true)
  if [[ -n $crash ]]; then
    started "$what: crashed ($crash)"
  elif [[ -z $running ]]; then
    started "$what: did not stay up"
  else
    started "$what: started"
  fi
  xcrun simctl terminate "$device" "$app_id" 2>/dev/null || true
}

# The iOS app over the last green build, then fresh, its data gone between.
ios_start_over() {
  xcrun simctl uninstall "$device" "$app_id" 2>/dev/null || true
  local earlier
  earlier=$(find "$kept" -maxdepth 1 -name '*.app' 2>/dev/null | head -1 || true)
  if [[ -n $earlier ]]; then
    ios_install "$earlier"
    ios_watch "the last green build"
    ios_install "$built_app"
    ios_watch "over the last green build"
    xcrun simctl uninstall "$device" "$app_id" 2>/dev/null || true
  else
    started "the last green build: none kept yet"
  fi
  ios_install "$built_app"
  ios_watch "fresh install"
}

# The Android app's processes' ids just before and after its last install
# (`android_install`).
pids_before_install=
pids_after_install=

# The Android app's processes' ids, as `pidof` says them; empty where none
# runs.
android_pids() {
  "$adb" -s "$device" shell pidof "$app_id" 2>/dev/null | tr -d '\r' || true
}

# The process a crash buffer's line `1` names ("pid 1234 (…)", "pid: 1234,",
# "PID: 1234"); empty where it names none.
crash_pid() {
  local named='(^|[^A-Za-z])(pid|PID):? ([0-9]+)'
  if [[ $1 =~ $named ]]; then
    echo "${BASH_REMATCH[3]}"
  fi
}

# Android's own start after an install that ended the app running, waited
# for before the lane's (`1` says which start): an update ends the app in
# front and Android may start its activity again itself, and a start beside
# it made a second MainActivity. Up to 5 s for the app's activity resumed.
android_own_start() {
  local said until=$((SECONDS + 5))
  [[ -n $pids_before_install ]] || return 0
  while ((SECONDS < until)); do
    # Read whole, never piped into `grep -q`, whose closed pipe could end
    # adb under pipefail.
    said=$("$adb" -s "$device" shell dumpsys activity activities 2>/dev/null || true)
    if grep -q "ResumedActivity.*$app_id/" <<<"$said"; then
      started "Android started the app again itself after the install ($1), the lane's start waited for it"
      return 0
    fi
    sleep 0.25
  done
}

# The Android app installed over what is there, five tries: a fresh
# emulator's package service answers late.
android_install() {
  local try said
  pids_before_install=$(android_pids)
  for try in 1 2 3 4 5; do
    if said=$("$adb" -s "$device" install -r "$1" 2>&1); then
      pids_after_install=$(android_pids)
      return 0
    fi
    if ((try == 5)); then
      echo "the app would not install on $avd: $(tail -1 <<<"$said")" >&2
      exit 1
    fi
    sleep 5
  done
}

# The Android app launched and watched for 10 s, its crashes read from the
# crash buffer (a native one, the Rust library's abort, too); `1` says which
# start. A crash is the start's unless its line names a process that ran
# before the install, which the install ended: said on a line of its own,
# never charged to the start. The start stays up while a process it made
# runs 10 s on. Whatever went wrong keeps the crash buffer and the
# processes' ids in why-<start>.txt.
android_watch() {
  local what=$1 slug=${1// /-} before after now crashes line pid
  local earlier=" $pids_before_install " made='' stayed='' charged='' theirs=''
  "$adb" -s "$device" logcat -b crash -c 2>/dev/null || true
  android_own_start "$what"
  before=$(android_pids)
  "$adb" -s "$device" shell am start -W -n "$app_id/.MainActivity" >/dev/null
  after=$(android_pids)
  for pid in $after; do
    [[ $earlier == *" $pid "* ]] || made+="$pid "
  done
  sleep 10
  now=$(android_pids)
  for pid in $made; do
    [[ " $now " == *" $pid "* ]] && stayed+="$pid "
  done
  # No process to follow (it ended before `pidof`): any of the app's.
  [[ -z $made ]] && stayed=$now
  # Read whole first (`android_own_start`).
  crashes=$("$adb" -s "$device" logcat -b crash -d 2>/dev/null || true)
  while IFS= read -r line; do
    [[ $line == *"$app_id"* ]] || continue
    pid=$(crash_pid "$line")
    if [[ -n $pid && $earlier == *" $pid "* ]]; then
      [[ -n $theirs ]] || theirs=$line
    elif [[ -z $charged ]]; then
      charged=$line
    fi
  done <<<"$crashes"
  local ids="before the install: ${pids_before_install:-none}; after it: ${pids_after_install:-none}; before the start: ${before:-none}; after it: ${after:-none}; 10 s on: ${now:-none}"
  if [[ -n $theirs ]]; then
    started "an earlier process's crash, not the start's ($what): $theirs"
  fi
  if [[ -n $charged ]]; then
    started "$what: crashed ($charged; why-$slug.txt)"
  elif [[ -z $stayed ]]; then
    started "$what: did not stay up ($ids; why-$slug.txt)"
  else
    started "$what: started"
  fi
  if [[ -n $theirs || -n $charged || -z $stayed ]]; then
    printf '%s\n\n%s\n' "$ids" "$crashes" >"$lane/why-$slug.txt"
  fi
}

# What the lane started, stopped by `stop`.
pids=()
emulator_pid=

# The app built, its device booted and the app started on it, `device` its
# id, the Simulator's UDID or the emulator's adb serial; for Android, the
# chromedriver of its webview's version (`CHROMEDRIVER_ANDROID` to name
# another).
start_device() {
  if [[ $app_platform == ios ]]; then
    # The iOS app built for the lane's site first, while nothing waits on it
    # (a few minutes; its log in src-tauri/target), installed once the
    # Simulator is up, started by the session.
    built_app=$(built ios) || {
      echo "the iOS app's build failed (src-tauri/target/app-build-ios.log)" >&2
      exit 1
    }
    local runtime=${E2E_IOS:-${app_systems[$kind]}}
    device=$(xcrun simctl list devices -j | python3 -I -c '
import json, sys
runtime, name = sys.argv[1], sys.argv[2]
key = "com.apple.CoreSimulator.SimRuntime.iOS-" + runtime.replace(".", "-")
found = [d["udid"] for d in json.load(sys.stdin)["devices"].get(key, []) if d["name"] == name and d["isAvailable"]]
print(found[0] if found else "")' "$runtime" "$device_name")
    if [[ -z $device ]]; then
      echo "no $device_name on the iOS $runtime Simulator (docs/prerequisites.md, the devices)" >&2
      exit 1
    fi
    local said
    said=$(xcrun simctl boot "$device" 2>&1) || true
    # Booted within three minutes, or the lane stops; once more after the
    # Simulator service starts afresh, only where the runtime was not found
    # (after a Mac's restart the service can come up before the iOS image
    # is mounted).
    if ! said+=$("$ci_bin" in-time 180 -- xcrun simctl bootstatus "$device" -b 2>&1); then
      if [[ $said != *"code=401"* && $said != *"runtime profile not found"* ]]; then
        echo "the $device_name Simulator did not boot: $(tail -3 <<<"$said")" >&2
        exit 1
      fi
      echo "the $device_name Simulator did not boot, its runtime not found; the Simulator service restarted, booting again" >&2
      killall -9 com.apple.CoreSimulator.CoreSimulatorService 2>/dev/null || true
      sleep 3
      xcrun simctl boot "$device" 2>/dev/null || true
      if ! "$ci_bin" in-time 180 -- xcrun simctl bootstatus "$device" -b >/dev/null 2>&1; then
        echo "the $device_name Simulator did not boot" >&2
        exit 1
      fi
    fi
    ios_start_over
    return 0
  fi
  if [[ ! -d $HOME/.android/avd/$avd.avd ]]; then
    echo "no Android emulator $avd (docs/prerequisites.md, the devices)" >&2
    exit 1
  fi
  device=emulator-$emulator_port
  # The app built for the lane's site first, while nothing waits on it (2 to
  # 3 minutes; its log in src-tauri/target).
  local apk
  apk=$(built android) || {
    echo "the app's build failed (src-tauri/target/app-build-android.log)" >&2
    exit 1
  }
  # In software: on the Mac's GPU with no window the app's webview found no
  # OpenGL ES context and the app died at its first page ("Chrome runs only
  # on top of OpenGL ES"), where the browser lanes' Chrome draws there.
  local gpu=${E2E_EMULATOR_GPU:-swiftshader_indirect}
  # The adb server started again under the lane's open-files limit where no
  # device is on it: a server a shell at 256 started keeps 256 for good.
  if grep -qE $'\t(device|offline|unauthorized)$' < <("$adb" devices 2>/dev/null); then
    echo "the adb server kept as found, a device on it" >&2
  else
    "$adb" kill-server >/dev/null 2>&1 || true
    "$adb" start-server >/dev/null 2>&1 || true
  fi
  # No window, no audio, a cold boot, Vulkan off (MoltenVK crashed it).
  "$android_sdk/emulator/emulator" -avd "$avd" -port "$emulator_port" \
    -no-window -no-audio -no-boot-anim -no-snapshot -gpu "$gpu" -feature -Vulkan >"$lane/emulator.log" 2>&1 &
  emulator_pid=$!
  pids+=($!)
  local waited=0
  until [[ $("$adb" -s "$device" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r') == 1 ]]; do
    # Gone, or not up in three minutes: an emulator that exits at once (its
    # AVD already running) is not waited for.
    if ((waited >= 180)) || ! kill -0 "$emulator_pid" 2>/dev/null; then
      echo "the $avd emulator did not boot; $lane/emulator.log:" >&2
      tail -20 "$lane/emulator.log" >&2
      exit 1
    fi
    sleep 2
    waited=$((waited + 2))
  done
  # The emulator's localhost is its own: the lane's port reversed to the
  # Mac's, so the app reaches the site at the same address.
  "$adb" -s "$device" reverse "tcp:$site" "tcp:$site" >/dev/null
  # The webview's version, whose Chromium the driver must match, as new as
  # the Play Store makes it, then held for the run: the Play Store on, the
  # webview watched until its version holds 30 s (90 s at most), then off.
  local engine=com.google.android.webview chrome
  chrome=$(grep -m1 -o 'versionName=[0-9]*' < <("$adb" -s "$device" shell dumpsys package "$engine") | cut -d= -f2)
  "$adb" -s "$device" shell pm enable com.android.vending >/dev/null 2>&1 || true
  local held_for=0 watched=0 now
  while ((held_for < 30 && watched < 90)); do
    sleep 5
    watched=$((watched + 5))
    now=$(grep -m1 -o 'versionName=[0-9]*' < <("$adb" -s "$device" shell dumpsys package "$engine") | cut -d= -f2 || true)
    if [[ -z $now ]]; then
      held_for=0
    elif [[ $now == "$chrome" ]]; then
      held_for=$((held_for + 5))
    else
      echo "$avd's $engine moved from $chrome to $now as it booted" >&2
      chrome=$now
      held_for=0
    fi
  done
  "$adb" -s "$device" shell pm disable-user --user 0 com.android.vending >/dev/null 2>&1 || true
  # A fresh boot says it is done a moment before its package manager takes
  # an install: its answer waited for, each install tried five times. The
  # app taken off first: one signed by another Mac's debug key refuses an
  # install over it, and every run starts with the app's data fresh.
  # Started over the last green build, then fresh, left on its start page.
  for _ in $(seq 1 30); do
    grep -q '^package:' < <("$adb" -s "$device" shell pm path android 2>/dev/null) && break
    sleep 2
  done
  built_app=$apk
  "$adb" -s "$device" uninstall "$app_id" >/dev/null 2>&1 || true
  local earlier
  earlier=$(find "$kept" -maxdepth 1 -name '*.apk' 2>/dev/null | head -1 || true)
  if [[ -n $earlier ]]; then
    android_install "$earlier"
    android_watch "the last green build"
    android_install "$apk"
    android_watch "over the last green build"
    "$adb" -s "$device" uninstall "$app_id" >/dev/null 2>&1 || true
  else
    started "the last green build: none kept yet"
  fi
  android_install "$apk"
  "$adb" -s "$device" shell svc power stayon true
  android_watch "fresh install"
  local chromedriver=${CHROMEDRIVER_ANDROID:-$HOME/Library/Caches/chromedriver-android/$chrome/chromedriver-mac-arm64/chromedriver}
  # A new webview brings its own driver, fetched by shared CI.
  if [[ ! -x $chromedriver && -z ${CHROMEDRIVER_ANDROID:-} ]]; then
    "$ci_bin" fetch-chromedriver "$chrome" "$HOME/Library/Caches/chromedriver-android/$chrome" || true
  fi
  if [[ ! -x $chromedriver ]]; then
    echo "chromedriver $chrome for the emulator's $engine is missing: $chromedriver (docs/prerequisites.md, the devices)" >&2
    exit 1
  fi
  driver=("$chromedriver" --port="$driver_port")
}

# The lane's emulator crashed during the run: said with the crash's top
# frame and its report, by its process or its parent, since the lane's seed
# (shared CI's `emulator-crashes`, as its own lanes' crash.txt).
emulator_crash() {
  [[ -n $emulator_pid ]] || return 0
  "$ci_bin" emulator-crashes "${lane#"$root"/}" "$emulator_pid"
}

# Shut the lane's device down.
stop_device() {
  [[ -n $device ]] || return 0
  if [[ $app_platform == ios ]]; then
    # WebDriverAgent, which Appium keeps between sessions and leaves behind
    # when it stops, ended before its Simulator, and waited for: left, it
    # held the Simulator up, and ending as the Simulator went down, it
    # booted it again.
    local wda="xcodebuild .*-destination id=$device .*APPIUM_XCODEBUILD_WDA_MARKER"
    pkill -f "$wda" 2>/dev/null || true
    for _ in {1..20}; do
      pgrep -f "$wda" >/dev/null || break
      sleep 0.5
    done
    xcrun simctl shutdown "$device" 2>/dev/null || true
    return 0
  fi
  # The emulator asked to stop within 20 s, then ended by its own process
  # (`stop`): an `emu kill` that hung held the Mac's one adb server.
  "$adb" -s "$device" emu kill >/dev/null 2>&1 &
  local asking=$!
  for _ in {1..20}; do
    kill -0 "$asking" 2>/dev/null || break
    sleep 1
  done
  kill "$asking" 2>/dev/null || true
  wait "$asking" 2>/dev/null || true
}

"$ci_bin" ports-free "$site" "$driver_port" "$smtp" "$web" ${wda_port:+"$wda_port"}

if [[ -z ${E2E_BUILT:-} ]]; then
  "$ci_bin" site-build
  # The boot timed from here, not counting the build.
  booting=$SECONDS
fi

# A fresh lane: the pages a failed test left, the skipped tests, the
# broken lane's mark, its counts, the tests it never ran, the engine and
# the starts (e2e/src/session.rs), one run's never naming the next's.
rm -f "$lane/skipped.txt" "$lane/no-session" "$lane/no-session.txt" "$lane/session-failures" \
  "$lane/hung-sessions" "$lane/not-run.txt" "$lane/engine.txt" "$lane/started.txt" "$lane"/why-*.txt
rm -rf "$lane/failures"

# The lane's tests each a `run_step`, so a lane stopped by TERM ends them
# too; a foreground child gets no signal and would run on.
driver_pid=
stop() {
  if [[ -n $stepping ]]; then
    "$ci_bin" stop-tree "$stepping"
    wait "$stepping" 2>/dev/null || true
  fi
  # The driver with what it started.
  [[ -z $driver_pid ]] || "$ci_bin" stop-tree "$driver_pid"
  # An app's build the lane started.
  if [[ -f $lane/app-build.pid ]]; then
    "$ci_bin" stop-tree "$(cat "$lane/app-build.pid")"
    rm -f "$lane/app-build.pid"
  fi
  stop_device
  local pid
  for pid in "${pids[@]}"; do
    kill -CONT "$pid" 2>/dev/null || true
    kill "$pid" 2>/dev/null || true
  done
  # Each by its id: the lane's hold waits for this script to end, and a
  # bare `wait` could wait on it.
  for pid in "${pids[@]}"; do
    wait "$pid" 2>/dev/null || true
  done
  # This trap took `not_booted`'s place.
  not_booted
}
trap stop EXIT
# A TERM or a Ctrl-C runs it too: bash runs no EXIT trap on a signal it
# does not trap.
trap 'exit 143' INT TERM

# The site: a fresh database, then Mailpit and the server until `stop`
# (shared CI's `site-seed`, `site-serve`); the server's id in server.pid,
# which the iOS app's start page test pauses as a site that's down
# (e2e/src/device_ios.rs).
export E2E_PORT=$site E2E_SMTP_PORT=$smtp E2E_LANE_DIR=${lane#"$root"/}
"$ci_bin" site-seed "$E2E_LANE_DIR"
"$ci_bin" site-serve "$E2E_LANE_DIR" "$smtp" "$web" &
pids+=($!)
start_device
"${driver[@]}" >"$lane/driver.log" 2>&1 &
driver_pid=$!
pids+=($!)
"$ci_bin" site-up "$E2E_LANE_DIR" "$site" "$driver_port"

export E2E_BROWSER=$browser E2E_BASE="http://localhost:$site" E2E_DRIVER="http://localhost:$driver_port" \
  E2E_DIR=$lane E2E_DEVICE=$device E2E_ADB=$adb E2E_APP=$app_id \
  E2E_MAILPIT="http://localhost:$web" E2E_WDA_PORT=$wda_port

# The boot test alone (e2e/tests/boot.rs), nextest's own second try.
if run_step cargo nextest run --manifest-path e2e/Cargo.toml --profile "$browser" \
  -E 'test(=boot::the_lane_opens_its_home_page)' >"$lane/boot-run.txt" 2>&1; then
  echo "booted $browser in $((SECONDS - booting)) s" | tee "$lane/boot.txt"
else
  why=$(grep -A1 -m1 'panicked at' "$lane/boot-run.txt" | tail -1 | sed -E 's/^ +//' | cut -c1-200 || true)
  echo "did not boot $browser: ${why:-see target/e2e/$lane_name/boot-run.txt}" | tee "$lane/boot.txt" >&2
  exit 1
fi

# The app's own tests alone, which the browsers' lanes leave out; a
# caller's filter narrowed to them: the browsers' tests ran inside the
# app, where no second tab or page header of the site's stands.
own='test(/^app_ios::/)'
[[ $app_platform == android ]] && own='test(/^app::/)'
# An app's release build runs what R8 or a store's build could break: its
# starts, the site from the start page, another site's link through the
# opener, and on Android the in-page scripts' JNI call (the bars' room, the
# bold text), the renderer's guard and Back (proguard-rules.pro).
release_tests='the_app_starts_over_its_last_build_and_fresh|the_app_opens_the_site_from_its_start_page'
android_release_tests='another_sites_link_goes_to_the_system_and_the_app_stays|the_page_stays_clear_of_the_bars|a_bold_text_change_keeps_the_page|the_app_survives_its_renderers_crash|back_goes_to_the_page_before_then_the_app_to_the_background'
ios_release_tests='another_sites_link_goes_to_safari_and_the_app_stays'
filter=()
if (($# == 0)) && [[ $lane_name == *-release ]]; then
  case $app_platform in
    android) filter=(-E "test(/^app::(${release_tests}|${android_release_tests})\$/)") ;;
    ios) filter=(-E "test(/^app_ios::(${release_tests}|${ios_release_tests})\$/)") ;;
  esac
elif (($# == 0)); then
  filter=(-E "$own")
else
  # Each filterset gets the app's prefix; a name alone gets it as a
  # filterset of its own, which nextest ANDs with the names.
  given=()
  narrowed=
  while (($#)); do
    case $1 in
      -E | --filterset)
        if (($# >= 2)); then
          given+=("$1" "($2) and $own")
          narrowed=1
          shift 2
          continue
        fi
        ;;
      --filterset=*)
        given+=("--filterset=(${1#--filterset=}) and $own")
        narrowed=1
        shift
        continue
        ;;
      -E=*)
        given+=("-E=(${1#-E=}) and $own")
        narrowed=1
        shift
        continue
        ;;
    esac
    given+=("$1")
    shift
  done
  set -- "${given[@]}"
  [[ -n $narrowed ]] || filter=(-E "$own")
fi
# The lane's tests, their output kept as they run: one program for the
# step, so the pipe runs in a bash of its own.
failed=0
# shellcheck disable=SC2016 # expanded by that bash, from its arguments
run_step bash -c 'set -o pipefail; cargo nextest run --manifest-path e2e/Cargo.toml --profile "$1" "${@:3}" 2>&1 | tee "$2"' \
  lane-tests "$browser" "$lane/nextest.txt" ${filter[@]+"${filter[@]}"} "$@" || failed=1
emulator_crash

echo
"$ci_bin" lane-summary "$lane_name"

# An app's starts judged here as well as by its test, which a filtered run
# leaves out: the new build's own two, over the kept one and fresh. A kept
# build that no longer starts itself is said and dropped, never held
# against the new one.
if grep -qE '^(over the last green build|fresh install): (crashed|did not stay up)' "$lane/started.txt" 2>/dev/null ||
  ! grep -qx 'fresh install: started' "$lane/started.txt" 2>/dev/null; then
  echo "   STARTS: the app crashed or went away ($lane/started.txt):"
  sed 's/^/     /' "$lane/started.txt" 2>/dev/null || true
  failed=1
fi
if grep -qE '^the last green build: (crashed|did not stay up)' "$lane/started.txt" 2>/dev/null; then
  echo "   the kept build no longer starts; dropped: $kept"
  rm -rf "$kept"
fi

# An app's lane green, all its tests run: its build kept, the next run's
# start over it. A filtered run and a release build keep nothing: a dozen
# tests are no green build.
if ((failed == 0 && $# == 0)) && [[ $lane_name == "$browser" ]]; then
  rm -rf "$kept" && mkdir -p "$kept" && cp -R "$built_app" "$kept/"
fi
exit "$failed"
