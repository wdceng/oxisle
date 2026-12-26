# Testing

How to run the tests, what each kind covers, and what to check by hand.
What a test file covers in detail is its own head comment's to say. The
why is in `architecture.md`.

## Automated Tests

All, the usual way:

```bash
time cargo nextest run
```

Those whose name holds a word:

```bash
cargo nextest run reset
```

All, the plain way, slower:

```bash
cargo test
```

The same, showing `println!` output:

```bash
cargo test -- --nocapture
```

On another database file, never through `DATABASE_URL`, which the tests
don't read:

```bash
TEST_DATABASE_URL="sqlite:///tmp/app-test.sqlite?mode=rwc" cargo nextest run
```

Each file's coverage, only on the maintainer's word:

```bash
cargo llvm-cov nextest --summary-only
```

The hand-written JS's, on Node alone, each file's with the lines no test
reaches (`tests/js/alpine.mjs` shows low: the suite runs the rest of it):

```bash
node --test --experimental-test-coverage "tests/js/*.test.mjs"
```

Request tests use Loco's harness, `request::<App, _, _>(|request, ctx| ...)`:
the app booted in-process with `config/test.yaml`, no server, port or
browser, on `app_test.sqlite`, emptied at every boot.

- **Every request test needs `#[serial]`.** Two app boots at once fight over
  the shared context.
- **`#[serial]` does nothing under nextest.** Each test is its own process,
  so `.config/nextest.toml` runs the binary built from `tests/mod.rs` on one
  thread. Without it: `UNIQUE constraint failed: seaql_migrations.version`
  or `no such table`.
- `tests/config.rs` and the auth tests use `rstest`: one body, many
  `#[case]` inputs.
- Every page request says `Accept: text/html` through `wants_page`
  (`prepare_data.rs`); mails are read back through `mails.rs`.

| Where | What it holds |
|---|---|
| `tests/config.rs` | The config canary: every `config/<env>.yaml` through Loco's own loader, what all share and what differs on purpose. Edit a config file, run this first |
| `tests/one_job.rs` | The guards: each job's pattern in its one home (`one-job.md`) |
| `tests/scripts.rs`, `tests/skills.rs` | The CI files' rules (below); the Loco skill's indexes name the locked versions |
| `tests/printed.rs` | No secret in a `Debug` |
| `tests/models/` | The models on the test database: users and their links, sessions, the code's sign-ins, the events, SQLx's pool and cache |
| `tests/requests/register.rs`, `forgot.rs`, `verify.rs`, `reset.rs`, `login.rs`, `sign_in_code.rs`, `account.rs`, `roles.rs` | The accounts' pages, the way a person uses them, their mails among them |
| `tests/requests/home.rs`, `links.rs`, `html.rs`, `alpine.rs`, `races.rs` | The pages' markup: the shell, every address leading somewhere, a refused form, Alpine's expressions |
| `tests/requests/not_found.rs`, `error_page.rs`, `up.rs`, `robots.rs`, `sitemap.rs`, `llms.rs`, `security_txt.rs`, `files.rs` | The answers that are no page of the visitor's: misses, errors, the files, the machines' addresses |
| `tests/requests/canaries.rs` | Every mounted route, a new one checked the day it is added: the sign-in asked, another site's post refused, no `id` twice |
| `tests/requests/stack.rs`, `security_headers.rs`, `cross_site.rs`, `rate_limit.rs`, `scan_posts.rs` | The middleware: its order, the headers and the CSP, the cross-site check, the buckets, the scan's own posts |
| `tests/tasks/`, `tests/workers/` | The `user_create` task; an empty Loco starter module |
| `src/`, each file's `mod tests` | What needs no app: parsing, arithmetic (the nightly restart's clock changes), the settings, the hash file, the mails' HTML |

### Shared CI

The run, merge, watch and check are shared CI's, one Rust crate for
every project, run by this project's `xtask` (`cargo xtask <word>`;
`cargo xtask` lists them). Its repo is private, so this template ships
the crate's copy and builds it by path; a project made from it needs no
access.

| File | Holds |
|---|---|
| `xtask/src/main.rs` | this project's settings, every one set |
| `xtask/Cargo.toml`, `xtask/Cargo.lock` | shared CI by path to its copy, a workspace of its own |
| `xtask/pin` | the full hash of shared CI, then its tag where it has one |
| `ci/shared/` | shared CI's crate at that hash, never edited here (`the_shared_copy_is_the_pinned_tree`) |

A new version, from its repo on this Mac (`SHARED_CI_REPO`, else
`~/Developer/shared-ci`); prints the hash it brought:

```bash
cargo xtask pin <hash> [<tag>]
```

Then the lock, its pin moved:

```bash
cargo update --manifest-path xtask/Cargo.toml -p shared-ci
```

**`pin` runs from the copy it replaces.** Where that copy no longer
builds, bring the files by hand, then write the hash and tag in
`xtask/pin`:

```bash
rm -rf ci/shared && mkdir ci/shared && git -C ~/Developer/shared-ci archive <hash> -- Cargo.toml README.md src | tar -x -C ci/shared
```

### The runs at a hash

Every commit handed over is run by its hash in a checkout of its own on the
run Mac (`run_mac` and `run_repo` in `xtask/src/main.rs`), never the
working folder: an edit made meanwhile never lands in what is tested, and
the suite's database is its own.

A task's branch is pushed one way, to GitHub and to the run Mac's own repo
(`run_origin`), its browser tests named or `none`; the watcher there runs
it. **A plain commit or `git push` never reaches the runs:**

```bash
cargo xtask push <branch> --lane <part of a test's name|none>
```

Its verdict, waited for; exits 0 green, 1 red:

```bash
cargo xtask wait <hash>
```

Where each pushed branch stands (`--merge` merges the green ones,
`--take-main` brings main into the branch here):

