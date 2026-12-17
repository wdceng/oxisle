# shellcheck shell=bash
# This project's CI: its settings (ci/settings.sh), then shared CI at the
# hash ci/pin names, cloned once a hash into ~/Developer/shared-ci@<hash>.
# Sourced with `root` set: from the working tree, or from the revision in
# `ci_rev` where set. Run, it runs a pinned script from the project's repo:
#
#   bash ci/lib.sh run|watch|merge|check [args]
#
# run and watch read the pin at the revision they are given, merge at
# HEAD, check in the working tree. Copied from shared CI's templates/lib.sh;
# never changed in the project.
if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  set -euo pipefail
  root=$(git rev-parse --show-toplevel) || exit 2
  case ${1:-} in
    run | watch) ci_rev=${2:?"usage: bash ci/lib.sh $1 <revision> ..."} ;;
    merge) ci_rev=HEAD ;;
    check) ci_rev='' ;;
    *)
      echo "usage: bash ci/lib.sh run|watch|merge|check [args]" >&2
      exit 2
      ;;
  esac
fi

# A file of ci/, from the revision in ci_rev or the working tree.
ci_read() {
  if [[ -n ${ci_rev:-} ]]; then
    git -C "$root" show "$ci_rev:ci/$1"
  else
    cat "$root/ci/$1"
  fi
}

# Shared CI at the pin, cloned where this Mac has no copy yet: the one
# commit, checked to be the pin's, then moved into place.
ci_load() {
  local settings pin tmp
  settings=$(ci_read settings.sh) || return 1
  # shellcheck source=settings.sh
  source /dev/stdin <<<"$settings" || return 1
  pin=$(ci_read pin) || return 1
  pin=${pin%% *}
  if [[ ! $pin =~ ^[0-9a-f]{40}$ ]]; then
    echo "ci/pin: not a full hash: $pin" >&2
    return 1
  fi
  ci_pinned=$HOME/Developer/shared-ci@$pin
  if [[ ! -d $ci_pinned ]]; then
    if [[ -z ${ci_shared_url:-} ]]; then
      echo "ci/settings.sh: not set: ci_shared_url" >&2
      return 1
    fi
    tmp=$(mktemp -d "$HOME/Developer/.shared-ci.XXXXXX") || return 1
    # In a subshell of its own, the temporary folder gone on every way out.
    # Another load may have made the copy meanwhile: its copy kept.
    if ! (
      trap 'rm -rf "$tmp"' EXIT
      git -c advice.detachedHead=false clone -q --depth 1 --revision "$pin" "$ci_shared_url" "$tmp" &&
        [[ $(git -C "$tmp" rev-parse HEAD) == "$pin" ]] &&
        { [[ -d $ci_pinned ]] || mv "$tmp" "$ci_pinned"; }
    ); then
      echo "ci/lib.sh: shared CI at $pin not cloned from $ci_shared_url" >&2
      return 1
    fi
    rm -rf "${ci_pinned:?}/${tmp##*/}"
  fi
  # shellcheck source=../lib.sh
  source "$ci_pinned/lib.sh"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  ci_load || exit 2
  ci_script=$1
  shift
  exec bash "$ci_pinned/$ci_script.sh" "$@"
fi
ci_load || return 1
