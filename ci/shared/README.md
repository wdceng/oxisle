# Shared CI

The scripts every project runs its commits with: one copy here, pinned by hash in each project. The full doc comes later; this is how a project pins.

| File | Job |
|---|---|
| `run.sh` | a commit's runs by its hash, its verdict a git note (`refs/notes/ci`) |
| `merge.sh` | only a green hash merges into main |
| `watch.sh` | the watcher: starts the runs a push needs |
| `check.sh` | fmt, clippy, wasm clippy, shellcheck, lint before a commit |
| `lib.sh` | the shared functions |
| `advisories.mjs` | cargo audit over each lock, npm audit where on |
| `templates/` | the project's `ci/settings.sh`, `ci/lib.sh`, `ci/pin`, `ci/watch.plist` |
| `Cargo.toml`, `src/` | the Rust version: the library each project's xtask pins (below) |
| `templates/xtask/` | the Rust version's project files |
| `tests/` | the tests of both, run here alone; a project runs none of them |

## How a project pins

| Project file | Holds |
|---|---|
| `ci/settings.sh` | its settings, every one set (`templates/settings.sh`) |
| `ci/pin` | one line: the full hash, then its tag as a label |
| `ci/lib.sh` | `templates/lib.sh` as it is: the settings, then shared CI at the pin |
| `ci/watch.plist` | `templates/watch.plist`, its NAME, RUN_REPO and MAIN filled in |

- **A hash, never a tag:** a tag can move, a hash cannot, so a run by hash stays exact.
- **Cloned once a hash:** `ci/lib.sh` clones the pin into `~/Developer/shared-ci@<hash>` where it is missing (git 2.49 or later).
- **Each run by its own pin:** `run.sh` reads the settings and the pin at the hash it runs; `watch.sh` at main; `merge.sh` at HEAD; `check.sh` in the working tree.
- **Callers keep working:** a project script sources `$root/ci/lib.sh` as before.

## Commands

Run from the project's repo. Each script's header has its flags and rules in full; the full doc comes later.

### The checks

Before a commit; prints `check.sh: green: <checks>` or the red check:

```bash
bash ci/lib.sh check
```

### The runs at a hash

In the run Mac's checkout; prints each run's line, the verdict a note on the hash:

```bash
bash ci/lib.sh run <hash> <branch>
```

### The watcher

launchd runs it every 2 minutes from `ci/watch.plist`; prints what it started:

```bash
bash ci/lib.sh watch origin/main
```

### Merging

A green hash into main; prints the merged main's hash:

```bash
bash ci/lib.sh merge <hash> <branch> main
```

### Advisories

Part of every run, and of the watcher once a day on main: `advisories.mjs`, cargo audit over `ci_locks`, npm audit where `ci_npm` is set, the accepted npm ids in `.claude/deps.md`.

## The Rust version (in progress)

The same jobs as a library crate, run by a small `xtask` in each project; the projects move to it one by one (`docs/changes/2026-12-17-rust-shared-ci.md`).

| Project file | Holds |
|---|---|
| `xtask/Cargo.toml` | `templates/xtask/Cargo.toml`: shared CI by `rev`, a workspace of its own |
| `xtask/src/main.rs` | `templates/xtask/src/main.rs`: the project's `Settings`, every one set |
| `.cargo/config.toml` | `templates/xtask/config.toml`'s two tables: the `xtask` alias, git by its command line |
| `ci/lib.sh` | `templates/xtask/lib.sh`: the binary's path in `ci_bin`, for the project's scripts |

- **The pin is the lock's:** every build is `--locked`, so a new `rev` needs its lock moved too (below).
- **Each run by its own pin:** `run <hash>` builds that hash's own xtask once, keeps it in `target/ci/bin/`, and runs it in its place.
- **From the project's root:** the alias's paths are the root's; a script calls `"$ci_bin"` from anywhere.
- **A script's step waits in the background:** `"$ci_bin" step -- … & wait $!`, its trap sending the word a TERM, so a TERM to the script stops the step at once.

The lock moved to a new `rev` in `xtask/Cargo.toml`; prints the package it updated:

```bash
cargo update --manifest-path xtask/Cargo.toml -p shared-ci
```

The words, each with its line; exits 2:

```bash
cargo xtask
```

A run's line, printed and sent to the results log; exits 1 where red:

```bash
cargo xtask line suite green "49 passed"
```

A command as a step, stopped with everything it started on a TERM; exits with its code, 130 stopped:

```bash
cargo xtask step -- cargo nextest run
```