```bash
cargo xtask queue
```

The two repos, made once on the run Mac: the one the branches are pushed
to, then the checkout, a clone of it:

```bash
git init -q ~/Developer/<project>-ci && git clone -q ~/Developer/<project>-ci ~/Developer/<project>-ci-suite
```

**With one Mac,** `run_origin` is `None` and the checkout a clone of the
working folder: a commit is then run before it is pushed.

A run by hand, where the watcher can't (it is stopped, a rerun), in the
checkout on the run Mac; exits 1 when a line is red:

```bash
cd ~/Developer/<project>-ci-suite && git fetch -q origin <branch> && cargo xtask run <hash> <branch>
```

- **After the branch,** `--lane <part of a test's name>` runs a change's own
  browser tests; `--lane all` the whole lane, on the maintainer's word or
  where a plan names it.
- **A commit of docs alone after a green run:** `--carried-from <earlier
  hash> <why>` carries the suite's line from that run's hash, its
  advisories audited afresh. The watcher does it by itself.

- **What a run does:** `npm ci`, `cargo xtask check`'s checks again on the
  commit (the `check` line), the suite (`--workspace`), the lint, the
  app's Rust tests after a change in `src-tauri/`, the advisories and the
  lane, each whatever the one before found. One run at a time, by a lock
  in `target/ci/`; its output in `target/ci/<hash>/<run>.txt`, each line in
  the results log (below).
- **The verdict is a mark on the hash,** a git note (`refs/notes/ci`):
  `green`, `red`, or `waiting` for a lane note's filter not run yet.
  `cargo xtask merge` reads it, never the log, and merges `green` alone. A
  rerun takes the place of its own part's line only, so a later green run
  never hides a red one.
- **A browser change names its tests** (`browser_paths` in
  `xtask/src/main.rs`: the islands, the views, `public/`, `style/`,
  `e2e/`) in the hash's note, which `cargo xtask push` writes, or its run
  is held till it does. The word is a part of a test's name (`swaps::`),
  never an `-E` expression, which matches none.
- **A lane is green only where it booted,** ran tests and none failed,
  judged on the Mac it ran on.
- **What a commit may change and still be carried** is the settings'
  `carry_paths` (docs); a changed test always runs again. Refused unless
  the earlier hash is its ancestor and its own run was green.
- **The run origin's main is the merge's to move:** the app's tests read
  the branch's change against it. `--app` or `--no-app` after the branch
  says so instead.
- **A TERM or Ctrl-C** stops the run's step and leaves the hash unmarked.
- **A failed start is one red `run` line,** `did not run:` and why, no
  mark: another Mac, a tool not on the PATH (over ssh, `bash -lc` gives
  the login PATH), a checkout with changes, the fetch, `npm ci`. The
  watcher tries it once more.
- **Two runs at a time a Mac,** whatever their projects; a bar and the
  full run take both turns, the next waits.

### The watcher

`cargo xtask push` starts its run: `cargo xtask watch`, every 2 minutes
under launchd on the run Mac, fetches the run origin in the checkout and
runs the oldest task tip
(`e<N>t<M>…`, `claude-<words>`) that has no mark, or whose lane note came
after a red or waiting lane. It never merges.

Install it on the run Mac, from the checkout on `main`; prints its label
and log:

```bash
cargo xtask watcher install
```

Stop it and remove its job:

```bash
cargo xtask watcher remove
```

- **Nothing starts** on another Mac, on battery, or while a run holds the
  lock; the next pass looks again.
- **A hash is tried once** (`target/ci/watch-tried.txt`); a new commit is
  tried again.
- **Its output,** on the run Mac: each pass's in `/tmp/oxisle-ci-watch.log`, each run's in
  `target/ci/watch-<hash>.txt`. Its runs are throttled by launchd: one
  started by hand is faster.
- **Main tested again:** where no branch waits and two merges in a row
  left `main` with files no run saw, a pass runs `main` itself, once,
  with every browser test its branches named since its own last green
  run. It never merges; a red `main` stands on top of `cargo xtask queue`.
- **Main's advisories, once a day,** on the first pass that starts no run:
  a `main advisories` line in the results log, no mark on `main`.

### Merging

`cargo xtask merge` is the one way `main` moves: a task's branch
(`e<N>t<M>…`), or the instruction files' (`claude-<words>`), into `main`.
From the project's repo; prints the merge and its new tip:

```bash
cargo xtask merge <hash> <source-branch> main
```

- **Refused, nothing merged** (exit 1, one line why): the hash not the
  source's tip on the remote, not marked green, another target, or a
  branch of neither shape.
- **It merges in a temporary worktree,** `--no-ff`, pushes `main`, reads it
  back, brings the run origin's main and the one here up to it, then
  deletes the source branch everywhere, a commit pushed after the merged tip kept. A step that
  fails is said and the rest goes on.
- **"Unmarked" right after a green run:** the mark reaches origin a moment
  later. Run it again.

### Advisories

Every run audits the four locks (`cargo audit`) and npm, a line of its own
in the log: green while only accepted advisories remain, else red with
every id no one accepted.

