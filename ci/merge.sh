#!/usr/bin/env bash
# A green hash merged into main (docs/testing.md, Merging): shared CI's
# `merge`, from the project's repo:
#
#   ci/merge.sh <hash> <source-branch> <target-branch>
#
# The same as `cargo xtask merge`; its rules: ci/shared/src/merge.rs.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
exec cargo xtask merge "$@"
