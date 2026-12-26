# Shared CI

The CI every project runs its commits with: one Rust library here, run by a small `xtask` in each project, pinned by cargo's `rev` and lock. The move from the sh version: `docs/changes/2026-12-17-rust-shared-ci.md`.

| File | Job |
|---|---|
| `Cargo.toml`, `src/` | the library each project's xtask pins; each word's rules in its file's header |
| `templates/xtask/` | the project's files: `Cargo.toml`, `src/main.rs`, `config.toml` |
| `xtask/` | this repo's own CI, pinned to its last tag |
| `tests/` | the tests, run here alone; a project runs none of them |

## How a project pins

| Project file | Holds |
|---|---|
| `xtask/Cargo.toml` | `templates/xtask/Cargo.toml`: `shared-ci` by `git` and `rev` (the full hash of a tag), a workspace of its own |
| `xtask/Cargo.lock` | the pin, locked; listed in the settings' `locks` |
| `xtask/src/main.rs` | `templates/xtask/src/main.rs`: the project's `Settings`, every field set (`src/settings.rs` says what each is) |
| `.cargo/config.toml` | `templates/xtask/config.toml`'s two tables: the `xtask` alias, git by its command line |

- **A hash, never a tag:** a tag can move, a hash cannot; the tag goes in a comment beside it.
- **The pin is the lock's:** every build is `--locked`, so a new `rev` needs its lock moved too.
- **Each job by its own pin (the hop):** `run <hash>` builds that hash's own xtask once, keeps it in `target/ci/bin/`, and runs it in its place; `watch` and `merge` run main's; `check` the working tree's. What a hash left in `target/ci` (its xtask, its run's folder, the watcher's output) goes after two weeks, at the next build (from `v1.42.0`).
- **Every setting is set, none has a default:** a field a new version adds stops the build until the project sets it.
- **Private repo over ssh:** the pin's URL is `ssh://`; each Mac's own key fetches it.

The lock moved to a new `rev` in `xtask/Cargo.toml`; prints the package it updated:

```bash
cargo update --manifest-path xtask/Cargo.toml -p shared-ci
```

## Commands

From the project's root. A word whose setting the project does not have names it and exits 2 (every word, from `v1.42.0`). The words, each with its line; exits 2:

```bash
cargo xtask
```

### The watch loop

From `v1.37.0`: this project's old loop stopped (its binary and cargo-leptos on the `site-addr` and `reload-port` ports of the root Cargo.toml, nothing else), then `cargo leptos watch -- start`, `--split` where `release.split`. Prints how many old processes it stopped:

```bash
cargo xtask dev
```

The same, reachable from the phones on the LAN (`BINDING=0.0.0.0`):

```bash
cargo xtask dev --lan
```

### The checks

Before a commit, by the working tree's xtask: fmt, clippy on both halves, and the browser tests', the app's, the xtask's fmt (a workspace of its own, from `v1.24.0`; its clippy and tests too, from `v1.42.0`), the lint and shellcheck where their files changed; first, no script and no shortcut (below). Prints the checks that ran, or the first red one:

```bash
cargo xtask check
```

- **No script** (from `v1.40.0`, `scripts`): every file tracked or new that is a script (`.sh`, `.bash`, `.zsh`, `.fish`, `.py`, `.rb`, `.pl`, `.ps1`, `.bat`, `.cmd`, a `#!` first line but Rust's `#![`, a `.swift` outside a Swift package and an Xcode project's folder) is red at `scripts`; write it in Rust, list it in `scripts.allowed` (Gradle's `gradlew`), or, where `scripts.kept`, keep it with a line `# shell kept: <why>`.
- **No shortcut in Swift or Kotlin** (from `v1.47.0`), in every tracked or new `.swift`, `.kt` and `.kts` but Tauri's own `gen/android/buildSrc/`, red at `shortcuts` before any build; no setting:
  - Refused in the apps' code, allowed in tests (a folder named `…Tests`, Gradle's `src/test` and `src/androidTest`): Swift's `x!`, `as!`, `try!`, `T!` and `unsafelyUnwrapped`, Kotlin's `!!`. A function's parameter may be a `T!`, as Apple's own are (`WKNavigation!`).
  - Refused everywhere: a `swift-format-ignore` comment, a `.swift-format-ignore` file beside or above a Swift file.
  - With `// shortcut kept: <why>` on the line right above, one a word: `@unchecked Sendable`, `nonisolated(unsafe)`, `unowned(unsafe)`, `unsafeBitCast`, `@preconcurrency`, `assumeIsolated`, `@diagnose`, the word `Suppress` wherever it stands but a plain import (several on one declaration in one `@Suppress("A", "B")`), `@SuppressLint`, `@SuppressWarnings`, `noinspection`, `ktlint-disable`.

### The runs at a hash

In the run Mac's checkout: the checks above again, the suite, the browser half's tests, the lint, the app's tests, the advisories and the lane, each a line in the results log, the verdict a git note on the hash (`refs/notes/ci`). Exits 1 where red; the flags (`--app`, `--lane`, `--carried-from`) in `src/run.rs`'s header:

```bash
cargo xtask run <hash> <branch>
```