- **A red line blocks the merge** until it is fixed or accepted (the
  maintainer's call, 2026-12-10), and is read the same day. Where the
  advisory reaches the code, its fix is taken at once, the one release not
  held to the two weeks. Where it does not, it goes into
  `.claude/deps.md`'s accepted list with the release that ends it, and a
  crate's into `.cargo/audit.toml` with its reason.
- **An accepted one goes on its end day:** its fix taken, its line and its
  ignore removed in the same commit.
- **Audited afresh at every hash,** never carried over: an advisory is
  published with no lock change.
- Unmaintained and yanked crates are printed, not red; an unsound one is
  red as a vulnerability is.

### The scan

ZAP signed in as an admin and attacking, Nuclei in Docker, then our own
forged cross-site posts, against a throwaway site; about 6 min once built, on the
maintainer's word, never with every suite. On a quiet Mac, alone, never
beside a lane, a suite or another scan:

```bash
cargo xtask scan
```

What it needs, reports and fails on: `security/README.md`.

### CI

**GitHub Actions is off for this repo** (the maintainer's word,
2026-10-19; `decisions.md`). The runs that count are `cargo xtask run`'s.

`.github/workflows/ci.yaml` is kept for a project made from the template
that uses Actions: fmt, clippy on both halves, the tests, two hashed
`--split` builds compared, `cargo audit`, the `.sqlx/` cache check and the
Chrome lane, on every push to `main` and on pull requests.

### Browser half lint

The library for wasm32 with the `hydrate` feature alone, in `cargo xtask check`;
its command, and why it is the only pass that sees the islands:
`development.md`, "Lint and Format".

### The hand-written JS's unit tests

The hand-written scripts on Node's own test runner (`tests/js/`):
`public/js/`, what Alpine's CSP build reads and refuses, and the app's
start page and in-page scripts. `npm run lint` runs them too:

```bash
npm test
```

### Alpine's expressions

Every Alpine attribute on the site's pages is parsed by the CSP build's own
parser in Node (`tests/requests/alpine.rs`, in the suite), so one it refuses
fails there, not first in a browser. It needs `npm ci`.

### The scripts' own tests

`tests/scripts.rs`, in the suite, holds the settings to what they name and
the shared copy to its pin. The runs, the merge, the scan and the lanes are
tested in shared CI's own repo.

The xtask's own unit tests, after a change under `xtask/`:

```bash
cargo test --manifest-path xtask/Cargo.toml
```

### Format

Prettier over the JS, JSON and CSS. The check, which `npm run lint` runs
too:

```bash
npm run format:check
```

The fix, a diff to read before its commit:

```bash
npm run format
```

### The results log

Every run's verdict, one log on the Mac that keeps it (the settings'
`log_mac` and `log`; `E2E_RESULTS_LOG` for another), written through
shared CI's `line`, over ssh from any other Mac:

```text
2026-12-09 21:40 cd0e13a4 e1t2-words suite M5 green: 504 passed, 0 flaky, 0 failed
2026-12-09 21:41 cd0e13a4 e1t2-words advisories M5 red: GHSA-xxxx-xxxx-xxxx (a-package)
2026-12-09 22:05 cd0e13a4 e1t2-words hand bold-text pixel-10 green: the page bolder at the switch
```

- **The fields:** the date, the hash in 8 characters, the branch (`-` for
  none), the run, where it ran, `green` or `red` (`done` or `carried` where
  below), a colon and what it counted.
- **The run, one of:** `run` (a start that failed), `suite`, `lint`, `app`,
  `advisories`, a lane's name, `round` and `full` (a full run's), `scan`,
  `hand <check>`. One run, one line.
- **A hand check gets its line too,** the device in the Mac's place
  (Manual Testing).

### An island freed as it leaves

Leptos keeps an island's state behind `$$dispose` on its element, and
`public/js/htmx-islands.js` calls it for every island a swap takes out
(`an_island_that_leaves_is_freed`, `e2e/tests/memory.rs`).

By hand: keep the home page's island in the console
(`x = document.querySelector('leptos-island[data-component^="IslandsCheck"]')`),
follow any link, and `'$$dispose' in x` is `false`.

### Browser tests

`e2e/` drives browsers over WebDriver (thirtyfour) against a real build. A
crate of its own, so `cargo test` in the root runs none of it. Eight lanes
on the newest browsers, six on the oldest ("The Low Bar", below), four on
the betas and three for the apps. The lanes, their throwaway site and the
apps' builds are shared CI's; this project's part is its settings
(`xtask/src/main.rs`: `lanes`, `site`, `tauri`).

One lane:

```bash
cargo xtask lane chrome
```

One lane, the tests whose name holds a word:

```bash
cargo xtask lane firefox memory
```

With the browser's window:

```bash
E2E_HEADED=1 cargo xtask lane chrome moves
```

Some lanes, side by side:

```bash
E2E_LANES="android chrome" cargo xtask lane main
```

A bar, the lanes of its family:

```bash
cargo xtask lane high
```

| Bar | Lanes |
|---|---|
| `desktop` | Chrome, Edge, Firefox, Safari |
| `phones` | the iPhone, the Android phone |
| `main` | the phones and the desktop's |
| `tablets` | the iPad Air upright, the Android tablet |
| `high` | the eight above; at once on a 48 GB Mac, else main then tablets |
| `low` | the low bar's six, in two batches |
| `beta` | the browsers' next releases |
| `apps` | the three app lanes: Android's beside the iPhone's, then the iPad's |

A full run over two Macs, three rounds (high, low, then beta or the apps),
each half in a checkout of its own at the commit. The test machine's, its
Simulators and desktop browsers:

```bash
cargo xtask full m1
```

The development Mac's, its emulators one at a time:

```bash
cargo xtask full m5
```

The harness's own tests, no browser; every run's build runs them first:

```bash
cargo test --manifest-path e2e/Cargo.toml --lib
```

