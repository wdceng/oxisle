#!/usr/bin/env bash
# The checks a task passes before its commit (docs/development.md, Lint
# and Format): shared CI's check.sh at the working tree's pin, from the
# project's repo:
#
#   ci/check.sh
#
# What it checks: ci/shared/check.sh's header.
set -euo pipefail

exec bash "$(git rev-parse --show-toplevel)/ci/lib.sh" check "$@"