- **The checks again** (from `v1.49.0`), so no commit merges unchecked: the `check` line, first, on the commit's own files and locks (`--locked`), every check run whatever the one before found, a red one's output in `target/ci/<hash>/check-<check>.txt`. The JS and CSS lint keeps its own line.
- **The browser half's tests** (from `v1.25.0`, `Settings.wasm_tests`): the named crates' `wasm_bindgen_test`s, built for wasm32 with `wasm_features`, run in headless Chrome, their `wasm` line. The runner is `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER` where set, else cargo-leptos's download at the lock's wasm-bindgen, else fetched once into `~/Library/Caches/shared-ci/`; chromedriver as the Chrome lane's (`CHROMEDRIVER`, else fetched for the installed Chrome). `wasm_tests: &[]` for none.
- **The phones' unit tests** (from `v1.36.0`, `Tauri.units`): with the app's tests, Swift's by `xcodebuild test` on the named Simulator (`ios-unit`) and Kotlin's by the Gradle task in `gen/android` on the app's Java and SDK (`android-unit`), after the app's Android build in its `app-build` turn, which alone writes wry's Kotlin they compile against (from `v1.36.1`), each counted from Xcode's summary or Gradle's JUnit results, an earlier build's results removed first. `Units { ios: None, android: None }` for none.
- **The native apps** (from `v1.38.0`, `native`): SwiftUI and Compose apps beside the site. Where a path in `Native.paths` changed (or on `--app`), a run takes their unit tests by the same runs, from the root (`native-ios-unit`, `native-android-unit`), and `check` their lint (`swift format lint --strict -r`, `ktlint`; `brew install ktlint`). `native: None` for none.
- **The native apps' lanes** (from `v1.39.0`, `Native.lanes`): app lanes (`Lanes.apps`, in `appium`) that build the debug app (Xcode's scheme for the Simulator, Gradle's `assembleDebug`) in the build turn in place of the Tauri app's, install and start it over as an app lane does, boot by `Native.boot_test`, and run their module under Appium, on the emulator too (UiAutomator2). The tests start the app with the site's address themselves.
- **Two runs at a time a Mac** (from `v1.50.0`), whatever their projects: a run takes one of its two turns once its hash is checked out, a bar and the full run both; the next waits, `waiting for a turn on <Mac> (<whose>)`. What they start has theirs; a lane by hand and a carry take none. The locks are in `~/Library/Caches/shared-ci/turns/`, freed however their holder ends. A project pinned to an older tag takes none.
- **A run never moves the tree under a lane** (from `v1.42.0`): it waits while a lane, a bar, the full run, the scan or the pictures work in its checkout (`waiting for <names>, running in this checkout`), and the watcher starts nothing there. A checkout that moved while a run tested it is one red `run` line, the hash unmarked.
- **A step has an hour, the lane three** (from `v1.42.0`): past it the step is stopped and red, the rest still run, so a hung test never holds the checkout. A stopped lane gets its TERM alone first, and a minute to stop its own driver and device. The Swift unit tests claim their Simulator as a lane does.
- **A hash whose `.cargo` or toolchain file is not main's** (from `v1.42.0`) leaves the run checkout on main at its end, since cargo reads both from the folder it starts in.
- **The lock as committed** (from `v1.42.0`): the suite, the app's tests and the browser half's run with `--locked`, so a `Cargo.lock` that does not fit its manifests is red.
- **A filter is one word** (from `v1.42.0`): `push` and `run` refuse a `--lane` with a space or a `;`. `--lane none` on a browser change whose note names tests leaves the hash waiting, `--lane all` covers any note; `--lane`, `--app` or `--no-app` beside `--carried-from` is a wrong call.
- **A run's branch is fetched first where its hash is missing** (from `v1.37.0`): before the hop to the hash's own xtask, so a run by hand is one line.
- **A run started in the project's folder runs in the run checkout** (from `v1.37.0`): `~/<run_repo>` where it is a repo on this Mac, so the project's folder is never checked out.
- **A run on another Mac** (from `v1.37.0`): `--on <host>` starts the same words in that Mac's run checkout over ssh (on this Mac in zsh), apart from the terminal. Prints where its output goes:

```bash
cargo xtask run <hash> <branch> --on m1
```

- **A hand check's line** (from `v1.37.0`): the hash, branch and device as flags, each over its variable; the revision shortened by git. Prints the line it logged:

```bash
cargo xtask line --at <rev> --branch <branch> --where <device> hand green "<what was checked>"
```

- **A run hands its steps `CI_HASH`, `CI_BRANCH`, `CI_WHERE` and `CI_BIN`:** a project's own tests of a script that calls `line` clear `CI_HASH`, `CI_BRANCH` and `CI_WHERE`, else they log the run's; they call the binary by `CI_BIN` where it is set.
- **`cargo xtask bin` from many processes at once, `target/xtask` missing:** on macOS one can be killed (exit 137, nothing printed; 1 in 24 here, 2026-12-17); a test suite calls it once before its tests, or takes `CI_BIN`.

### The watcher

