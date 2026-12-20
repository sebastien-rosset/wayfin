#!/usr/bin/env bash
# Stop hook: a task cannot finish while clippy or the tests fail on changed Rust code.
# Skips when nothing Rust-related changed, and when it already blocked once in this cycle.
set -u
input=$(cat)
command -v jq >/dev/null 2>&1 || exit 0
[ "$(printf '%s' "$input" | jq -r '.stop_hook_active // false')" = "true" ] && exit 0

root="${CLAUDE_PROJECT_DIR:-$(pwd)}"
cd "$root" || exit 0

changed=$(git status --porcelain -- '*.rs' '*.toml' 2>/dev/null)
[ -z "$changed" ] && exit 0

log=$(mktemp)
if ! cargo clippy --workspace --all-targets --quiet -- -D warnings >"$log" 2>&1; then
  { echo "Clippy fails. Fix it before finishing:"; tail -n 40 "$log"; } >&2
  rm -f "$log"; exit 2
fi
if ! cargo test --workspace --quiet >"$log" 2>&1; then
  { echo "Tests fail. Fix the code, not the tests, before finishing:"; tail -n 40 "$log"; } >&2
  rm -f "$log"; exit 2
fi
rm -f "$log"
exit 0
