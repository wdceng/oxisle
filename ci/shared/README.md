# Shared CI

The CI every project runs its commits with: one Rust library here, run by a small `xtask` in each project, pinned by cargo's `rev` and lock. The move from the sh version: `docs/changes/2026-12-17-rust-shared-ci.md`.

| File | Job |
|---|---|
| `Cargo.toml`, `src/` | the library each project's xtask pins; each word's rules in its file's header |
| `templates/xtask/` | the project's files: `Cargo.toml`, `src/main.rs`, `config.toml`, `lib.sh`, `watch.plist` |
| `xtask/` | this repo's own CI, pinned to its last tag |
| `tests/` | the tests, run here alone; a project runs none of them |

## How a project pins

| Project file | Holds |
|---|---|
| `xtask/Cargo.toml` | `templates/xtask/Cargo.toml`: `shared-ci` by `git` and `rev` (the full hash of a tag), a workspace of its own |
| `xtask/Cargo.lock` | the pin, locked; listed in the settings' `locks` |
| `xtask/src/main.rs` | `templates/xtask/src/main.rs`: the project's `Settings`, every field set (`src/settings.rs` says what each is) |
| `.cargo/config.toml` | `templates/xtask/config.toml`'s two tables: the `xtask` alias, git by its command line |
| `ci/lib.sh` | `templates/xtask/lib.sh` as it is, where the project's scripts call the words; else none |
| `ci/watch.plist` | `templates/xtask/watch.plist`, its NAME, RUN_REPO and MAIN filled in |

- **A hash, never a tag:** a tag can move, a hash cannot; the tag goes in a comment beside it.
- **The pin is the lock's:** every build is `--locked`, so a new `rev` needs its lock moved too.
- **Each job by its own pin (the hop):** `run <hash>` builds that hash's own xtask once, keeps it in `target/ci/bin/`, and runs it in its place; `watch` and `merge` run main's; `check` the working tree's.
- **Every setting is set, none has a default:** a field a new version adds stops the build until the project sets it.
- **Private repo over ssh:** the pin's URL is `ssh://`; each Mac's own key fetches it.

The lock moved to a new `rev` in `xtask/Cargo.toml`; prints the package it updated:

```bash
cargo update --manifest-path xtask/Cargo.toml -p shared-ci
```

## Commands

From the project's root. The words, each with its line; exits 2:

```bash
cargo xtask
```

### The checks

Before a commit, by the working tree's xtask: fmt, clippy on both halves, and the browser tests', the app's, the lint and shellcheck where their files changed. Prints the checks that ran, or the first red one:

```bash
cargo xtask check
```

### The runs at a hash

In the run Mac's checkout: the suite, the lint, the app's tests, the advisories and the lane, each a line in the results log, the verdict a git note on the hash (`refs/notes/ci`). Exits 1 where red; the flags (`--app`, `--lane`, `--carried-from`) in `src/run.rs`'s header:

```bash
cargo xtask run <hash> <branch>
```

- **A run hands its steps `CI_HASH`, `CI_BRANCH`, `CI_WHERE` and `CI_BIN`:** a project's own tests of a script that calls `line` clear `CI_HASH`, `CI_BRANCH` and `CI_WHERE`, else they log the run's; they call the binary by `CI_BIN` where it is set.
- **`cargo xtask bin` from many processes at once, `target/xtask` missing:** on macOS one can be killed (exit 137, nothing printed; 1 in 24 here, 2026-12-17); a test suite calls it once before its tests, or takes `CI_BIN`.

### The watcher

launchd runs `ci/watch.plist` every 2 minutes on the run Mac: it fetches main, checks it out in `target/ci/main`, builds its xtask in `target/ci/build` and runs its `watch origin/main`, so a red branch left checked out never stops it. Each pass starts one run on the oldest task branch's tip with no verdict (carried, no test run, where it changes only the carry paths since its nearest ancestor's own green run, from `v1.6.0`), one waiting for its lane note, or one red whose lane note came after. A run stopped (a restart) is started again on the next pass, and a carry the hash's own settings refuse runs in full (from `v1.7.0`); a pass that starts none audits main's advisories once a day. It never merges. Its log is `/tmp/<name>-ci-watch.log`.