launchd runs the watcher's job every 2 minutes on the run Mac: it fetches main, checks it out in `target/ci/main`, builds its xtask in `target/ci/build` and runs its `watch origin/main`, so a red branch left checked out never stops it. Each pass starts one run on the oldest task branch's tip with no verdict (carried, no test run, where it changes only the carry paths since its nearest ancestor's own green run, from `v1.6.0`), one waiting for its lane note, or one red whose lane note came after. A browser change with no lane note is held till it has one, and a run that did not start, no mark left, is tried once more (from `v1.50.0`). A run stopped (a restart) or cut off (the watcher killed, power lost, from `v1.42.0`) is started again on the next pass, and a carry the hash's own settings refuse runs in full (from `v1.7.0`); a pass that starts none audits main's advisories once a day. It never merges. Its log is `/tmp/<name>-ci-watch.log`.

- **Main tested again** (from `v1.51.0`): where it starts no branch and no run saw main's files (two merges in a row), or one by hand with `--lane` left it waiting, it runs main's own tip, once: `check`, the suite and the rest as for a branch, what changed (for `check`'s own too, from `v1.51.1`) read from main's own last green run (the 20th main back where it had none), and the lane once with every test the branches merged since had named and run green (`all` names none). Only docs since a green main: carried. No green main among the last 20: left alone. By hand, a red one again: `cargo xtask run <hash> main`.

The job installed or swapped, from the run checkout, on the maintainer's word (from `v1.32.0`). It writes shared CI's `src/watch.plist` with the settings' name, run_repo and main to `~/Library/LaunchAgents/local.<name>.ci-watch.plist` and loads it in place of the one loaded, once that one is gone (up to 30 s, from `v1.42.0`). A plist changed by a tag needs this word again. Prints its label and log:

```bash
cargo xtask watcher install
```

The job unloaded and its file deleted:

```bash
cargo xtask watcher remove
```

### Pushing with the lane note

A task's branch pushed with its tip's lane note (from `v1.6.0`), so a browser change's run has its filter from its start: the remote's notes fetched, the note written (`none` for no lane), the branch and `refs/notes/ci-lane` pushed to the remote and the run origin. Prints one line a remote:

```bash
cargo xtask push <branch> --lane <part of a test's name>
```

- **A browser change names its test** (from `v1.50.0`): `--lane none` on one is refused, exit 1. A commit on top that a carry covers (docs) keeps the test the one below it named, `none` given.

### The queue

The Gate: every pushed task branch is run at its hash, oldest first, and a green one may be merged; nobody waits for it (from `v1.50.0`). Main's verdict on top, then each branch main does not hold, a line each, read from the marks and the watcher's files, never kept by hand:

```bash
cargo xtask queue
```

| It says | It means |
|---|---|
| `waiting`, `testing` | in the queue (for a turn on the Mac, its named test, a second try), or run now |
| `green` | it may be merged |
| `red` | its red lines under it: fixed on its own branch |
| `needs its test named` | a browser change, pushed with no test: held till `push` names one |
| `clashes with main in <files>` | green, main taken into it first (below) |
| `green, but holds commits of <branch>` | built on a branch that is not green: that one first |
| `did not start` | npm, a fetch, a tool, twice (or no xtask at it): not tried again, so mend the cause, then a new commit or a run by hand |
| `not at the runs` | a plain `git push` left it out of the run origin |
| `main: not run as it is` | two merges in a row: no run saw both together; the watcher runs main itself once no branch waits (from `v1.51.0`) |

Each green one that merges clean merged, one after another, then the list. Exits 1 where one of them was refused for another reason than a clash:

```bash
cargo xtask queue --merge
```

Main merged into the branch checked out here, the task list row by row; what clashes is left to be solved and committed, exit 1:

```bash
cargo xtask queue --take-main
```

- **The task list row by row** (`docs/epics.md`, in every merge here): a row is a table line that opens with a task's id. One a side changed, moved to another table or removed takes that side, new ones of both are kept, main's first. A row both changed, an id new on both or standing twice, or a row for a table's old columns is refused by name; the text around the rows merges as any text. A plain `git merge` by hand knows none of it.

### Waiting for a run

From the project's repo (from `v1.6.0`): the hash's mark fetched from the run Mac every 20 seconds until its run marks it, then its verdict and lines printed. Exits 0 green, 1 red, 3 waiting for its lane note or held till its test is named, 124 after two hours with none:

```bash
cargo xtask wait <hash>
```

### The release front end's size

The front end built as a deploy builds it (`Settings.release`: its own folder, hashed, split where set), then each wasm, js and css file's size under `pkg/` (its `snippets/` too, from `v1.42.0`), raw and `gzip -9` (from `v1.27.0`). Refused while this checkout's watch loop runs (from `v1.42.0`):

```bash
cargo xtask wasm-size
```

- **A limit a kind** (from `v1.41.0`, `Release.budget`: `&[("wasm", 90_000), ("js", 7_000)]`, gzipped bytes): each file over its kind's limit is named with both numbers, exit 1; `dist` checks the same once the front end is built. Each file on its own, never their sum, so in a split front end the main file and every chunk. A limit whose kind has no file is red too. `&[]` for no limit.

### The split names

From `v1.37.0`, where `release.split`: the front end built twice into `target/site-split-test`. The names must match both times, and the main script (`<binary>.*.js`) must name a `__wasm_split` loader that is there. The release `hash.txt` is put back and the folder removed. Refused while this checkout's watch loop runs. Prints the files and the loader, or the names that differ:

```bash
cargo xtask split-names
```

### The release try

The whole release built as a deploy builds it, then served beside the watch loop until Ctrl-C (from `v1.29.0`): `Release.try_port`, the release site folder, and `target/release-try.sqlite`, a fresh copy of the development database (with its `-wal`) where `Release.try_copies`, else kept from try to try. Prints its address:

```bash
cargo xtask release-try
```

### A running site's hand checks

From `v1.37.0`, by curl, a line each (`ok` or `MISS`), 1 where one misses.

Each path's status (200 unless `=<status>` follows it), type, size and time; an `x-powered-by` is a miss:

```bash
cargo xtask probe statuses http://localhost:3100 / /robots.txt /nope=404
```

The seven security headers (the CSP, X-Frame-Options, Referrer-Policy, Permissions-Policy, a Cross-Origin-*, HSTS, X-Content-Type-Options), and the CSP's nonce new on a second request:

```bash
cargo xtask probe headers http://localhost:3100/
```

A burst's statuses counted, as `uniq -c` would; `--ip` sends each its `CF-Connecting-IP`, `{i}` its number:

```bash
cargo xtask probe burst http://localhost:3100/robots.txt 305
```

The http and www addresses ending at `https://<host>/` with a 200, the first hop a 301:

```bash
cargo xtask probe redirects example.com
```

The debug server (`target/debug/<release.binary>`) started on the release try's port, or the one given, then sent a TERM once it listens: its exit must be 0 within 30 s:

```bash
cargo xtask probe sigterm
```

### Before a deploy

From the project's repo (from `v1.26.0`): the commit to deploy, HEAD by default, read from the run Mac's marks; a merge's own commit with no mark reads the tip it merged, only where their trees are the same. Prints the verdict, exits as `wait` (0 green); with no verdict, the checks run instead (`check`) where it is the commit checked out, and any other commit is refused (from `v1.42.0`):

```bash
cargo xtask green
```

- **Edits not committed are refused** (from `v1.43.0`), here for the commit checked out and in `dist`: a deploy builds the folder, not the commit. The files are named; the `carry_paths` don't count. A file never added to git is not seen.

### A deploy's build

The Mac's half of a deploy (from `v1.28.0`), into `dist/`: the deploy's secrets file there (`Release.deploys`); the last `dist/` removed, so a red one leaves none to upload (from `v1.42.0`); no edit not committed (from `v1.43.0`); on `production` the advisories green and no `Release.placeholders` match left unasked; the release front end, within `Release.budget`; the server binary for Linux (`cargo zigbuild`, glibc 2.31, in `target/zig`, `BUILD_SHA` from `git describe --always --dirty`); then `dist/` with the binary, `hash.txt` and `site/` (no `.DS_Store`). Uploading stays the project's:

```bash
cargo xtask dist production
```

- **A placeholder left is asked about** (from `v1.48.0`): each as `file:line` with its text, their count, then `Build for production anyway? [y/N]`, before any build. `y` goes on; anything else, a bare Enter too, ends it with exit 1 and no `dist/`. With no terminal to ask at, refused. The advisories' gate asks nothing.
- **A placeholder path that is missing is skipped:** grep fails on it whatever it finds.
- **A project's own gates** (no file never added, a secrets file's keys) stay lines before the word.

### Merging

One green hash into main, by main's own xtask (never HEAD's), `--no-ff --no-edit`; then the branch deleted everywhere, a clean checkout of it here switched to main first (from `v1.6.0`). Prints the merged main's hash, or why not:

