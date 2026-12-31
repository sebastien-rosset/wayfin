# Contributing

## Workflow (test-driven)

1. **Spec.** Every change starts from a spec item in `specs/` (copy `specs/TEMPLATE.md`). A spec
   has no status field: its state is its pull request's. Draft while it is being written, ready when
   the author thinks it is complete, merged when the maintainer approves it. The maintainer can
   request changes on a ready pull request, and the author iterates until it merges. Work starts
   from a merged spec.
2. **Red.** Write failing tests that encode the acceptance criteria, commit them on their own and
   open the pull request as a draft. CI is expected to fail; the draft keeps it from merging.
3. **Pause if needed.** If the description has decisions for the maintainer, the author waits for an
   answer; otherwise the author carries on and the maintainer can review the draft at any time. The
   maintainer may request changes to the tests or the code. Approval is the pull request's state
   (ready, merged) or the maintainer's reply, never an edit to the content.
4. **Green.** Implement in the same pull request until the tests pass and CI is green, then refactor.
   Implementation finds cases the spec missed; add tests for them as you go, with the matching
   criterion in the spec. Tests are not frozen: they change whenever that improves correctness or
   coverage (a refactor, a spec change, a bug in the test, a missing case, a stronger assertion). A
   change to a test that already existed says why in the description (CI lists them for the
   reviewer). A change that makes a test accept more or check less needs a spec change or a bug in
   the test as its reason. A test is never changed to make code or CI pass.
5. **Ready and merged.** The author marks the pull request ready when CI is green and the change is
   reviewed against the spec, the decision records and the definition of done. A pull request that
   fails CI is never marked ready or merged.

Decisions that change architecture, dependencies, interfaces or the charter need a decision record
(`adr/`, see `adr/0000-template.md`). Small pull requests, one spec item each.

`mise run spec-status` lists the acceptance criteria that have no test or are not implemented;
`mise run spec-status 0103` lists every criterion of one spec. A test names what it covers in its
comment (`SPEC-0103, criteria 6 to 10`), and a criterion without a test names an issue in its spec
(`Not implemented: #N`). CI fails a new criterion that has neither. A tag says that a test claims to
cover a criterion, not that the test is good.

Before pushing, run `mise run check` (see the README for setup).

The everyday tasks in `mise.toml` are `build`, `test` and `lint`, and their parts are named
`build:<part>`, `test:<part>` and `lint:<part>`. A new static check is a `lint:` task listed in
`lint`. `build` and `test` pick up their parts by name, including those of an environment file that
is loaded (`MISE_ENV`).

## Definition of done

- [ ] Spec item linked; acceptance tests written first and approved
- [ ] All tests pass; mutation score at or above the crate threshold (`goals/budgets.toml`)
- [ ] Performance budgets met on Pi hardware (when the change touches a measured path)
- [ ] Visual diffs approved by the designer; every designed state built (UI changes)
- [ ] Accessibility checks pass (UI changes)
- [ ] Decision records followed, or a new or updated one in its own pull request
- [ ] Work deferred or found along the way is a GitHub issue (label `deferred`), linked from the spec's "Out of scope"
- [ ] The description lists the issues it finishes (`Closes #N`) or advances (`Part of #N`); an issue it only partly finishes is split first, so each issue has a `Done when` and ends
- [ ] A change in what a setting or a document field does changes its details (SPEC-0250)
- [ ] User-facing docs updated; feature flag removed when the feature is complete

## Sign-off (DCO)

Contributions are accepted under the [Developer Certificate of Origin](https://developercertificate.org/).
Sign every commit: `git commit -s`. By signing you certify you wrote the change or have the right
to submit it under the project licence (MPL-2.0).

The pull request rules check (`tools/check-pr.py`) fails a pull request that has a commit without a
`Signed-off-by:` line matching the author's or the committer's email. Merge commits and commits by
GitHub bots (Dependabot) are exempt. To fix: `git rebase --signoff origin/main`, then push with
`--force-with-lease`.

The same check needs the description to have a `Charter job:` line, a `Spec:` line and, for issues,
`Closes #N`, `Part of #N` or `Issues: none`. Text in HTML comments does not count.

## Clean-room rule

Do not copy code from GPL projects. Use standards (IHO, NMEA, IEC) and public specifications as
references. Other navigation software may be used as a black-box behavioural reference in tests.
