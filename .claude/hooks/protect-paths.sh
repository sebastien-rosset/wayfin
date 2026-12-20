#!/usr/bin/env bash
# PreToolUse hook for Edit, Write, MultiEdit and NotebookEdit.
# Blocks edits to protected files: the charter and budgets, accepted decision records, plugin
# interface contracts, tooling configuration and locked tests.
# A maintainer can make a deliberate change by starting Claude Code with ALLOW_PROTECTED_EDITS=1.
set -u
input=$(cat)
command -v jq >/dev/null 2>&1 || { echo "Blocked: install jq so the protected-file check can run." >&2; exit 2; }
[ "${ALLOW_PROTECTED_EDITS:-0}" = "1" ] && exit 0

file=$(printf '%s' "$input" | jq -r '.tool_input.file_path // .tool_input.notebook_path // empty')
[ -z "$file" ] && exit 0
root="${CLAUDE_PROJECT_DIR:-$(pwd)}"
rel="${file#"$root"/}"
rel="${rel#./}"

. "$root/.claude/hooks/protected.sh"
reason=$(protected_reason "$root" "$rel")
if [ -n "$reason" ]; then
  echo "Blocked: $rel is protected ($reason). Explain the needed change and ask a maintainer (see CLAUDE.md)." >&2
  exit 2
fi
exit 0
