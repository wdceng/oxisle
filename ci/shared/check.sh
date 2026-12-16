#!/usr/bin/env bash
# The checks a task passes before its commit (README.md, The checks), in
# one command from the project's repo, by the shared CI its working tree
# pins:
#
#   bash ci/lib.sh check
#
# cargo fmt's check, clippy on the workspace and on the browser half
# (wasm32, the settings' ci_wasm_features, where the project has one), the
# browser tests' crate's fmt and clippy where its folder changed, the
# app's (ci_app) where its folder changed, the JS and CSS lint where a
# path ci_lint_paths names changed, and the scripts' shellcheck where one
# changed: changed since the branch left main, committed or not, new files
# too (every file where there is no main to compare with). Its builds in
# ci_check_target, never a CARGO_TARGET_DIR the caller set; each check's
# output in <that folder>/check/<check>.txt. Stops at the first check that
# fails, one line naming it, exit 1; green, one line naming what ran.
# Exits 2 on a wrong call. Plain bash 3.2 too.
set -euo pipefail

self=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/check.sh
if (($# > 0)); then
  echo "usage: bash ci/lib.sh check, from the project's repo" >&2
  exit 2
fi
if ! root=$(git rev-parse --show-toplevel 2>/dev/null); then
  echo "check.sh: run it from the project's repo" >&2
  exit 2
fi
cd "$root"
# shellcheck source=templates/lib.sh
source "$root/ci/lib.sh" || exit 2
ci_pinned_only "$self"
export CARGO_TARGET_DIR=$root/$ci_check_target
out_dir=$CARGO_TARGET_DIR/check
mkdir -p "$out_dir"

# The files changed since the branch left main, committed or not, and the
# new ones; every file where there is no main to compare with.
if base=$(git merge-base HEAD "$ci_remote/$ci_main" 2>/dev/null); then
  files=$(git diff --name-only "$base" && git ls-files --others --exclude-standard)
else
  files=$(git ls-files)
fi

# Whether a changed file matches one of the globs given.
touched() {
  any_matches "$@" <<<"$files"
}

# A command run in a folder of the project's.
inside() {
  (cd "$1" && shift && "$@")
}

# A check, its output kept: the first that fails ends the run.
ran=()
check() {
  local name=$1 out="$out_dir/$1.txt"
  shift
  if ! "$@" >"$out" 2>&1; then
    echo "check.sh: red at $name: $* ($out)" >&2
    exit 1
  fi
  ran+=("$name")
}

check fmt cargo fmt --all -- --check
check clippy cargo clippy --workspace --all-targets -- -D warnings
if [[ -n $ci_wasm_features ]]; then
  wasm_packages=()
  read -r -a wasm_names <<<"$ci_wasm_package"
  for package in ${wasm_names[@]+"${wasm_names[@]}"}; do
    wasm_packages+=(-p "$package")
  done
  check clippy-wasm cargo clippy ${wasm_packages[@]+"${wasm_packages[@]}"} --lib --target wasm32-unknown-unknown --no-default-features --features "$ci_wasm_features" -- -D warnings
fi
if [[ -n $ci_e2e ]] && touched "$ci_e2e/*"; then
  check e2e-fmt inside "$ci_e2e" cargo fmt --all -- --check
  check e2e-clippy inside "$ci_e2e" cargo clippy --all-targets -- -D warnings
fi
if [[ -n $ci_app ]] && touched "$ci_app/*"; then
  check app-fmt inside "$ci_app" cargo fmt --all -- --check
  check app-clippy inside "$ci_app" cargo clippy --workspace --all-targets -- -D warnings
fi
# The globs read as words, never matched against this folder's files.
read -r -a lint_globs <<<"$ci_lint_paths"
if ((${#lint_globs[@]} > 0)) && touched "${lint_globs[@]}"; then
  check lint npm run lint
fi
# Every script, tracked or new, but the settings' skips, where one changed.
if touched '*.sh'; then
  read -r -a skips <<<"$ci_shellcheck_skip"
  scripts=()
  while read -r script; do
    for skip in ${skips[@]+"${skips[@]}"}; do
      [[ $script != "$skip" ]] || continue 2
    done
    scripts+=("$script")
  done < <(git ls-files --cached --others --exclude-standard '*.sh')
  # ci/lib.sh's sources found: the settings in ci/, shared CI's lib by the
  # pinned copy's templates/ (templates/lib.sh's source directives).
  check shellcheck shellcheck -x -S warning -P ci -P "$ci_home/templates" ${scripts[@]+"${scripts[@]}"}
fi
echo "check.sh: green: ${ran[*]}"