The plist swapped (on the maintainer's word); prints nothing:

```bash
launchctl bootout gui/$(id -u)/local.<name>.ci-watch; cp ci/watch.plist ~/Library/LaunchAgents/local.<name>.ci-watch.plist && launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/local.<name>.ci-watch.plist
```

### Pushing with the lane note

A task's branch pushed with its tip's lane note (from `v1.6.0`), so a browser change's run has its filter from its start: the remote's notes fetched, the note written (`none` for no lane), the branch and `refs/notes/ci-lane` pushed to the remote and the run origin. Prints one line a remote:

```bash
cargo xtask push <branch> --lane <part of a test's name>
```

### Waiting for a run

From the project's repo (from `v1.6.0`): the hash's mark fetched from the run Mac every 20 seconds until its run marks it, then its verdict and lines printed. Exits 0 green, 1 red, 3 waiting for its lane note, 124 after two hours with none:

```bash
cargo xtask wait <hash>
```

### Merging

A green hash into main, by main's own xtask (never HEAD's), `--no-ff --no-edit`; then the branch deleted everywhere, a clean checkout of it here switched to main first (from `v1.6.0`). Prints the merged main's hash, or why not:

```bash
cargo xtask merge <hash> <branch> main
```

### Advisories

Part of every run, and of the watcher once a day on main: cargo audit over the settings' `locks` (the accepted ids in `.cargo/audit.toml`), npm audit where `npm` is set (the accepted ids in `.claude/deps.md`).

- **One cargo audit at a time on the Mac, every project's** (from `v1.3.1`): each waits on `advisory-db.shared-ci.lock` beside the database (`CARGO_HOME`, else `~/.cargo`), since cargo audit locks its database while it fetches but not while it reads it after; a read beside another's fetch once found an advisory file empty.

### The queries' cache

