# shellcheck shell=bash
# This project's CI: its settings (ci/settings.sh), then shared CI at the
# hash ci/pin names. Shared CI's repo is private, so this template ships
# its copy in ci/shared/ (ci/pin.sh brings a new one), unpacked once a
# hash into ~/Developer/shared-ci@<hash>. Shared CI's templates/lib.sh,
# but the clone. Sourced with `root` set: from the working tree, or from
# the revision in `ci_rev` where set. Run, it runs a pinned script from
# the project's repo:
#
#   bash ci/lib.sh run|watch|merge|check [args]
#
# run and watch read the pin at the revision they are given, merge at
# HEAD, check in the working tree.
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

# Shared CI at the pin, unpacked from ci/shared/ where this Mac has no
# copy of that hash yet, then moved into place.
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
    mkdir -p "$HOME/Developer" || return 1
    tmp=$(mktemp -d "$HOME/Developer/.shared-ci.XXXXXX") || return 1
    # In a subshell of its own, the temporary folder gone on every way out.
    # Another load may have made the copy meanwhile: its copy kept.
    if ! (
      trap 'rm -rf "$tmp"' EXIT
      if [[ -n ${ci_rev:-} ]]; then
        git -C "$root" archive "$ci_rev" ci/shared | tar -x -C "$tmp" --strip-components 2
      else
        cp -R "$root/ci/shared/." "$tmp"
      fi &&
        { [[ -d $ci_pinned ]] || mv "$tmp" "$ci_pinned"; }
    ); then
      echo "ci/lib.sh: shared CI at $pin not unpacked from ci/shared/" >&2
      return 1
    fi
    rm -rf "${ci_pinned:?}/${tmp##*/}"
  fi
  # shellcheck source=shared/lib.sh
  source "$ci_pinned/lib.sh"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  ci_load || exit 2
  ci_script=$1
  shift
  exec bash "$ci_pinned/$ci_script.sh" "$@"
fi
ci_load || return 1