| Lane | Site | Driver | Browser |
|---|---|---|---|
| `chrome` | 5160 | 9515 | Chrome |
| `edge` | 5161 | 9516 | Edge |
| `firefox` | 5162 | 9517 | Firefox |
| `safari` | 5163 | 9518 | Safari |
| `iphone` | 5164 | 9519 | Safari, iPhone 18 Pro Simulator, iOS 27.3 |
| `android` | 5166 | 9521 | Chrome, `android-phone` emulator on 5560 |
| `android-tablet` | 5167 | 9522 | Chrome, `android-tablet` emulator on 5562 |
| `ipad-air` | 5168 | 9523 | Safari, iPad Air 11-inch (M4) upright: the middle layout |
| `chrome-beta` | 5176 | 9531 | Chrome for Testing, the Beta channel |
| `edge-beta` | 5177 | 9532 | Edge Beta |
| `firefox-beta` | 5178 | 9533 | Firefox Developer Edition |
| `safari-beta` | 5179 | 9534 | Safari Technology Preview |
| `app-android-17` | 5180 | 9535 | the Android app, Android 17, `android-phone-full` emulator on 5570 |
| `app-ios-27` | 5182 | 9537 | the iOS app, Appium, iPhone 18 Pro Max Simulator, iOS 27.3; WebDriverAgent on 8222 |
| `app-ipad-27` | 5183 | 9538 | the iOS app, Appium, iPad Pro 11-inch (M5) Simulator, iPadOS 27.3; WebDriverAgent on 8223 |

5181 is the security scan's site (`cargo xtask scan-site`).

Never two families at once, nor beside another project's lanes: they
share the Simulators and the emulators.

**How a lane runs.** The site is built into `target/e2e` with `--split`,
once. Each lane starts its own (`LOCO_ENV=e2e`, `config/e2e.yaml`, a fresh
SQLite file), its driver and its Mailpit on ports of its own, runs the boot
test, then the rest one at a time, a failure tried once more and called
flaky if it then passes. It never touches the watch loop's `target/site`,
port 5150 or database, so it runs beside `cargo leptos watch`.

**Each lane's files** are in `target/e2e/<lane>/`: `run.txt`, `server.log`,
`driver.log`, `skipped.txt`, `engine.txt` (the engine the tests really ran
on), and `failures/`, what a failed test's page showed: the screenshot, the
HTML, the logs.

- **What only DevTools can do runs in Chrome and Edge:** the safe-area
  insets, Reduce Motion asked for, a refused file, memory. The other lanes
  skip those tests, each with its reason in `skipped.txt`.
- **A page's errors are heard in Chrome, Edge and Firefox.** Safari's
  driver has neither DevTools nor BiDi, nor has Chrome's on an emulator.
- **A device's screen is its own:** a phone runs the phone's tests at its
  screen, a tablet skips them.
- **Quit Safari before its lane.** safaridriver waits behind an open
  Safari's windows; the lane refuses to start beside one.
- **A lane that stops opening sessions is marked broken** after two tests
  in a row: the rest fail at once, kept in `not-run.txt`.
- **Drivers:** Chrome's in `~/Library/Caches/chromedriver`, or
  `CHROMEDRIVER`, or on the `PATH`; the betas' in
  `~/Library/Caches/e2e-beta`; the rest, and Mailpit, in
  `prerequisites.md`.

| Tests (`e2e/tests/`) | What they hold |
|---|---|
| `moves.rs` | Moves in place: the title, the focus, the scroll, Back, a refused or failed form, a newer build, a gateway's error, no answer |
| `waiting.rs` | The loading bar and a failed move's line |
| `accounts.rs` | Sign-up, sign-in, the mailed code, the deletion's dialog, a photo shrunk; each test an account of its own (`mailbox`) |
| `limits.rs` | A body slower than the 15 s limit cut with a 408 (Chrome) |
| `blocked.rs` | The page with htmx, Alpine, the WASM or an island's chunk refused (Chrome, Edge) |
| `memory.rs` | An island that leaves is freed; twenty moves and twenty Backs keep the memory flat |
| `health.rs` | Every kind of page (`PAGES`; a new one goes in): no sideways scroll, 44px controls, axe-core, the safe areas, Reduce Motion, no error over twenty loads, the skip link |
| `app.rs`, `app_ios.rs` | The apps, on their own lanes alone |

Writing one:

- **Every test fails on a page error** in Chrome, Edge and Firefox (the
  others' drivers pass none on): an exception, a console error or
  warning, a CSP refusal. A failed load on purpose is named
  (`page.allow_failed_load(404, "/no-such-page")`); a refused script's
  dependants expected (`page.allow_errors()`).
- **An answer is changed in the page itself** (`Page::answer_with`,
  `window.fetch` wrapped): a newer build, a 502, a slow answer, in every
  lane.
- **Count a page's requests where they leave, `window.fetch` wrapped**
  (`Page::count_posts`).
  Chrome lists one among the page's resources only once its answer is read.
- **While Back's page is on its way, chromedriver runs no script:** what
  happens meanwhile is done by the page itself, in the made answer.
- **A press is a mouse's at a measured point** (`Page::press`), held 300 ms
  so it preloads. Never the driver's element: chromedriver keeps each one
  it hands out, and that holds the old page in memory.
- **The memory tests turn DevTools' log off:** it keeps every element a log
  entry names, which looked like a leak of one `<main>` per Back.

**The apps' lanes.** The debug build for the lane's site, installed and
started on a device of its own; each lane starts the app twice first, over
the last green build, then fresh. About 10 minutes with the builds:

```bash
cargo xtask lane app-android-17
```

On a release build, the tests R8 or a store's build could break, in
`target/e2e/app-android-17-release/`:

```bash
E2E_APP_RELEASE=1 cargo xtask lane app-android-17
```

- **A lane is named by its system:** a device on another major is refused,
  and a new major renames its lane.
- **An app's lane runs alone** but for Android's beside one iOS lane, one
  app build at a time; the iPhone's and the iPad's never together.
- **Android's:** the webview's own chromedriver attaches to the running
  app, the system's side goes through adb (`e2e/src/device.rs`). Its
  emulator draws in software (`-gpu swiftshader_indirect`): on the Mac's
  GPU with no window the app died at its first page.
- **Its AVD is `cargo xtask screens`'s too,** and another project's on this
  Mac: never two of them at once.
- **iOS's:** Appium's XCUITest driver, the page in the webview, the
  system's side on the native one (`e2e/src/appium.rs`,
  `e2e/src/device_ios.rs`). A Simulator has no airplane mode, so its site
  is paused, not cut (`kill -STOP`).
