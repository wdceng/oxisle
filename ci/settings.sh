# shellcheck shell=bash
# shellcheck disable=SC2034 # each read by shared CI, named below
# This project's CI settings, read by ci/lib.sh before shared CI loads
# (ci/shared/templates/settings.sh names each and its readers). Every one
# is set: shared CI's lib.sh stops on one left out. '' means none. Globs
# and lists are words, spaced.

# The project's short name: the watcher's label, its log and its
# temporary copies of ci/lib.sh.
ci_name=oxisle
# None: this project ships shared CI's files in ci/shared/, never cloned.
ci_shared_url=''

# The Mac that keeps the results log, by its chip, and the log's path
# under its home folder.
ci_log_mac=M5
ci_log=Developer/oxisle-ci-results.log
# The Mac the runs are on, any other refused.
ci_run_mac=M5
# The browser lane a run's --lane runs (e2e/run.sh's).
ci_lane=chrome
# The app's folder, and the files outside it its tests read.
ci_app=src-tauri
ci_app_sources=''
# The run Mac's checkout, under its home folder, and its origin ('' where
# its origin is the project's repo).
ci_run_repo=Developer/oxisle-ci
ci_run_origin=''
# The project repo's remote, and the branch every task merges into.
ci_remote=origin
ci_main=main
# The folder the checks build in.
ci_check_target=target/claude
# The browser half's wasm clippy: its features, and its crates ('' for
# the root's alone).
ci_wasm_features=hydrate
ci_wasm_package=''
# The browser tests' crate.
ci_e2e=e2e
# The paths whose change runs the JS and CSS lint.
ci_lint_paths='*.js *.mjs *.cjs *.json *.jsonc *.css *.d.ts .prettierrc .prettierignore'
# The scripts shellcheck leaves out: files only sourced, and shared CI's
# copy, checked in its own repo.
ci_shellcheck_skip='ci/lib.sh ci/settings.sh e2e/lib/site.sh ci/shared/lib.sh ci/shared/run.sh ci/shared/merge.sh ci/shared/watch.sh ci/shared/check.sh ci/shared/templates/lib.sh ci/shared/templates/settings.sh'
# A browser change's paths: a verdict there is green only with its lane.
ci_browser_paths='src/islands.rs src/islands/* src/views/* src/render.rs public/* style/* e2e/*'
# A run waits while the run Mac is on battery.
ci_battery=wait
# What a commit may change and still carry an earlier run's verdict.
ci_carry_paths='*.md docs/* .claude/*'
# npm packages: installed, linted and audited at each hash.
ci_npm=1
# The Cargo locks cargo audit reads.
ci_locks='Cargo.lock src-tauri/Cargo.lock e2e/Cargo.lock'

# ci/prepare.sh's: the development database it copies, and the folder of
# the migrations whose newest the copy must hold.
ci_dev_database=app_development.sqlite
ci_migrations=migration/src