A commit's runs, in the run Mac's checkout, as `run.sh`'s (its flags the same, `src/run.rs`'s header); prints each run's line, the verdict a note on the hash; exits 1 where red:

```bash
cargo xtask run <hash> <branch>
```

- **A run hands its steps `CI_HASH`, `CI_BRANCH`, `CI_WHERE` and `CI_BIN`:** a project's own tests of a script that calls `line` clear `CI_HASH`, `CI_BRANCH` and `CI_WHERE`, else they log the run's hash; they call the binary by `CI_BIN` where it is set.
- **`cargo xtask bin` from many processes at once, `target/xtask` missing:** on macOS one can be killed (exit 137, nothing printed; 1 in 24 here, 2026-12-17); a test suite calls it once before its tests, or takes `CI_BIN`.

- **The advisories in Rust:** `src/advisories.rs` reads cargo audit's and npm audit's JSON as `advisories.mjs` does; the `.mjs` stays for the shell version.

The checks before a commit, by the working tree's xtask; prints the checks that ran, or the first red one:

```bash
cargo xtask check
```

The queries' cache, `.sqlx/`, rewritten from a copy of the development database (the settings' `prepare`); prints one line, or why nothing was prepared:

```bash
cargo xtask prepare
```

The site scanned by ZAP and Nuclei in Docker, on the maintainer's word alone (the settings' `scan`); prints what each scanner found and one line, green or red, to the results log:

```bash
cargo xtask scan
```

- **`security/site.sh`, the project's:** checks its mail's ports free (the scan refuses a taken `port` itself), builds (unless `E2E_BUILT=1`) and starts the throwaway site with a fresh database, bound where `E2E_BINDING` says, the raised rate variables and `RUST_LOG` as given; runs until a TERM. Its log, `target/security/server.log`, has a `finished processing request` line a request with `status=`, `http.method=` and the settings' `path_field=`, and a `cross-site post refused` line for each refusal.
- **`security/sign-in.sh`** (where `signed_in` is set) signs in against `SCAN_SITE` and prints the cookie as `name=value`; **`security/probes.sh`** (where `probes` is set) checks `SCAN_SITE`, exit 0 green. `zap.yaml` stays the project's plan; Nuclei's config is the crate's.
- **A lane's guard against a running scan** matches `security/site.sh` (the scan's own process is the xtask now, no `security/scan.sh`).
- **The pins are the crate's:** ZAP and Nuclei by tag and digest, the templates by their tag (`E2E_NUCLEI_TEMPLATES`, else `~/nuclei-templates-v10.5.3`), checked before the site starts.

A green hash merged into main, by main's own xtask (never HEAD's); prints the merge, or why not:

```bash
cargo xtask merge <hash> <branch> main
```

- **The watcher** is `templates/xtask/watch.plist`: every 2 minutes it fetches main, builds main's xtask in `target/ci/main` and runs its `watch origin/main`, so a red branch left checked out never stops it.
- **Each word as its script:** `watch.rs`, `merge.rs` and `check.rs` keep `watch.sh`'s, `merge.sh`'s and `check.sh`'s rules and words (their headers).

## Tests

A scratch project pins a scratch copy of this tree and runs every script the docs' way, with stand-ins for cargo, npm, ssh and the Mac's chip. Prints nextest's summary, then node's:

```bash
cargo nextest run && node --test tests/js/
```

- **The Rust tests** (`tests/xtask.rs`) build a scratch project's xtask by its `file://` pin, the registry vendored, no network; the run's tests use the world's demo xtask and its two settings variants (`full`, `app`), built once.
- **This repo pins itself:** its own `xtask/`, at its last tag, runs and merges it as any project's does (`cargo xtask merge`); never at the branch's own code. Its watcher is `ci/watch.plist`.
- **The guard:** `tests/guard.rs` fails on a private name, a machine's name or a private disk path in any tracked file.

## The API

The functions project scripts call keep their names and shape: `line`, `step`, `stop_step`, `stop_tree`, `lane_lines`, `nextest_counts`, `branch_of`, `mac_of`, `in_time`. A change to one is a new pinned version. In the Rust version they are the binary's words (`cargo xtask` lists them); `step` and `in-time` run a program, never a shell function.

## Fixed here, never a setting

- **A changed test is never carried:** `--carried-from` refuses any path under a `tests/` or `test/` folder.
- **npm is optional:** with `ci_npm=''`, a run skips `npm ci`, the lint and npm's audit; `check.sh`'s lint follows `ci_lint_paths` alone.
- **The lane note** (`refs/notes/ci-lane`): a browser change is red until its hash's note names its tests, and a late note reruns it.
