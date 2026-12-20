#!/usr/bin/env bash
# PostToolUse hook: format a Rust file after Claude edits it. Never blocks.
input=$(cat)
command -v jq >/dev/null 2>&1 || exit 0
file=$(printf '%s' "$input" | jq -r '.tool_input.file_path // empty')
case "$file" in
  *.rs) rustfmt --edition 2024 "$file" >/dev/null 2>&1 ;;
esac
exit 0
