#!/usr/bin/env bash
# PreToolUse hook for Bash. Second layer behind protect-paths.sh: blocks shell commands that look
# like they write to a protected path (redirection, sed -i, mv, cp, rm, tee, git checkout/restore).
# CODEOWNERS and CI are the third layer.
set -u
input=$(cat)
command -v jq >/dev/null 2>&1 || { echo "Blocked: install jq so the protected-file check can run." >&2; exit 2; }
[ "${ALLOW_PROTECTED_EDITS:-0}" = "1" ] && exit 0

cmd=$(printf '%s' "$input" | jq -r '.tool_input.command // empty')
[ -z "$cmd" ] && exit 0
root="${CLAUDE_PROJECT_DIR:-$(pwd)}"

printf '%s' "$cmd" | grep -Eq '(>|sed[[:space:]]+-i|perl[[:space:]]+-[a-z]*i|[[:space:]]mv[[:space:]]|[[:space:]]cp[[:space:]]|[[:space:]]rm[[:space:]]|^(mv|cp|rm)[[:space:]]|tee[[:space:]]|git[[:space:]]+(checkout|restore|rm|mv))' || exit 0

. "$root/.claude/hooks/protected.sh"
while IFS= read -r pat; do
  [ -z "$pat" ] && continue
  literal=${pat%%\**}
  [ -z "$literal" ] && continue
  case "$cmd" in
    *"$literal"*)
      echo "Blocked: this command may modify a protected path ($pat). Ask a maintainer (see CLAUDE.md)." >&2
      exit 2 ;;
  esac
done <<EOF
$(protected_patterns "$root")
EOF
exit 0
