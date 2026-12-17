#!/usr/bin/env bash
# Checks that Linux programs and libraries start on a given glibc: the
# release workflow runs it on what the Linux packages ship, so a build
# system that moves to a newer glibc fails there, not on a user's machine
# with "version `GLIBC_2.43' not found".
#
#   packaging/linux/check_glibc.sh LIMIT FILE...
#
# LIMIT is the newest glibc version the files may need, such as 2.39. It
# prints the version each file needs and, for a file over the limit, the
# functions that need more. A version that the linker marked as weak, since
# the file can do without its functions, doesn't count: an older glibc's
# loader prints a warning about it and starts the file. It exits with 1 if
# a file is over the limit, and with 2 if it can't tell. It needs binutils'
# readelf.
set -euo pipefail
export LC_ALL=C

if [ $# -lt 2 ] || ! [[ $1 =~ ^[0-9]+(\.[0-9]+)+$ ]]; then
  echo "usage: $0 LIMIT FILE..." >&2
  exit 2
fi
limit=$1
shift

# Whether version $1 is newer than version $2.
newer() {
  [ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -n1)" = "$1" ]
}

status=0
for file in "$@"; do
  info=$(readelf --version-info --wide "$file") || exit 2
  # "NAME FLAGS" for each library and version, such as "2.39 WEAK".
  names=$(sed -n 's/.* Name: GLIBC_\([^ ]*\) *Flags: \(.*\) Version: .*/\1 \2/p' <<< "$info")
  if [ -z "$names" ]; then
    echo "$file: needs no glibc version, so it isn't what a package ships" >&2
    exit 2
  fi
  names=$(sed '/WEAK/d; s/ .*//' <<< "$names" | sort -uV)
  needs=0
  over=()
  for name in $names; do
    case "$name" in
      # The loader's support for packed relocations, which came with 2.36.
      ABI_DT_RELR) version=2.36 ;;
      [0-9]*) version=$name ;;
      *)
        echo "$file: no glibc version known for GLIBC_$name; add it to $0" >&2
        exit 2
        ;;
    esac
    if newer "$version" "$needs"; then
      needs=$version
    fi
    if newer "$version" "$limit"; then
      over+=("$name")
    fi
  done
  if [ ${#over[@]} -eq 0 ]; then
    echo "$file: glibc $needs"
    continue
  fi
  status=1
  echo "$file: glibc $needs, over the limit of $limit:"
  symbols=$(readelf --dyn-syms --wide "$file") || exit 2
  for name in "${over[@]}"; do
    uses=$(awk -v version="@GLIBC_$name" \
      '{ at = index($8, "@"); if (at && substr($8, at) == version) print substr($8, 1, at - 1) }' \
      <<< "$symbols" | sort -u | paste -sd' ')
    echo "  GLIBC_$name: ${uses:-no function, a feature of the loader}"
  done
done
if [ $status -ne 0 ] && [ -n "${GITHUB_ACTIONS:-}" ]; then
  echo "::error::A packaged file needs a newer glibc than $limit, which the release notes promise"
fi
exit $status
