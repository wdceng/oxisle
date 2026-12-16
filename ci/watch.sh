#!/usr/bin/env bash
# The watcher (docs/testing.md, The watcher): shared CI's watch.sh at the
# pin of the revision given, through that revision's ci/lib.sh, from the
# run Mac's checkout; ci/watch.plist runs it every 2 minutes:
#
#   ci/watch.sh origin/main
#
# Its rules: ci/shared/watch.sh's header.
set -euo pipefail

if (($# != 1)); then
  echo "usage: ci/watch.sh <the revision its settings come from>, from the run Mac's checkout" >&2
  exit 2
fi
if ! git cat-file -e "$1:ci/lib.sh" 2>/dev/null; then
  echo "ci/watch.sh: no ci/lib.sh at $1" >&2
  exit 2
fi
# Read from git as it starts, no copy on disk another pass could change.
exec bash <(git show "$1:ci/lib.sh") watch "$@"