```bash
cargo xtask merge <hash> <branch> main
```

- **Main here moves too** (from `v1.50.0`), with a run origin as without one, so the next task starts from the merged main. Edits not committed stay as they are; only where one is in a file the merge changes is main left, and said.

### Advisories

Part of every run, and of the watcher once a day on main: cargo audit over the settings' `locks` (the accepted ids in `.cargo/audit.toml`), npm audit where `npm` is set (the accepted ids in `.claude/deps.md`), and Gradle's own.

- **An accepted id is written as the red line prints it:** a GHSA id, or, from `v1.42.0`, an address, `npm 8`, a `CVE-…`.
- **Gradle's own** (from `v1.41.0`): each tracked `gradle-wrapper.properties`' version asked of OSV (`api.osv.dev`, no login, no rate limit), its GHSA ids red unless under `### Gradle` in `.claude/deps.md`'s Accepted advisories. The wrapper's Gradle alone: the Android build's plugins and libraries (AGP, Kotlin, androidx) are not read.

- **One cargo audit at a time on the Mac, every project's** (from `v1.3.1`): each waits on `advisory-db.shared-ci.lock` beside the database (`CARGO_HOME`, else `~/.cargo`), since cargo audit locks its database while it fetches but not while it reads it after; a read beside another's fetch once found an advisory file empty.

### The queries' cache

