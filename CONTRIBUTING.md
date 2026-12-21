# Contributing

## Workflow (test-driven)

1. **Spec.** Every change starts from a spec item in `specs/` (copy `specs/TEMPLATE.md`). A spec
   has no status field: its state is its pull request's. Draft while it is being written, ready when
   the author thinks it is complete, merged when the maintainer approves it. The maintainer can
   request changes on a ready pull request, and the author iterates until it merges. Work starts
   from a merged spec.
2. **Tests first.** Write failing tests that encode the acceptance criteria. Open them for review.
3. **Approve the tests.** The maintainer reviews the pull request and may request changes; merging
   it is the approval. Tests are not frozen afterwards: they are refactored with the code and change
   with the spec. A pull request that changes a test that already existed says why in its description
   (CI lists them for the reviewer). A test is never changed to make code or CI pass.
4. **Implement** until the tests pass, then refactor. Implementation finds cases the spec missed;
   add tests for them as you go, in the same pull request, with the matching criterion in the spec.
5. **Review** against the spec, the decision records and the definition of done.

Decisions that change architecture, dependencies, interfaces or the charter need a decision record
(`adr/`, see `adr/0000-template.md`). Small pull requests, one spec item each.

Before pushing, run `mise run check` (see the README for setup).

## Definition of done

- [ ] Spec item linked; acceptance tests written first and approved
- [ ] All tests pass; mutation score at or above the crate threshold (`goals/budgets.toml`)
- [ ] Performance budgets met on Pi hardware (when the change touches a measured path)
- [ ] Visual diffs approved by the designer; every designed state built (UI changes)
- [ ] Accessibility checks pass (UI changes)
- [ ] Decision records followed, or a new or updated one in its own pull request
- [ ] Work deferred or found along the way is a GitHub issue (label `deferred`), linked from the spec's "Out of scope"
- [ ] User-facing docs updated; feature flag removed when the feature is complete

## Sign-off (DCO)

Contributions are accepted under the [Developer Certificate of Origin](https://developercertificate.org/).
Sign every commit: `git commit -s`. By signing you certify you wrote the change or have the right
to submit it under the project licence (MPL-2.0).

The pull request rules check (`tools/check-pr.py`) fails a pull request that has a commit without a
`Signed-off-by:` line matching the author's or the committer's email. Merge commits and commits by
GitHub bots (Dependabot) are exempt. To fix: `git rebase --signoff origin/main`, then push with
`--force-with-lease`.

## Clean-room rule

Do not copy code from OpenCPN or other GPL projects. Use standards (IHO, NMEA, IEC) and public
specifications as references. OpenCPN may be used as a black-box behavioural reference in tests.
