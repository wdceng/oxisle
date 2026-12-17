# shellcheck shell=bash
# shellcheck disable=SC2154 # root, set by the script that sources it
# This project's CI for its shell scripts: shared CI's binary in `ci_bin`,
# the one the run that started the script gave (CI_BIN), else built from
# xtask/. Sourced with `root` set to the project's root; the scripts call
# `"$ci_bin" step -- <command> & wait $!` (a program, never a shell
# function; the trap TERMs it), `"$ci_bin" line …` (`cargo xtask` lists
# them all). Copied from shared CI's templates/xtask/lib.sh as it is.
ci_bin=${CI_BIN:-}
if [[ -z $ci_bin ]]; then
  ci_bin=$(cd "$root" && cargo xtask bin) || {
    echo 'ci/lib.sh: shared CI not loaded' >&2
    exit 2
  }
fi
