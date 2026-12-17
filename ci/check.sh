#!/usr/bin/env bash
# The checks a task passes before its commit (docs/development.md, Lint
# and Format): shared CI's `check`, from the project's repo:
#
#   ci/check.sh
#
# The same as `cargo xtask check`; what it checks: ci/shared/src/check.rs.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
exec cargo xtask check "$@"