`.sqlx/` rewritten from a copy of the development database (the settings' `prepare`); prints one line, or why nothing was prepared:

```bash
cargo xtask prepare
```

### The site

The throwaway site the lanes and the scan test, one way for every project (the settings' `site`, from `v1.9.0`): built into `target/e2e` with `LOCO_ENV=e2e`, a fresh database and Mailpit a run, served until a TERM. The scan's site, on the scan's ports, its files in `target/security/`; set `site_command` to it:

```bash
cargo xtask scan-site
```

- **The words a lane calls:** `site-build` (refused while a lane or the scan runs here; `E2E_BUILT=1` skips it), `site-seed <lane>`, `site-serve <lane> <smtp> <web>`, `site-up <lane> <site> [<driver>]`, `ports-free <port>…`, `lane-hold <name> <pid>`, `lanes-running`.
- **One lock a run:** `target/e2e/running/<name>.lock`, held while its process lives, in place of reading other runs' command lines.
- **The server reads** `E2E_PORT`, `E2E_SMTP_PORT` and `E2E_LANE_DIR`; its process id is in the lane's `server.pid`, and a TERM resumes it first (a test may have paused it).

### The lanes

The browser lanes' table (the settings' `lanes`): each lane by name and number, its ports each kind's first plus its number, its device, the lanes that run alone, and the lanes the project's own command runs (`own_lanes`, `own_command`: an app's, or a device only the project drives). A runner, shell or Rust, asks; prints the five ports:

```bash
cargo xtask lane-ports firefox
```

- **The other words:** `lane-device <lane>` (`simulator <name>`, `emulator <avd> <port>` or `none`; the device's variable names another), `lane-own <lane>` (0 where the project runs it), `lane-beside <lane>` (0 where it may start beside the lanes held here).
- **A `-low` or `-beta` lane** is its top-bar twin's kind; each has its own row and number.
- **`lane-driver <lane>`:** the driver's words (tab-separated), then the browser's binary (`E2E_BINARY`); chromedriver and msedgedriver fetched by `curl` where the browser moved on, the low bar's binaries in `E2E_LOW` at their `floors`, the beta bar's in `E2E_BETA` and `/Applications`; a device lane's Simulator takes safaridriver, an emulator brings its own.
- **`lane-boot <lane>`:** boots the lane's device, prints `<id>\t<driver>`, holds it until a TERM, then shuts it down (130). A Simulator by its name on the settings' `ios` runtime (top, low; `E2E_IOS`, `E2E_IOS_LOW`); an emulator cold, the site's port reversed, its Chrome held (the low bar's refused unless `android_low_chrome`) and its chromedriver fetched. `lane-stop <lane> <id>` shuts a left device down. `lane-summary <lane> [<folder>]` prints a lane's summary from its folder's files, as a bar does; for a project's own lanes (from `v1.12.0`; a folder of its own under `target/e2e`, `app-ios-27-release`, from `v1.13.0`).
- **`lane <lane> [nextest's arguments]`:** one lane, start to end, in `target/e2e/<lane>/`: its name held, the site built (unless `E2E_BUILT=1`), seeded and served, its device and driver up, the boot test (`boot_test`) alone, then the tests on the lane's nextest profile (`manifest`; `tests_filter` where given no arguments), the summary's `== <lane>:` line; everything it started stopped however it ends. A Simulator lane whose first session fails boots again once, what it saw in `boot-why.txt`. An emulator's crash buffer goes to `crash.txt`; a lane whose tests wrote `no-session.txt` gets one BROKEN line (from `v1.11.0`). The open-files limit is raised to 65536, or macOS's most. A lane in `own_lanes` goes to `own_command`.
- **`lane <bar>`:** a bar from the settings' `bars`, built once, its families one after another, a family's lanes side by side (each its `run.txt`), started apart (`E2E_DEVICE_GAPS` after each device's lane, `E2E_STAGGER` after a browser's), each boot said as it comes, then each lane's summary. `E2E_LANES` names the lanes instead; `E2E_MAC=m1|m5` takes the Mac's half (`halves`); the big M1 runs a `big_mac` bar all at once.
- **App lanes side by side** (from `v1.14.0`): lanes in `alone` run beside no other, but those in one `beside` group run beside each other in one checkout (Android's app beside the iPhone's); each takes its build's turn with `lane-turn app-build <pid>` (waits while another holds it, then holds it while `pid` lives), so two builds never run at once. `emulator-crashes <folder> <pid>` prints macOS's crash reports of that emulator since the lane's seed; a shared lane adds them to its `crash.txt`.
- **`full m1|m5`:** the Mac's rounds of the full run (`full`), each a bar shown as it runs, each lane's line and each round's to the results log.

### The scan

The site scanned by ZAP and Nuclei in Docker, on the maintainer's word alone (the settings' `scan`); prints what each scanner found and one line, green or red, to the results log. Its files in `target/security/`:

```bash
cargo xtask scan
```

- **The project's commands, each an argv from its root** (from `v1.8.0`, every project sets them): `lane_command` (`&["e2e/run.sh"]`, the lane and a filter appended), `site_command` (`&["security/site.sh"]`), `sign_in_command` (`&["security/sign-in.sh"]`); `&[]` where the project has none. A program with a `/` is the project's, else the PATH's.
- **The scan needs the `site` settings** (from `v1.9.0`): its health page is the site's, and `Scan.mail` holds `scan-site`'s Mailpit ports.
- **The site command (`cargo xtask scan-site`, or the project's own):** checks its mail's ports free (the scan refuses a taken `port` itself), builds (unless `E2E_BUILT=1`) and starts the throwaway site with a fresh database, bound where `E2E_BINDING` says, the raised rate variables and `RUST_LOG` as given; runs until a TERM. Its log, `target/security/server.log`, has a `finished processing request` line a request with `status=`, `http.method=` and the settings' `path_field=`, and a `cross-site post refused` line for each refusal.
- **The sign-in command** (where `signed_in` is set) signs in against `SCAN_SITE` and prints the cookie as `name=value`; **`security/probes.sh`** (where `probes` is set) checks `SCAN_SITE`, exit 0 green. Nuclei's config is the crate's.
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

- **Refused forged posts go at least 1.1 s apart** (from `v1.4.0`), so a site that logs one refusal a second logs each.
- **A lane's guard against a running scan** matches the site command (the scan's own process is the xtask).
- **The pins are the crate's:** ZAP and Nuclei by tag and digest, the templates by their tag (`E2E_NUCLEI_TEMPLATES`, else `~/nuclei-templates-v10.5.3`), checked before the site starts.
- **Docker on the PATH first** (from `v1.6.0`): over ssh it is there only in a login shell, `ssh <mac> 'bash -lc "cargo xtask scan"'`; the scan names it, never a missing image.

## The scripts' words

A project's shell scripts source `ci/lib.sh` (with `root` set) and call the binary as `"$ci_bin"`:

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

- **A step waits in the background:** `"$ci_bin" step -- … & wait $!`, the script's trap sending it a TERM, so a TERM to the script stops the step at once.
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
- **This repo pins itself:** its own `xtask/`, at its last tag, runs and merges it as any project's does; never at the branch's own code. Its watcher is `ci/watch.plist`.
- **The guard:** `tests/guard.rs` fails on a private name, a machine's name or a private disk path in any tracked file.

## Fixed here, never a setting

- **A changed test is never carried:** `--carried-from` refuses any path under a `tests/` or `test/` folder.
- **npm is optional:** with `npm: false`, a run skips `npm ci`, the lint and npm's audit; `check`'s lint follows `lint_paths` alone.
- **The lane note** (`refs/notes/ci-lane`): a browser change is red until its hash's note names its tests, and a late note reruns it.
- **The sh version is gone** (from `v1.7.0`): every project runs the Rust one; `v0.1.0` keeps it for the record.
