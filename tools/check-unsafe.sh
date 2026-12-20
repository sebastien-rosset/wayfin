#!/usr/bin/env sh
# Fails if a crate not in tools/unsafe-allowlist.txt allows unsafe code.
set -eu
cd "$(dirname "$0")/.."
allow=$(grep -v -e '^#' -e '^$' tools/unsafe-allowlist.txt || true)
status=0
for f in $(grep -rl -E 'allow\((unsafe_code|unsafe_op_in_unsafe_fn)\)|unsafe_code *= *"allow"' crates 2>/dev/null || true); do
  crate=$(echo "$f" | cut -d/ -f2)
  if ! printf '%s\n' "$allow" | grep -qx "$crate"; then
    echo "Unsafe code allowed in $f, but $crate is not in tools/unsafe-allowlist.txt"
    status=1
  fi
done
[ $status -eq 0 ] && echo "Unsafe allowlist OK."
exit $status
