# shellcheck shell=bash
# shellcheck disable=SC2034 # each read by shared CI, named below
# This project's CI settings, read by ci/lib.sh before shared CI loads.
# Every one is set: shared CI's lib.sh stops on one left out. '' means
# none. Globs and lists are words, spaced.

# The project's short name: the watcher's label (local.<name>.ci-watch),
# its log and its temporary copies of ci/lib.sh. Read by watch.sh and the
# plist.
ci_name='<name>'
# Where shared CI is cloned from, at the hash ci/pin names. Read by ci/lib.sh.
ci_shared_url='<git url of shared CI>'

# The Mac that keeps the results log, by its chip (its ssh alias the chip's
# name in lower case), and the log's path under its home folder
# (E2E_RESULTS_LOG on the command for another). Read by lib.sh's to_log.
ci_log_mac=M5
ci_log='Developer/<name>-ci-results.log'
# The Mac run.sh runs on, any other refused. Read by run.sh, watch.sh,
# merge.sh.
ci_run_mac=M5
# The browser lane run.sh's --lane runs (e2e/run.sh's). Read by run.sh.
ci_lane=''
# The app's folder: its Rust tests run and its fmt and clippy checked on a
# change there. Read by run.sh and check.sh.
ci_app=''
# The files outside the app's folder its tests read (`include_str!`),
# globs, whose change runs its tests too. Read by run.sh.
ci_app_sources=''
# The run Mac's checkout, under its home folder, where run.sh marks each
# hash's verdict. Read by merge.sh and the plist.
ci_run_repo='Developer/<name>-ci'
# The run checkout's origin, where merge.sh pushes the merged main (an ssh
# alias and a path); '' where its origin is the project's repo. Read by
# merge.sh.
ci_run_origin=''
# The project repo's remote merge.sh merges on and check.sh compares with;
# the run checkout's is always origin. Read by merge.sh, check.sh.
ci_remote=origin
# The branch every task's branch merges into. Read by run.sh, watch.sh,
# merge.sh, check.sh and the plist (MAIN).
ci_main=main
# The folder check.sh builds in (apart from the watch loop's and the
# runs'). Read by check.sh.
ci_check_target=target/claude
# The browser half's wasm clippy: its features ('' for no browser half)
# and its crates, a `-p` each ('' for the root's alone). Read by check.sh.
ci_wasm_features=''
ci_wasm_package=''
# The browser tests' crate, checked where its folder changed. Read by
# check.sh.
ci_e2e=''
# The paths whose change runs the JS and CSS lint, globs. Read by check.sh.
ci_lint_paths=''
# The scripts shellcheck leaves out, files only sourced, checked through
# the scripts that source them (-x). Read by check.sh.
ci_shellcheck_skip='ci/lib.sh ci/settings.sh'
# A browser change's paths, globs: a verdict there is green only with its
# lane run. Read by run.sh.
ci_browser_paths=''
# Whether a run waits while the run Mac is on battery (wait) or runs
# anyway (run). Read by watch.sh.
ci_battery='wait'
# What a commit may change and still carry an earlier run's verdict
# (`--carried-from`), globs; a changed test always runs again. Read by
# run.sh.
ci_carry_paths='*.md docs/* .claude/*'
# Whether the project has npm packages: 1 installs them, runs their lint
# and audits them at each hash. Read by run.sh and advisories.mjs.
ci_npm=''
# The Cargo locks cargo audit reads, from the project's root. Read by
# advisories.mjs.
ci_locks='Cargo.lock'