- **WebDriverAgent on 8200 plus the lane's number:** Appium's default 8100
  is the chrome lane's Mailpit.
- **A script's click that leaves the app** goes through
  `Page::app_follows_out`: the driver would wait on a load the app cancels.

### The Low Bar

The oldest browsers the template supports, about 30 months back: each top
lane's twin with `-low`, the same tests on another binary or device. Edge
and the Mac's Safari have none: no old Edge to download, and Safari comes
with macOS. Each floor and its reason: `architecture.md`, "Browsers".

The six, the phones and the desktop's, then the tablets:

```bash
cargo xtask lane low
```

One of them, filtered as on a top lane:

```bash
cargo xtask lane chrome-low moves
```

| Lane | Site | Driver | Browser |
|---|---|---|---|
| `chrome-low` | 5169 | 9524 | Chrome for Testing 124, chromedriver 124 |
| `firefox-low` | 5170 | 9525 | Firefox 128 |
| `iphone-low` | 5171 | 9526 | Safari, iPhone 15 Simulator, iOS 17.5 |
| `ipad-air-low` | 5173 | 9528 | Safari, iPad Air 11-inch (M2) Simulator, iOS 17.5 |
| `android-low` | 5174 | 9529 | Chrome 124, `android-phone-low` emulator on 5564, Android 15 |
| `android-tablet-low` | 5175 | 9530 | Chrome 124, `android-tablet-low` emulator on 5566 |

Each lane refuses a browser that is not its floor. Where the low Chrome's
DevTools lack them, the leak and inset tests skip, saying why.

Getting the browsers (macOS), in `~/Library/Caches/e2e-floor` (`E2E_LOW`
names another). Chrome for Testing 124, unpacked by `ditto`, not unzip (the
app holds links):

```bash
F=~/Library/Caches/e2e-floor && mkdir -p "$F" && curl -fL -o "$F/c.zip" https://storage.googleapis.com/chrome-for-testing-public/124.0.6367.207/mac-arm64/chrome-mac-arm64.zip && mkdir -p "$F/chrome-124" && ditto -x -k "$F/c.zip" "$F/chrome-124" && rm "$F/c.zip"
```

Its driver, of the same build, where the lane looks:

```bash
F=~/Library/Caches/e2e-floor && curl -fL -o "$F/d.zip" https://storage.googleapis.com/chrome-for-testing-public/124.0.6367.207/mac-arm64/chromedriver-mac-arm64.zip && mkdir -p "$F/chromedriver-124" && ditto -x -k "$F/d.zip" "$F/chromedriver-124" && rm "$F/d.zip"
```

Firefox 128, Tailwind v4's floor:

```bash
F=~/Library/Caches/e2e-floor && curl -fL -o "$F/firefox-128.dmg" "https://ftp.mozilla.org/pub/firefox/releases/128.0.3/mac/en-US/Firefox%20128.0.3.dmg" && hdiutil attach -nobrowse -quiet -mountpoint /tmp/ff128 "$F/firefox-128.dmg" && mkdir -p "$F/firefox-128" && cp -R /tmp/ff128/Firefox.app "$F/firefox-128/" && hdiutil detach -quiet /tmp/ff128 && rm "$F/firefox-128.dmg"
```

- iOS 17.5: the `.dmg` from developer.apple.com/download/all, then
  `xcrun simctl runtime add <dmg>`. A disk image, not a cryptex, or
  safaridriver opens no session.
- Android 15: `system-images;android-35;google_apis_playstore;arm64-v8a`,
  chromedriver 124. Each low emulator once with its window, then, in one
  shell, Chrome back to the image's 124:

```bash
A=/opt/homebrew/share/android-commandlinetools/platform-tools/adb && $A shell dumpsys package com.android.chrome | grep -m1 versionName && $A shell pm uninstall-system-updates com.android.chrome && $A shell dumpsys package com.android.chrome | grep -m1 versionName
```

The Play Store off, so it cannot move Chrome again:

```bash
$A shell pm disable-user --user 0 com.android.vending
```

- **The low emulators' Play Store stays off:** it moved both to Chrome 156
  on 2026-10-29. Going back resets Chrome's data, so switch its translate
  offer off again after.

Traps that looked like site bugs and weren't:

- **macOS freezes each new Chrome for Testing version** on a Bluetooth or
  local-network prompt until someone clicks Allow on that Mac. Every test
  just times out.
- **Chrome 117 to 121 don't start on macOS 27.** 114 to 116 and 122 and up do.
- **Boot emulators cold (`-no-snapshot`).** A snapshot a broken run saved
  lost Chrome's connection and every `adb` forward.
- **Not all low lanes at once,** even on 64 GB: run them in two batches.
- **iOS 17.5 opens new tabs empty:** no cookies, no `localStorage`.
- **iOS 27 Simulators time out "connecting to a Safari instance"** until
  Xcode has been opened once after its update.
- **iOS 27.3 is drivable only added as its disk image**
  (`xcrun simctl runtime add <the .dmg>`).
