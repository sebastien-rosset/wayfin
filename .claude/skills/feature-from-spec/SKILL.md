---
name: feature-from-spec
description: Implement one spec item from a merged spec test-first, from tests through review. Use whenever starting feature work from a file in specs/.
---

# Feature from spec

1. **Check the spec.** Its pull request must be merged (a spec has no status field; the merge is the
   approval), unless the maintainer told you to go ahead on one that is still open. It must name a charter job, and (for UI) link design frames for
   every state. If not, stop and say what is missing.
2. **Plan.** In plan mode, list the files to touch, the crates involved, the ADRs that apply and the
   budgets in `goals/budgets.toml` that the change must meet. Wait for approval.
3. **Tests first.** Use the `test-writer` subagent. Open them as a pull request and stop for
   human review. Merging it is the approval; nothing else to record, and nothing is locked.
4. **Implement** the smallest change that makes the tests pass; then refactor with tests green.
   When you find a case the spec missed, add a test for it and a criterion to the spec in the same
   pull request; do not leave it untested.
5. **Check:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `python3 tools/check-deps.py`, `sh tools/check-unsafe.sh`. For render or routing paths, run the
   benchmarks and report against budgets.
6. **Review:** run the `reviewer` subagent (and `ui-polish-reviewer` for UI). Fix what it finds.
7. **Pull request:** fill in the template: charter job, spec link, decisions for the maintainer
   (each with context, alternative, trade-off, recommendation and cost if wrong), tests, budgets,
   screenshots. Open
   it as a draft; mark it ready when every criterion passes and you consider it complete. Do not
   edit a status into the spec.
