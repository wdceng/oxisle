#!/usr/bin/env bash
# Shared CI's files at a hash brought into ci/shared/, and the hash named
# in ci/pin: this template ships its copy, since shared CI's repo is
# private (docs/testing.md, Shared CI). From the project's repo, with
# shared CI's repo on this Mac (SHARED_CI_REPO, else
# ~/Developer/shared-ci):
#
#   ci/pin.sh <hash> [<tag>]
#
# The copy is the whole tree at the hash but shared CI's own `.claude/`,
# `docs/`, `tests/`, Cargo files and `.gitignore`; tests/scripts.rs holds
# the copy to the pin.
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: ci/pin.sh <hash> [<tag>], from the project's repo" >&2
  exit 2
fi
hash=$1
tag=${2:-}
root=$(git rev-parse --show-toplevel)
shared=${SHARED_CI_REPO:-$HOME/Developer/shared-ci}
if ! full=$(git -C "$shared" rev-parse -q --verify "$hash^{commit}"); then
  echo "ci/pin.sh: $hash is not in $shared: fetch it first" >&2
  exit 2
fi
if [[ -n $tag ]] && [[ $(git -C "$shared" rev-parse -q --verify "refs/tags/$tag^{commit}" || true) != "$full" ]]; then
  echo "ci/pin.sh: the tag $tag is not $full in $shared" >&2
  exit 2
fi

rm -rf "$root/ci/shared"
mkdir -p "$root/ci/shared"
git -C "$shared" archive "$full" -- . ':(exclude).claude' ':(exclude)docs' ':(exclude)tests' \
  ':(exclude)Cargo.toml' ':(exclude)Cargo.lock' ':(exclude).gitignore' | tar -x -C "$root/ci/shared"
echo "$full${tag:+ $tag}" >"$root/ci/pin"
echo "ci/pin.sh: ci/shared/ at $full${tag:+ ($tag)}"