- **No driver sees a real iPhone's safe areas.** Turn a phone with Safari's
  Web Inspector open and run the measuring line (`development.md`, "Check
  a phone").
- **`checkVisibility` before Chrome 121** knows only the old option names:
  pass `{ visibilityProperty: true, checkVisibilityCSS: true,
  opacityProperty: true, checkOpacity: true }`.
- **`scrollIntoView({ behavior: 'instant' })` still glides in Chrome 114**
  under `scroll-behavior: smooth`: set `scrollBehavior = 'auto'` on
  `<html>` around it.
- **A retried test reuses names** unless each try makes its own.

Site bugs it found, for when an app uses these features:

- **Firefox 128's click has no `pointerType`.** A hover-opened panel took
  it for not-a-mouse and closed: keep a hovered flag from `pointerenter`
  and `pointerleave` instead.
- **No popovers (below the bar):** a notice shown by CSS alone,
  `hidden [@supports_not_selector(:popover-open)]:block`, and every
  `[popover]` and `[popovertarget]` hidden, or the buttons do nothing.
- **No anchor positioning (Chrome before 125, Firefox 128, Safari before
  26):** a fallback placing dropdowns under the header. Ask for the
  property you use, `@supports not (position-area: bottom)`: Chrome 125 to
  128 have `anchor-name` but only the old `inset-area`.
- **No subgrid in Chrome 114 to 116:** `grid-cols-subgrid` lists stack
  every value on its own line.
- **Chrome 114 to 123 stop starting islands** after 9 to 14 whole loads
  in one tab. Leptos 0.9's loader waits 2 s at most.

Probe before fixing: a small test that prints what the page saw, on the
failing lane and on its current twin. Rerun a failure alone before
believing it.

## Manual Testing

Each hand check done gets its line in the results log, on the device it was
done on (`<check>` one word):

```bash
CI_WHERE=<device> cargo xtask line "hand <check>" green "<what it showed>"
```

**Never a dated result in this file:** it keeps the checks, the log their
results.

### Full build served locally

Build and start, the watch loop stopped (`pgrep -fl cargo-leptos` prints
nothing), or the build rewrites its `target/site`:

```bash
cargo leptos build --split && ./target/debug/app start
```

- **Serve it with the binary cargo-leptos built, never `cargo loco start`:**
  that one rebuilds the server without cargo-leptos's debug
  `--cfg erase_components`, its pages lose the hydration markers, and no
  island wakes. Release builds don't have the flag.

Then, in another terminal:

```bash
for p in / /pkg/app.css /pkg/app.js /pkg/app.wasm /favicon/favicon.ico /robots.txt /nope; do
  printf '%-28s ' "$p"; curl -s -o /dev/null -w '%{http_code} %{size_download}B\n' "http://localhost:5150$p"
done
```

Expected: 200 for all but `/nope`, a 404 with one line of text; with
`-H 'Accept: text/html'` it's the not-found page, still a 404.

### Islands in the browser

Open http://localhost:5150 with the developer console open. Expected: no
errors, and the home page's last line, the `IslandsCheck` lazy island, says
"Islands: running" once its chunk has loaded; "Islands: not running"
before. Running, the whole chain works: server markers, bundle load, the
split chunk, `hydrate()`, hydration.

**Missing island function?** The island is in `views/`. Move it to
`src/islands.rs`.

### Moves in place

Start on `/reset?token=x`, console and network tab open, then:

1. Click the app's name: the home page swaps in, no reload (one document
   request marked by htmx, not a navigation), the address and the title
   follow, and "Islands: running" appears.
2. Scroll a little, click a link, then Back: the page comes back where it
   was scrolled.
3. Send the reset form with a short password: the form comes back with
   the reason, and the address stays `/reset?token=x`.
4. Set the network tab to Slow 4G and click a link: a thin bar crosses
   the top of the screen until the page is in.
5. Set it to Offline and click a link: the page stays, and a line over it
   says the page didn't load. Back online, the next click hides it.
6. Block the htmx script's request (network tab, Block request URL) and
   reload: the same links and the reset form still work, each a whole
   page load.

Expected: no console errors, no CSP violations.

### Rate limiting

Development allows a burst of 300 route requests per IP, refilling one per
second (`settings.rate_limit` in `config/development.yaml`). Against
`cargo loco start`, in one go; `300 200` and `5 429`:

```bash
seq 1 305 | xargs -I{} curl -s -o /dev/null -w '%{http_code}\n' http://localhost:5150/robots.txt | sort | uniq -c
```

Then the 429 page, with `retry-after: 1`, `x-ratelimit-after: 1` and
`cache-control: no-store`; an allowed answer carries no `x-ratelimit-*`:

```bash
curl -i http://localhost:5150/robots.txt
```

`200`: assets are never limited locally (deployed, a generous bucket of
their own, `settings.file_rate_limit`):

```bash
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:5150/pkg/app.css
```

`rate_limit` with its numbers and key source:

```bash
cargo loco middleware -c
```

The auth forms' posts share a smaller bucket (`settings.rate_limit.auth`,
burst 30 in development). 35 sign-ins, `30 400` and `5 429`:

```bash
seq 1 35 | xargs -I{} curl -s -o /dev/null -w '%{http_code}\n' -d 'email=nobody@example.com&password=x' http://localhost:5150/login | sort | uniq -c
```

Then a page, a `200`: the site-wide bucket still has tokens:

```bash
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:5150/robots.txt
```

Locally the key is the TCP peer, so a `CF-Connecting-IP` header is ignored;
on staging and production the key is that header. An IPv6 visitor is keyed
by its /64 network: on a deployed copy, a burst that changes the address
inside one /64 empties one bucket, `120 200` and `5 429`. With
`2001:db8:1:$i::1` instead, all 125 pass:

```bash
for i in $(seq 1 125); do curl -s -o /dev/null -w '%{http_code}\n' -H "CF-Connecting-IP: 2001:db8:1:2::$i" http://127.0.0.1:<port>/robots.txt; done | sort | uniq -c
```

### Outgoing mail

With a catcher on port 1025 (`prerequisites.md`) and the dev server
running:

```bash
curl -s -o /dev/null -w '%{http_code}\n' -d 'name=Ana&email=ana@example.com&password=12341234' http://localhost:5150/register
```

Expected: `200`, and in the catcher's inbox (http://localhost:8025) one
mail from `TODO App <noreply@example.com>` (`settings.mail.from`), its link
starting `http://localhost:5150/verify?token=` (`server.host` as written).

