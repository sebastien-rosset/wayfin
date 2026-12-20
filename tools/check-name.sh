#!/usr/bin/env sh
# The project has a working name. It may appear only in the README title and the repository URL
# in Cargo.toml. This check reads the name from that URL, so the name is not copied here.
set -eu
cd "$(dirname "$0")/.."
name=$(sed -n 's|^repository *= *"https://github.com/[^/]*/\([^"/]*\)".*|\1|p' Cargo.toml | head -n 1)
[ -z "$name" ] && { echo "Could not read the repository URL from Cargo.toml"; exit 1; }
# Whole-word, case-insensitive matches. The placeholder is a made-up word, so any match is a
# real use of the project name.
matches() { grep -iwn -- "$name" "$@" 2>/dev/null || true; }
hits=$(git ls-files | grep -v -e '^README.md$' -e '^Cargo.toml$' -e '^Cargo.lock$' \
  | while IFS= read -r f; do [ -n "$(matches "$f")" ] && echo "$f"; done || true)
readme=$(matches README.md | wc -l | tr -d ' ')
status=0
if [ -n "$hits" ]; then
  echo "The working project name appears outside its allowed places:"
  echo "$hits" | sed 's/^/  - /'
  status=1
fi
if [ "$readme" -gt 1 ]; then
  echo "The working project name appears more than once in README.md (title only)."
  status=1
fi
[ $status -eq 0 ] && echo "Project name check OK."
exit $status
