#!/usr/bin/env bash
# A commit's runs, by its hash (docs/testing.md, The runs at a hash):
# shared CI's run.sh at the hash's own pin, through the hash's own
# ci/lib.sh, from the run Mac's checkout:
#
#   ci/run.sh <hash> <branch> [flags]
#
# Its flags and rules: ci/shared/run.sh's header.
set -euo pipefail

if (($# < 2)); then
  echo "usage: ci/run.sh <hash> <branch> [flags], from the run Mac's checkout" >&2
  exit 2
fi
if ! git cat-file -e "$1:ci/lib.sh" 2>/dev/null; then
  echo "ci/run.sh: $1 is not in $(git rev-parse --show-toplevel), or has no ci/lib.sh: fetch it first" >&2
  exit 2
fi
# Read from git as it starts, no copy on disk another run could change.
exec bash <(git show "$1:ci/lib.sh") run "$@"