After a change to `src/views/mail.rs`, one mail sent to a real address and
opened in Gmail, Outlook and Apple Mail, in the light and the dark: no test
draws a mail as they do.

### Sign-up when mail is down

The whole path on a running server. The tests take its parts, each with a
mail server of their own: one that refuses (`tests/requests/logs.rs`), one
that says nothing (`forgot.rs` beside it, `tests/models/users.rs`).

With the catcher stopped (`brew services stop mailpit`), sign up as above.
Expected: the same `200` at once, and one WARN line in the server's log,
"auth mailer: a mail was not sent". The catcher back on, `/verify`'s "Send
it again" mails that address at once: a failed send takes its link back.

A mail server that takes the connection and says nothing: a second copy on
5152, its mailer pointed at an address that never answers:

```bash
PORT=5152 MAILER_HOST=192.0.2.1 ./target/debug/app start
```

Sign up on it from another terminal, the time printed:

```bash
curl -s -o /dev/null -w '%{http_code} %{time_total}s\n' -d 'name=Ana&email=ana2@example.com&password=12341234' http://localhost:5152/register
```

Expected: `200` in well under a second, and 5 s later (`SEND_LIMIT`) the
WARN line saying the mail was not sent within 5 s. That mail may still
arrive, so "Send it again" mails a new one only 10 minutes later
(`CUT_LINK_MINUTES`). Stop the copy with Ctrl-C in its own terminal, never
by name: the watch loop runs the same binary.

### Secrets and the SMTP login at boot

Production refuses a secret that is set but not filled in. With a throwaway
database, so nothing lands in the repo:

```bash
LOCO_ENV=production MAILER_HOST=replace_me MAILER_USER=u MAILER_PASSWORD= MAILER_FROM="App <a@example.com>" DATABASE_URL="sqlite:///tmp/prod-check.sqlite?mode=rwc" LEPTOS_SITE_ROOT=site UPLOADS_PATH=/tmp/prod-check-uploads ./target/debug/app start
```

Expected: exit status 1 and
`production won't start: MAILER_HOST, MAILER_PASSWORD empty or still replace_me`.

The SMTP login only runs when deployed, so check it on staging after a
deploy: `journalctl -u app-stg -b | grep 'smtp login check'`. A wrong host
or password is a `WARN` with the reason, and the site still answers.

### Hashed asset names

In its own folder, port (5153) and database, beside the watch loop:

```bash
cargo xtask release-try
```

Then the page's `app.<hash>.css` and `app.<hash>.js`:

```bash
curl -s http://localhost:5153/ | grep -o 'href="/pkg/[^"]*"'
```

And the same hashes in the hash file, plus `split:` and `manifest:`:

```bash
cat target/release/hash.txt
```

Then the release's front end in Chrome, the try still running, in a second
terminal: the browser tests that wake the islands, on a whole load, twenty
loads and a move in place. The lanes run a debug build, so only this shows
a hashed, split WASM that doesn't load. The driver is the `chrome` lane's
(one run of it fetches it). It prints `3 passed`:

```bash
mkdir -p target/e2e/release && { ~/Library/Caches/chromedriver/chromedriver-mac-arm64/chromedriver --port=9553 >target/e2e/release/driver.log 2>&1 & } && E2E_BROWSER=chrome E2E_BASE=http://localhost:5153 E2E_DRIVER=http://localhost:9553 E2E_DIR=$PWD/target/e2e/release E2E_MAILPIT=http://localhost:8100 cargo nextest run --manifest-path e2e/Cargo.toml -E 'test(a_full_load_wakes) + test(the_islands_wake) + test(a_link_moves_in_place)'; pkill -f 'chromedriver --port=9553'
```

Then the three refusals:

1. Stop the try, edit a hash in `target/release/hash.txt` and start the
   release binary alone. "The hash file is stale":
   `DATABASE_URL='sqlite://target/release-try.sqlite?mode=rwc' LEPTOS_SITE_ROOT=target/site-release PORT=5153 ./target/release/app start`.
2. The debug binary on the hashed folder. "A hashed build must be deployed
   together with its hash file":
   `DATABASE_URL='sqlite://target/release-try.sqlite?mode=rwc' LEPTOS_SITE_ROOT=target/site-release PORT=5153 cargo loco start`.
3. With the watch loop stopped, `cargo leptos build` (no `--split`), then
   `./target/debug/app start`. "Built without --split while a lazy island
   exists". Rebuild with `cargo leptos build --split`.

### Security headers

```bash
curl -sI http://localhost:5150/ | grep -iE '^(content-security|x-frame|referrer|permissions|cross-origin|strict-transport|x-content-type)'
```

Expected: all seven, the CSP's `'nonce-…'` different at each request.
`/robots.txt`, `/pkg/app.css` and `/nope` get the strict CSP from the config
instead (`default-src 'none'; …`). On a deployed copy, run it against
`http://127.0.0.1:<port>/`.

Under `cargo leptos watch --split -- start`, with the console open: no CSP
violation, and live reload still works.

After a deploy, scan the public host on https://securityheaders.com and
https://observatory.mozilla.org. CSP and X-Frame-Options must not fail.

**HSTS and `nosniff` may come from the CDN,** so they show up even when the
origin is down.

### Nightly restart

At the hour, the task sends SIGTERM to its own process. Try that any time.
Build:

```bash
cargo build
```

Then start it and send SIGTERM after 5 s:

```bash
./target/debug/app start & sleep 5; kill -TERM $!; wait $!; echo "exit status $?"
```

Expected: `shutting down...` in the log and exit status 0, which the
unit's `Restart=always` turns into a restart. On a deployed copy,
`journalctl -u <unit>` shows `nightly restart scheduled for 03:00 UTC` at
boot, then next morning `nightly restart: stopping` and a fresh boot.

### The app on the phones

