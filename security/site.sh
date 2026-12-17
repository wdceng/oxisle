#!/usr/bin/env bash
# The scan's throwaway site (security/README.md), started by shared CI's
# `cargo xtask scan`, never by hand: built, started and stopped as every
# browser lane's (e2e/lib/site.sh), on the settings' port (5181,
# xtask/src/main.rs) with its Mailpit on 1121 and 8121, between the lanes'
# ports (e2e/run.sh), its files in target/security/, bound where
# E2E_BINDING says (the scan's 127.0.0.1). Runs until a TERM, which stops
# the site and its Mailpit. E2E_BUILT=1 skips the build, a lane's way.

if ((BASH_VERSINFO[0] < 4)); then
  echo "security/site.sh needs bash 4 or newer (Homebrew's), not $BASH_VERSION: run the scan from a login shell (zsh -l)" >&2
  exit 2
fi
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
site=5181 smtp=1121 web=8121
lane="$root/target/security"
# shellcheck source=e2e/lib/site.sh
source "$root/e2e/lib/site.sh"

mkdir -p "$lane"
# The site's own port is the scan's to check; its Mailpit's are this one's.
ports_free "$smtp" "$web"
if [[ -z ${E2E_BUILT:-} ]]; then
  build
fi
# shellcheck disable=SC2329 # run by the traps below
stopped() {
  stop_site
  exit 0
}
trap stopped TERM INT
trap stop_site EXIT
start_site
wait_up
echo "the site up on 127.0.0.1:$site"
# Waited on in the background, so a TERM is taken at once.
while true; do
  sleep 1 &
  wait $! || true
done
