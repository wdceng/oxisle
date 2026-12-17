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
| `tests/`, `Cargo.toml` | the scripts' own tests, run here alone; a project runs none of them |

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

## Tests

A scratch project pins a scratch copy of this tree and runs every script the docs' way, with stand-ins for cargo, npm, ssh and the Mac's chip. Prints nextest's summary, then node's:

```bash
cargo nextest run && node --test tests/js/
```

- **The guard:** `tests/guard.rs` fails on a private name, a machine's name or a private disk path in any tracked file.

## The API

The functions project scripts call keep their names and shape: `line`, `step`, `stop_step`, `stop_tree`, `lane_lines`, `nextest_counts`, `branch_of`, `mac_of`, `in_time`. A change to one is a new pinned version.

## Fixed here, never a setting

- **A changed test is never carried:** `--carried-from` refuses any path under a `tests/` or `test/` folder.
- **npm is optional:** with `ci_npm=''`, a run skips `npm ci`, the lint and npm's audit; `check.sh`'s lint follows `ci_lint_paths` alone.
- **The lane note** (`refs/notes/ci-lane`): a browser change is red until its hash's note names its tests, and a late note reruns it.
