#!/usr/bin/env bash
# Shared CI's crate at a hash brought into ci/shared/, and the hash named
# in xtask/pin: this template ships its copy, since shared CI's repo is
# private (docs/testing.md, Shared CI); xtask/ builds it by path. From the
# project's repo, with shared CI's repo on this Mac (SHARED_CI_REPO, else
# ~/Developer/shared-ci):
#
#   ci/pin.sh <hash> [<tag>]
#
# The copy is the crate alone: its Cargo.toml, README.md and src/;
# tests/scripts.rs holds the copy to the pin. Then xtask/Cargo.lock:
# `cargo update --manifest-path xtask/Cargo.toml -p shared-ci`.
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
git -C "$shared" archive "$full" -- Cargo.toml README.md src | tar -x -C "$root/ci/shared"
echo "$full${tag:+ $tag}" >"$root/xtask/pin"
echo "ci/pin.sh: ci/shared/ at $full${tag:+ ($tag)}"
