# Shared rules for protected paths. Sourced by the hook scripts.
# protected_reason ROOT RELATIVE_PATH prints a reason if the path is protected, nothing otherwise.
protected_reason() {
  root=$1
  rel=$2
  case "$rel" in
    CHARTER.md|goals/budgets.toml) echo "charter and budgets"; return ;;
    wit/*) echo "plugin interface contract"; return ;;
    .claude/*|.github/*) echo "tooling and CI configuration"; return ;;
  esac
  lock="$root/.claude/locked-tests.txt"
  [ -f "$lock" ] || return
  while IFS= read -r pat || [ -n "$pat" ]; do
    case "$pat" in ''|'#'*) continue ;; esac
    # shellcheck disable=SC2254
    case "$rel" in $pat) echo "locked test; tests change only with maintainer approval"; return ;; esac
  done < "$lock"
}

# protected_patterns ROOT prints literal paths and patterns, one per line, for the Bash check.
protected_patterns() {
  root=$1
  printf '%s\n' CHARTER.md goals/budgets.toml wit/ .claude/ .github/
  [ -f "$root/.claude/locked-tests.txt" ] && grep -v -e '^#' -e '^$' "$root/.claude/locked-tests.txt"
}