Beyond the app lanes' own tests, a script takes the app's pictures and the
rest is by hand: after an app change, and after a deploy that changes the
shell's edges (the header, the footer, anything fixed). The devices are the
settings' `tauri.screens` (`xtask/src/main.rs`): six Simulators, the
iPhone Duo and the iPad mini in its phone's layout among them, the two
`-full` emulators at full density, then this Mac's own app.

The dev loop's site (`host` in `config/development.yaml`), one device at a
time, booted if off and shut down after:

```bash
cargo xtask screens
```

Another site, one a run:

```bash
cargo xtask screens --https://example.com
```

Stopping at each Simulator for its sideways picture (⌘← in DeviceHub, then
Enter):

```bash
cargo xtask screens --turn
```

By hand, a Simulator up, the same for each iPad:

```bash
xcrun simctl boot "iPhone 18 Pro" && open /Applications/Xcode.app/Contents/Applications/DeviceHub.app
```

By hand, an emulator up, the same for `android-tablet-full`:

```bash
A=/opt/homebrew/share/android-commandlinetools && ("$A/emulator/emulator" -avd android-phone-full -gpu swiftshader_indirect >/dev/null 2>&1 &)
```

- **The pictures** land in `src-tauri/target/screens/`, emptied first:
  `<device>-upright.png` and `<device>-sideways.png`, an emulator's
  `<device>-bottom.png` at the page's foot, the Mac's
  `macos-1280x800.png` and `macos-360x480.png`.
- **The site is the run's alone:** the app is built with its address, the
  repo's files left as they are. Its `/up` must answer `ok` first. From
  another Mac, give the dev loop's Mac by its `.local` name, the loop run
  with `BINDING=0.0.0.0`.
- **The Mac's app asks for Screen Recording** for the terminal at its first
  run (System Settings, Privacy & Security); over ssh it's skipped.
- **`SCREENS_WAIT=120` for a slow site,** the longest wait in seconds, 60
  by default. A device this Mac lacks is skipped with a line.
- **A fresh emulator meets Cloudflare's challenge with a box to tick,**
  which only a person passes: the script prints the line that opens it with
  its window. Once is enough.
- **On the half-density emulators the camera's inset is twice a real
  Pixel's.** The `-full` pair shows it at its real size.
- **The emulator's window stays grey on macOS 27 without `-gpu
  swiftshader_indirect`.** Android runs; its screen isn't drawn.
- A `cargo tauri ios dev` or `android dev` run leaves its device up and
  holds the app's install: stop it first.

1. **The start page:** "Connecting…", then the site. The network off
   before the start: "No internet connection"; back on: the site at once.
2. **The top, upright:** the header below the status bar, never under the
   clock or the Dynamic Island (`--safe-area-top`). Scrolled, the page
   fades out under the status bar: iOS's blur, and on Android the page's
   `theme-color` fading down from the clock (`android-phone-full-bottom.png`).
3. **The foot:** scrolled to the end, the footer above the iPhone's home
   indicator and Android's navigation bar. Not handled yet
   (`development.md`, "The app"): write down what each device shows.
4. **On its side, both ways round:** the camera's side clear, the other
   side at the column's gap.
5. **A link that leaves the site, on the iPhone and iPad:** a phone number
   opens the dialer, a mail address the mail app, another site the browser,
   and the page is still there when you come back. **A real tap only:**
   WebKit drops a script's click on a link that opens a new tab. Android's
   are its app lane's tests.
6. **"Take Photo", on a real iPhone:** signed in, the account's picture
   field, then the camera: the system asks once for it, and the photo taken
   is the account's picture. No Simulator has a camera. On Android the lane
   opens the picker and goes back; a picture chosen in it is by hand.
7. **The app on a real iPhone,** before any upload to the store: installed
   by cable or TestFlight, started twice, then turned on its side: the text
   clear of the camera. No lane runs one, and the iOS 27 SDK may ask more
   of it (`development.md`, "The app").
8. **The oldest systems,** before any upload to the store: the app on
   Android 15 (the `android-phone-low` emulator) and on iOS 26 where its
   runtime is installed. It starts, the header clear of the status bar, a
   field typed in above the keyboard, Back to the page before, then to the
   home screen, and started again. The lanes run the newest systems alone.
9. **The site from the home screen,** after a change to the safe-area CSS:
   installed on an iPhone and an Android phone, its top and foot clear.
10. **The icon,** after `cargo xtask icons`: the app's on an iPhone's and
    an Android phone's home screen, in the light and the dark look.

**Until `SITE` is a real site, the app built by hand stops at "The site
isn't reachable right now"** (example.com has no `/up`). The pictures
don't: they open the dev loop. The same wait with the site up: the
webview's console (`development.md`, "The app").

### The app on the desktops

No lane runs one: by hand on macOS, Windows and Linux, before the app goes
to anyone there. On Linux (Ubuntu 22.04 or newer, Debian 12 or newer) the
AppImage from `cargo xtask linux`, made executable and double-clicked:
Docker builds it but shows no window.

1. **The start page:** "Connecting…", then the site.
2. **The window:** at its size from `tauri.conf.json`, and dragged down to
   its smallest (360×480), the phone's layout.
3. **A call or a mail:** a tap on a phone number or a mail address opens
   the system's app, the page still there.
4. **Another site's link:** opens the browser, the page still there.
5. **The icon:** in the window's title bar and the dock or taskbar.
6. **On Windows, the connection lost and back:** F5 loads the page again.

Write down what a Linux distribution and its desktop show: this is the
third WebKit after Safari's and the iOS webviews', and untested so far.

## Planned Tests

The tests to add with the features they cover.

- **Each new page:** a request test for status, `lang` and one distinctive
  string.
- **Each new island:** its request test checks the server render:
  `<leptos-island data-component="Name_` (prefix only, the name carries a
  hash) and `<leptos-children>`, which proves the content went in as
  children and stayed out of the wasm.
