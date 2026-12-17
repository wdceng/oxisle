#!/usr/bin/env bash
# A green hash merged into main (docs/testing.md, Merging): shared CI's
# merge.sh at HEAD's pin, from the project's repo:
#
#   ci/merge.sh <hash> <source-branch> <target-branch>
#
# Its rules: ci/shared/merge.sh's header.
set -euo pipefail

exec bash "$(git rev-parse --show-toplevel)/ci/lib.sh" merge "$@"