`.sqlx/` rewritten from a copy of the development database (the settings' `prepare`), which must have every migration in the folder, not the newest alone (from `v1.42.0`); prints one line, or why nothing was prepared:

```bash
cargo xtask prepare
```

### The site

The throwaway site the lanes and the scan test, one way for every project (the settings' `site`, from `v1.9.0`): built into `target/e2e` with `LOCO_ENV=e2e`, a fresh database and Mailpit a run, served until a TERM. The scan's site, on the scan's ports, its files in `target/security/`; set `site_command` to it:

```bash
cargo xtask scan-site
```

- **The words a lane calls:** `site-build` (refused while a lane or the scan runs here; `E2E_BUILT=1` skips it), `site-seed <lane>`, `site-serve <lane> <smtp> <web>`, `site-up <lane> <site> [<driver>]`, `ports-free <port>…`, `lane-hold <name> <pid>`, `lanes-running`.
- **Every repo's runs on this Mac** (from `v1.37.0`): each lane's and scan's lock leaves a twin in `~/Library/Caches/shared-ci/running/`, beside the devices' claims. Prints `<repo> <lane> (pid N)` a line, in place of `pgrep` before a lane:

```bash
cargo xtask lanes-running --mac
```
- **One lock a run:** `target/e2e/running/<name>.lock`, held while its process lives, in place of reading other runs' command lines.
- **The server reads** `E2E_PORT`, `E2E_SMTP_PORT` and `E2E_LANE_DIR`, plus the lane folder's `lane.env` as `site-seed` left it (`site-serve` reads it each start); its process id is in the lane's `server.pid`, and a TERM resumes it first (a test may have paused it).

### The lanes

The browser lanes' table (the settings' `lanes`): each lane by name and number, its ports each kind's first plus its number, its device, and the lanes that run alone; shared CI runs every lane (`own_lanes` and `own_command` gone from `v1.21.0`: a project drops both lines at its re-pin). A runner, shell or Rust, asks; prints the five ports:

```bash
cargo xtask lane-ports firefox
```

This Mac readied for the lanes (from `v1.34.0`). From `v1.37.0` it checks the toolchain first: the wasm32 target and cargo-leptos 0.3.13 where `release` is set, sqlx-cli 0.9.1 where `prepare` is, Node 24 or newer where `npm: true`; a project with no lanes gets these alone. It fetches the low bar's Chrome for Testing (with its chromedriver) and Firefox at their floors where missing, into `E2E_LOW` (else `~/Library/Caches/e2e-floor`), and the newest good Chrome Beta into `E2E_BETA` (else `e2e-beta`). From `v1.44.0` every browser and driver comes over https alone, and a Firefox not signed by Mozilla is not kept (Chrome for Testing has no such signature to check). It checks the beta apps, each AVD and each Simulator the lanes name (on the iOS its lane boots, from `v1.42.0`), and names what is missing with how it is made. Prints a line each, `ok` or `missing`; 1 where anything is missing:

```bash
cargo xtask setup
```

- **The AVDs and Simulators are checked, not made:** their system images and device types are the project's, in its prerequisites.
- **The other words:** `lane-device <lane>` (`simulator <name>`, `emulator <avd> <port>` or `none`; the device's variable names another), `lane-beside <lane>` (0 where it may start beside the lanes held here), `fetch-chromedriver <major> <folder>` (chromedriver for Chrome's major).
- **A `-low` or `-beta` lane** is its top-bar twin's kind; each has its own row and number.
- **`lane-driver <lane>`:** the driver's words (tab-separated), then the browser's binary (`E2E_BINARY`); chromedriver and msedgedriver fetched by `curl` where the browser moved on, the low bar's binaries in `E2E_LOW` at their `floors`, the beta bar's in `E2E_BETA` and `/Applications`; a device lane's Simulator takes safaridriver, an emulator brings its own.
- **`lane-boot <lane>`:** boots the lane's device, prints `<id>\t<driver>`, holds it until a TERM, then shuts it down (130). A Simulator by its name on the settings' `ios` runtime (top, low; `E2E_IOS`, `E2E_IOS_LOW`); an emulator cold, the site's port reversed, its Chrome held and its chromedriver fetched. The low bar's emulator has its Play Store turned off and, where its Chrome is above `android_low_chrome`, Chrome's updates uninstalled, then is refused unless Chrome is at the floor (from `v1.37.0`, in place of the docs' hand `adb` lines). `lane-stop <lane> <id>` shuts a left device down. `lane-summary <lane> [<folder>]` prints a lane's summary from its folder's files, as a bar does; for any lane (from `v1.12.0`; a folder of its own under `target/e2e`, `app-ios-27-release`, from `v1.13.0`).
- **`lane <lane> [nextest's arguments]`:** one lane, start to end, in `target/e2e/<lane>/`: its name held, the site built (unless `E2E_BUILT=1`), seeded and served, its device and driver up, the boot test (`boot_test`) alone, then the tests on the lane's nextest profile (`manifest`; `tests_filter` where given no arguments), the summary's `== <lane>:` line; everything it started stopped however it ends. A Simulator lane whose first session fails boots again once, what it saw in `boot-why.txt`. An emulator's crash buffer goes to `crash.txt`; a lane whose tests wrote `no-session.txt` gets one BROKEN line (from `v1.11.0`). The open-files limit is raised to 65536, or macOS's most. A lane whose every test skipped itself is red (from `v1.42.0`).
- **`lane <bar>`:** a bar from the settings' `bars`, built once, its families one after another, a family's lanes side by side (each its `run.txt`), started apart (`E2E_DEVICE_GAPS` after each device's lane, `E2E_STAGGER` after a browser's), each boot said as it comes, then each lane's summary. `E2E_LANES` names the lanes instead; `E2E_MAC=m1|m5` takes the Mac's half (`halves`); the big M1 runs a `big_mac` bar's own families in their place. From `v1.42.0` a bar is refused where one of its lanes runs already, that lane's files left alone, and an app lane's release is read from its `<lane>-release/`.
- **A lane's own values** (from `v1.15.0`): a seed command that writes `$E2E_LANE_DIR/lane.env` (`KEY=VALUE` a line) has them given to the server and the tests, the scan's server too (from `v1.18.0`), an old run's file cleared before the seed; `leftovers` names the project's files in a lane's folder cleared before each run; the tests run with the site's variables, `CARGO_TARGET_DIR=target/e2e` (where `site-build` built them), `LOCO_ENV=e2e` and `LEPTOS_SITE_ROOT` (from `v1.18.0`), so a test that runs the site's binary runs it as the lane's server.
- **Appium** (from `v1.16.0`): a Simulator lane in `appium` runs `appium server --port <driver port>` in place of safaridriver (the XCUITest driver installed once: `appium driver install xcuitest`, an emulator's lane's UiAutomator2 the same way; `setup` names a missing one, from `v1.40.0`); its `wda` port is checked free and given as `E2E_WDA_PORT` (empty on other lanes); its WebDriverAgent is stopped with the driver, before a restart and at the end.
- **App lanes side by side** (from `v1.14.0`): lanes in `alone` run beside no other, but those in one `beside` group run beside each other in one checkout (Android's app beside the iPhone's); each takes its build's turn with `lane-turn app-build <pid>` (waits while another holds it, then holds it while `pid` lives), so two builds never run at once. `emulator-crashes <folder> <pid>` prints macOS's crash reports of that emulator since the lane's seed; a shared lane adds them to its `crash.txt`.
- **`app-for`** (from `v1.17.0`, `Settings.tauri`): `app-for android|ios <address>` builds the Tauri app in `app`'s folder for a run's site and prints its path. The site goes into a copy of `offline/` (its `const SITE`), the CSP's connect-src, and the capability's `remote.urls` where `tauri.capability` names one. It builds through `cargo tauri` in the app's own target, with the lanes' Android SDK (`ANDROID_SDK_ROOT`, else `ANDROID_HOME`, else Homebrew's), `NDK_HOME` or the SDK's newest NDK, and `JAVA_HOME` or Java `tauri.java`. `E2E_APP_RELEASE=1` makes a release build with `devtools`; an unsigned release APK is refused, since no device installs it (sign it with the debug key in `build.gradle.kts`). `app-for config apple|android <address>` prints the merged config alone. The build's log is the app's `target/app-build-<ios|android>.log`, shown when it fails; a stop exits 130, an address that isn't plain http(s) 2.
- **App lanes' devices** (from `v1.19.0`): the settings' `apps` name the app lanes (`AppLane`: `lane`, `module`, `tests`, `release`), each also in `devices`, an iOS one in `appium`; its system is its name's number, the Simulator's runtime or the emulator's Android refused where they differ. An emulator for an app boots on `swiftshader_indirect` (`E2E_EMULATOR_GPU` names another) and holds its webview (`com.google.android.webview`), not Chrome.
- **One claim a device on this Mac** (from `v1.20.2`): a lane's boot (`lane`, `lane-boot`) claims its Simulator by name or its AVD in `~/Library/Caches/shared-ci/devices/<kind>-<name>.lock` (`SHARED_CI_DEVICES_DIR` in the tests), across every repo, until the device is shut down; a second run waits (`waiting for <device>, held by <repo> <lane> (pid <pid>)`, once; a TERM ends it, 130), `screens` skips it; an emulator of the AVD or a Simulator running that no run claimed is refused (`the AVD <avd> runs already as <serial>, claimed by no shared CI run on this Mac (...): close it`, `the Simulator <name> runs already, no shared CI run claims it: close it`), a Simulator shutting down waited for. From `v1.42.0` an emulator's console port is claimed too (`emulator-port-<port>.lock`), and another AVD's emulator on it is refused, never stopped. The Mac's Safari and its Technology Preview are claimed the same way (`mac-safari.lock`): a second Safari lane waits, and one opened by hand meanwhile refuses the lane and stays open.
- **`lane-boot <lane> <built>`** on an app lane starts the built app over before it says `<id>\t<driver>` (from `v1.19.0`): over the build kept in `target/e2e/kept/<lane without its number>/` where one is (none kept yet: a line says so), then fresh (the Simulator's keychain reset; on Android the settings a cut-short run left put back, `tauri.grants` granted, `tauri.activity` started), each start watched 10 s, a line in the lane's `started.txt`; on Android the update's start, and any start that crashed or did not stay up, keeps what Android said in `why-<start>/`, its stacks symbolised by the NDK's `ndk-stack` (`NDK_HOME`, else the SDK's newest). `E2E_DEVICE_WAITS=0` (the tests') skips the device's pauses.
- **Appium listens on 127.0.0.1 alone** (`--address 127.0.0.1`, from `v1.19.0`), and its WebDriverAgent's xcodebuild is stopped by Appium's own marker and waited for, up to 10 s.
- **`lane <app lane>`** runs in shared CI (from `v1.19.0`), every `apps` lane:
  - The app is built for the lane's site by `app-for` in its turn (the `app-build` lock, `lane-turn app-build`'s), before the device boots, and copied into the lane's `built/` before the turn is let go; a TERM stops the build. A failed build stops the lane red with `app-for`'s last line: `did not boot <lane>: the app's build failed: <its line>` (the iPhone's: `the iPhone app's build failed: …`).
  - Once the device is up, the app starts over on it, as `lane-boot <lane> <built>` does; then its driver, the boot test, the tests.
  - The tests get `E2E_APP`, the app's id (`tauri.conf.json`'s `identifier`; empty on a browser lane).
  - A Simulator app lane's boot is never tried again on a Simulator started afresh: nextest's own retry alone.
  - **Filters:** with no filter given, the lane runs `AppLane.tests`, else its module's (`test(/^<module>::/)`); flags alone get it too. A filter given (`-E x`, `-E=x`, `-Ex`, `--filter-expr x`, `--filter-expr=x`, `--filterset x`, `--filterset=x`) becomes `(x) and test(/^<module>::/)`.
  - **Release:** `E2E_APP_RELEASE=1` builds the release and runs in `target/e2e/<lane>-release/` (`E2E_LANE_DIR`, its summary's `== <lane>-release:` line); with no filter it runs `AppLane.release`'s tests (`test(/^<module>::(a|b)$/)`), or the lane's own where the list is empty.
  - **The STARTS line:** the summary (a bar's and `lane-summary`'s too) judges `started.txt`. Where the new build's start over the kept one or fresh crashed or did not stay up, or no `fresh install: started` line is there, `   STARTS: the app crashed or went away (<started.txt>):` under the `==` line and each start's line; the lane is red, and so is its line in the hash's verdict (`lane-lines`, a bar's full run), a filtered run's too. A kept build that no longer starts itself is said (`the kept build no longer starts; dropped: <folder>`) and dropped, the lane not held red for it; so is one that no longer installs (from `v1.42.0`; `the last green build: not usable, dropped (<why>)` in `started.txt`).
  - **The kept build:** a green run given nothing (no filter, name or flag), not a release and with no `AppLane.tests` keeps its build in `target/e2e/kept/<lane without its number>/`, the next run's start over it.
- **A lane or bar on another Mac** (from `v1.37.0`): `lane <lane|bar> --on <host> --at <rev> [nextest's arguments]`. It pushes the hash to the project's repo there (as `full --at` names it), checks it out, installs npm's packages, and runs the lane kept awake with the caller's `E2E_*` variables (not `E2E_LOW` or `E2E_BETA`), its output in `/tmp/<name>-lane-<lane>.txt` there. `lane-lines` judges it there; each lane's line goes to this Mac's results log, the Mac named as the host. 1 where a lane is red or none said a word. From `v1.42.0`, `--on` and `full --at` are refused where a run holds a lock in the repo there, a lost connection is said and nothing judged, and a lane whose checkout is no longer at the hash (`E2E_AT`) is refused.
- **`full m1|m5`:** the Mac's rounds of the full run (`full`), each a bar shown as it runs, each lane's line and each round's to the results log. It keeps the Mac awake itself (`caffeinate` on its pid, from `v1.37.0`). With `--at <hash>` (from `v1.33.0`), the half is started on that Mac by its name as the ssh host (from `v1.37.0`). It runs in the project's repo there: the run origin's path where `run_origin` is on that Mac, else `~/Developer/<name>-ci`. The hash is fetched from that repo's origin where missing, and npm's packages installed first where `npm: true`. The run is apart from the terminal, its output in `/tmp/<name>-full-<mac>.txt` there.

### The app's pictures

The app's store pictures on this Mac's devices, on the maintainer's word (from `v1.20.0`, `Tauri.screens`):

```
cargo xtask screens [--turn | --on <host>] [--http(s)://<address>]
```

Stops this repo's pictures run, here or on that Mac; prints `the run (pid N) stopped` or `none running in this repo`:

```
cargo xtask screens --stop [--on <host>]
```

- **`--on <host>`** (from `v1.37.0`): the pictures of HEAD's commit taken on that Mac (`m1`), by its hash. A tree with uncommitted changes is refused. The hash goes to the pictures' own repo there, `~/Developer/<this repo's folder>`, never a run's checkout. That repo is made once by hand (`ssh <host> git init Developer/<folder>`). A missing repo, a failed ssh, or a run holding a lock there (another pictures run, a run, a lane) is refused, nothing checked out. The hash is pushed as `refs/screens/<hash>` and the ref deleted either way. The site is this Mac's dev loop by its `.local` name, unless one is given. The pictures come back into the app's `target/screens/` every 5 s and at the end. Exits as the run there did; a stop here hangs its terminal up.
- **`--stop`** (from `v1.37.0`): a TERM to the run holding this repo's `screens` lock, alone, so it shuts down only the devices it booted, as a stop does. After 120 s (`SCREENS_STOPPING`) without an end, its process tree gets a TERM and the word exits 1. No other project's devices or runs are touched.

- **The settings** (from `v1.20.0`): `Screens { simulators, emulators, mac }`: the Simulators by name, each on the newest runtime that has it; each emulator's AVD and the console port it boots on (`("android-phone-full", 5590)`); whether this Mac's own app is shot. `Tauri.screens` is required; `Screens { simulators: &[], emulators: &[], mac: false }` for none. A project without `app` or `tauri` exits 2.
- **The site** (from `v1.20.0`): the given address, else `config/development.yaml`'s first `  host:`, a `<%= get_env(name="X", default="N") %>` in it rendered. It and the Android address (a `.local` name resolved to its IPv4 on this Mac) must answer the site's health page (`site.health`, else `/up`) with a success (2xx), as `site-up` asks it, before anything builds; else 1.
- **One run a repo** (from `v1.20.0`): it holds `target/e2e/alone/screens.lock`, which no lane or `site-build` counts; a second run is refused (1). Each build takes the `app-build` turn the app lanes take, by `app-for`, and copies its app into the app's `target/screens-built/<ios|android>/` before the turn is let go.
- **One device at a time** (from `v1.20.0`): the Simulators, the emulators, then the Mac. A device this Mac lacks is skipped; one found running or booting is waited for (its boot, up to three minutes) and left running; a Simulator shutting down is waited for, then booted; an emulator whose port another emulator holds is skipped (its own, listed offline while booting, is waited for); each device is used under its claim on this Mac and skipped where another run holds it (`held by <repo> <lane> (pid <pid>), skipped`, from `v1.20.2`); one this run boots is shut down after its pictures (a Simulator's app quit first). An emulator boots cold on its port, as an app lane's (`swiftshader_indirect`, its webview held), kept awake; `tauri.activity` is started; a `localhost` site's port is reversed.
- **The pictures** (from `v1.20.0`), in the app's `target/screens/`, opened at the end: `<device>-upright.png` once the site has loaded (WebKit's log on iOS and the Mac, the webview's debugging socket on Android; `SCREENS_WAIT` seconds at most, 60); on an emulator `-sideways.png` (its two rotation settings put back after, a stop or a failure too) and `-bottom.png` at the page's foot; the Mac's `macos-<w>x<h>.png` at the window's size and its smallest (`app.windows[0]`), built with `cargo tauri build --debug --bundles app`, its log `target/app-build-mac.log`, its config checked before any device. An app gone by its picture is opened once more; gone again, or no lit screen, is an error, never a picture of the home screen (from `v1.42.0`). A foldable's dark screen is dropped; where two screens are lit, each is `<device>-<width>-upright.png`. An emulator still on Cloudflare's challenge is skipped, with the command to pass it once by hand.
- **`--turn`** (from `v1.20.0`): each Simulator waits for a turn by hand (Enter) and is shot again; a turn not made keeps the first picture (`not turned: … taken already`). Refused (2) without a terminal, and with `--on` (from `v1.42.0`): the Enter typed here never reaches that Mac.
- **Over ssh** (`SSH_CONNECTION`, from `v1.20.0`), the Mac's own app is skipped: no Screen Recording permission can be asked for. A TERM stops it (130), what it booted shut down.

### A picture's placeholder

Each picture's low-quality placeholder (from `v1.35.0`): the WebP decoded (`dwebp`), 32px on its long side (`sips -Z 32`), encoded again at quality 40 (`cwebp -q 40 -m 6`), a few hundred bytes. Prints a line a picture with the fields a project's `Placeholder` takes, `<webp>: width: W, height: H, webp: "<base64>"`:

```bash
cargo xtask placeholder public/img/<page>/<name>-<width>.webp
```

- **`dwebp` and `cwebp`:** `brew install webp`; `sips` comes with macOS.

### The app's icons

Every set drawn again after the logo changes (from `v1.30.0`), each from its own drawing in `<app>/icons/source/` (`app.svg` the desktops', `macos.svg` the Mac's, `phones.svg` the iPhone's and iPad's, `android.svg` Android's), Tauri's icon tool run into `<app>/target/<kind>-icons` and only that kind's files copied out; the iPhone's then made opaque. Names the kinds to draw, or every drawing there:

```bash
cargo xtask icons
```

- **Never Tauri's icon tool in place:** it writes into `icons/` and `gen/` itself, many more files than the builds read.
- **A phone's set needs its generated project** (`gen/apple`, `gen/android`): without it, 1.

Each iOS icon drawn onto white without its alpha channel, which App Store Connect refuses (from `v1.23.0`), done by `icons`, or by hand:

```
cargo xtask opaque src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset/*.png
```

- **`categories <libapp.a> <binary>`:** every Objective-C category method of the static library linked in the iPhone app's binary, or the missing ones named and 1; `app-for ios` runs it.
- **No pixel changes:** Tauri's tile is already white; only the channel goes (8-bit RGB, sRGB).
- **Whole or not at all:** each icon is written beside itself, then renamed into place; a file that is no PNG is named and left as it was (1); no path is 2.

### The Play bundle

From `v1.37.0`: the bundle built for both phone architectures (the lanes' SDK and NDK, `JAVA_HOME` or `tauri.java`), then checked: signed (`jarsigner -verify`) and every library under `base/lib/` stripped. It waits its turn beside a lane's app build (from `v1.42.0`). Its build log is `<app>/target/bundle-android.log`. Prints the bundle's path and what held:

```bash
cargo xtask bundle android
```

The same, keeping each library's line tables for Gradle to carry, and requiring a `.dbg` for both architectures (for crash reports):

```bash
cargo xtask bundle android --symbols
```

### The scan

The site scanned by ZAP and Nuclei in Docker, on the maintainer's word alone (the settings' `scan`); prints what each scanner found and one line, green or red, to the results log. Its files in `target/security/`:

```bash
cargo xtask scan
```

- **The project's commands, each an argv from its root** (from `v1.8.0`, every project sets them): `lane_command` (`&["cargo", "xtask", "lane"]`, the lane and its filters appended, a word each, a test of any one run), `site_command` (`&["cargo", "xtask", "scan-site"]`); `&[]` where the project has none. A program with a `/` is the project's, else the PATH's.
- **The scan needs the `site` settings** (from `v1.9.0`): its health page is the site's, and `Scan.mail` holds `scan-site`'s Mailpit ports.
- **The site command (`cargo xtask scan-site`, or the project's own):** checks its mail's ports free (the scan refuses a taken `port` itself), builds (unless `E2E_BUILT=1`) and starts the throwaway site with a fresh database, bound where `E2E_BINDING` says, the raised rate variables and `RUST_LOG` as given; runs until a TERM. Its log, `target/security/server.log`, has a `finished processing request` line a request with `status=`, `http.method=` and the settings' `path_field=`, and a `cross-site post refused` line for each refusal.
- **The scan's admin is shared CI's `sign-in`** (from `v1.22.0`, in place of `sign_in_command` and `signed_in`): `Scan.sign_in` says the admin (seeded, its one-time link in `lane.env`, or signed up by the form and made an admin by SQL), the password's letters, the login's two forms, the code mail and the cookie; the code read from Mailpit, every post's `Origin` its own host, every value on curl's input, never its command line. `cargo xtask sign-in` prints the cookie against a running `scan-site` bound as the scan binds it (`E2E_BINDING=127.0.0.1 cargo xtask scan-site`), once a fresh site (the link and the sign-up are each good once). **`security/probes.sh`** (where `probes` is set) checks `SCAN_SITE`, exit 0 green. Nuclei's config is the crate's.
- **`security/zap.yaml`, the project's plan, holds the verdict's rules** (from `v1.3.0`): its `outputSummary` rules, each one line `- {id: N, action: FAIL|IGNORE}`; a line in that start it cannot read, or no rule at all, refuses the scan before the site starts.
- **A signed-in plan puts the cookie on by its own replacer rule** (from `v1.4.0`): the scan writes the cookie in place of `${SCAN_COOKIE}` in the copy ZAP runs, and refuses a signed-in plan without it. The rule's `url` keeps the cookie off every path that would end the session; ZAP's browsers submit forms the context's `excludePaths` leave out (2026-12-18: `/logout`, then `/account/delete`).
- **The line says whether the session held** (from `v1.6.0`): `session held (<page> 200 after ZAP)`, or `session lost` and red; nothing where the scan is signed out.

```yaml
  - type: replacer
    parameters:
      deleteAllRules: true
    rules:
      - description: the scan's session, never where it would end
        url: '^(?!.*/(logout|account/delete|account/password|account/browsers))http://host\.docker\.internal:5181.*'
        matchType: req_header
        matchString: Cookie
        matchRegex: false
        replacementString: '${SCAN_COOKIE}'
        tokenProcessing: false
```

- **An attack not done is red** (from `v1.46.0`): each `activeScan` of the plan must run and end within its `maxScanDurationInMins`, else `attacks not done`; ZAP itself calls a cut one completed and names no rule it never came to. A rule cut at `maxRuleDurationInMins` is said, never red.
- **A page a record is one page a kind:** ZAP takes `/orders/1` and `/orders/2` for two pages, and attacks each. The context's `structure` makes them one; its regex reads the whole address, with exactly three capturing groups: before the id, the id, after it. Check `Scanning N node(s)` in `zap.log` after a change: a misspelt key is only a warning.

```yaml
      structure:
        dataDrivenNodes:
          - name: id
            regex: '^https?://[^/]+(/admin/(?:[^/?]+/)+?)(\d+)((?:/[^?]*)?)(?:\?.*)?$'
```

- **Refused forged posts go at least 1.1 s apart** (from `v1.4.0`), so a site that logs one refusal a second logs each.
- **A lane's guard against a running scan** is the `scan` name `scan-site` holds; a site command of the project's own holds it with `lane-hold scan <pid>`.
- **The pins are the crate's:** ZAP and Nuclei by tag and digest, the templates by their tag and, from `v1.44.0`, its commit (`E2E_NUCLEI_TEMPLATES`, else `~/nuclei-templates-v10.5.4`), checked before the site starts.
- **What is missing is fetched** (from `v1.37.0`): an image missing from Docker is pulled by its digest, and missing templates are cloned at their tag, each said, before the site starts. Templates at another commit are refused, never touched. The pins live in shared CI alone, so no project's docs paste them.
- **Docker on the PATH first** (from `v1.6.0`): over ssh it is there only in a login shell, `ssh <mac> 'bash -lc "cargo xtask scan"'`; the scan names it, never a missing image.

## The scripts' words

A project's shell script calls the binary by `CI_BIN` in a run, else the path `cargo xtask bin` prints:

| Word | Job |
|---|---|
| `step [--] <command>…` | a step, stopped with everything it started on a TERM; 130 stopped |
| `in-time <seconds> [--] <command>…` | a step given its seconds, 124 past them |
| `line <run> <verdict> <words>…` | a run's line, printed and sent to the results log; 1 where red |
| `stop-tree <pid>` | a TERM to the process and every process under it |
| `lane-lines <output>` | a browser run's lanes judged |
| `nextest-counts <output>` | nextest's summary: passed flaky failed |
| `branch-of`, `mac-of` | no arguments: the branch a line from here names (`CI_BRANCH`, else the checkout's), and this Mac's chip |
| `bin` | the binary's path |

- **A step waits in the background:** `"$CI_BIN" step -- … & wait $!`, the script's trap sending it a TERM, so a TERM to the script stops the step at once.
- **A step runs a program, never a shell function:** a function becomes `bash -c '…'`.
- **A change to a word is a new tag:** the projects pin it, so it never changes under them.

## A new version

1. The change on its task's branch, its tests here, green, merged by `cargo xtask merge`.
2. A tag on the merge (`git tag -a vX.Y.Z`), pushed; a tag never moves, a pinned commit is never rewritten.
3. This repo's own `xtask/` pinned to it, a sub-task of its own: the `rev`, the lock, a new field set.
4. A project takes it on its own task: the `rev`, the lock, the fields the version adds (the changelog says which).

## A project's first pin

The files by the table in "How a project pins"; the first run and merge, once, by the branch's own xtask: main has none yet, so the hop mark is set by hand (below).

The first lock, made once; prints the packages it locked:

```bash
cargo generate-lockfile --manifest-path xtask/Cargo.toml
```

The first run, in the run checkout; prints each run's line:

```bash
git fetch -q origin <branch> && git checkout -q --detach <hash> && CI_HOPPED=$(git rev-parse <hash>) cargo xtask run <hash> <branch>
```

The first merge on green, from the project's folder on the branch; prints the merged main's hash:

```bash
git fetch -q origin main && CI_HOPPED=$(git rev-parse origin/main) cargo xtask merge <hash> <branch> main
```

- **Open branches get main merged in** before their next run.

## Tests

A scratch project pins a scratch copy of this tree and runs every word the docs' way, with stand-ins for cargo, npm, ssh, docker and the Mac's chip. Prints nextest's summary:

```bash
cargo nextest run
```

- **The Rust tests** (`tests/xtask.rs`) build a scratch project's xtask by its `file://` pin, the registry vendored, no network; the job tests use the world's demo xtask and its settings variants (`full`, `app`, `origin`), built once.
- **This repo pins itself:** its own `xtask/`, at its last tag, runs and merges it as any project's does; never at the branch's own code. Its watcher is installed by `cargo xtask watcher install`, as any project's.
- **The guard:** `tests/guard.rs` fails on a private name, a machine's name or a private disk path in any tracked file.

## Fixed here, never a setting

- **A changed test is never carried:** `--carried-from` refuses any path under a `tests/` or `test/` folder; from `v1.49.0` also a file the checks read, wherever it lies: a script, Swift or Kotlin, a path in `lint_paths`.
- **A carry keeps to the lane note** (from `v1.42.0`): refused where a browser change's note names tests the source's run never ran; the watcher then runs it in full.
- **npm is optional:** with `npm: false`, a run skips `npm ci`, the lint and npm's audit; `check`'s lint follows `lint_paths` alone.
- **The lane note** (`refs/notes/ci-lane`): a browser change waits until its hash's note names its tests, never red for it (from `v1.50.0`), and a late note runs it.
- **The toolchain's versions** (from `v1.37.0`): cargo-leptos 0.3.13, sqlx-cli 0.9.1 and Node 24 at least, the same in every project; a new one is a shared CI release (`src/lanes/setup.rs`).
- **The sh version is gone** (from `v1.7.0`): every project runs the Rust one; `v0.1.0` keeps it for the record.
