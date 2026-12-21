# Shared rules for protected paths. Sourced by the hook scripts.
# protected_reason ROOT RELATIVE_PATH prints a reason if the path is protected, nothing otherwise.
protected_reason() {
  root=$1
  rel=$2
  case "$rel" in
    CHARTER.md|goals/budgets.toml) echo "charter and budgets"; return ;;
    wit/*) echo "plugin interface contract"; return ;;
    .claude/settings.json|.claude/hooks/*) echo "hooks and their configuration"; return ;;
    .github/CODEOWNERS|.github/workflows/ci.yml|.github/workflows/pr-rules.yml)
      echo "review and CI gates"; return ;;
  esac
}

# protected_patterns ROOT prints literal paths and patterns, one per line, for the Bash check.
protected_patterns() {
  root=$1
  printf '%s\n' CHARTER.md goals/budgets.toml wit/ \
    .claude/settings.json .claude/hooks/ \
    .github/CODEOWNERS .github/workflows/ci.yml .github/workflows/pr-rules.yml
}
