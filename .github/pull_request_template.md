Charter job: <!-- Plan | Navigate | Anchor | Review | Monitor | None -->
Spec: <!-- specs/NNNN-title.md, or "none, <reason>" for tooling and docs -->

## What and why

## Decisions for the maintainer

<!-- Choices the spec leaves open, anything added beyond the spec, anything costly to change later; "none" if there are none. One entry each, most costly to change first. Not a list of what the code does.
For each: the question; what the change does now; an alternative; the trade-off, with numbers where you have them; your recommendation and why; what it costs if wrong and any debt you see. For a number or limit you chose, say why that number and what happens as the code grows. Merging accepts the entries as written. -->

## Tests

<!-- Which acceptance criteria each new test covers. The tests are in a commit before the implementation (red). CI must be green before this leaves draft. -->

## Budgets

<!-- For render, routing or startup paths: measured results on Pi hardware vs goals/budgets.toml. -->

## Screenshots

<!-- UI changes: every affected state, theme and size, plus designer approval of visual diffs. -->

## Checklist

- [ ] Only what the spec item asks; no unrelated refactoring
- [ ] Existing tests changed only to improve correctness or coverage (refactor, spec change, bug in the test, missing case, stronger assertion), and the description says which; none weakened to pass
- [ ] ADRs followed, or a new one included
- [ ] No new dependency without `tools/allowed-deps.txt` and an ADR
