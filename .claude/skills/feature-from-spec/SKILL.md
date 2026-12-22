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
3. **Red.** Use the `test-writer` subagent. Commit the failing tests on their own and open the pull
   request as a draft. CI is expected to fail; the draft keeps it from merging.
4. **Pause only if needed.** If the description has decisions for the maintainer, ask and wait.
   Otherwise carry on; the maintainer can review the draft at any time. Approval is the pull
   request's state or the maintainer's reply, never an edit to a file or list.
5. **Green.** Implement the smallest change that makes the tests pass, in the same pull request,
   committing as you go. When you find a case the spec missed, add a test for it and a criterion to
   the spec; do not leave it untested. CI must pass.
6. **Refactor** (optional) with the tests green.
7. **Check:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `python3 tools/check-deps.py`, `sh tools/check-unsafe.sh`. For render or routing paths, run the
   benchmarks and report against budgets.
8. **Review:** run the `reviewer` subagent (and `ui-polish-reviewer` for UI). Fix what it finds.
9. **Pull request:** fill in the template: charter job, spec link, issues (`Closes #N` for each issue it finishes, `Part of #N` for one it advances; split an issue first if the change finishes only part of it), decisions for the maintainer
   (each with context, alternative, trade-off, recommendation and cost if wrong), tests, budgets,
   screenshots. Mark it ready only when CI is green and every criterion passes. A pull request that
   fails CI is never marked ready or merged. Do not edit a status into the spec.
