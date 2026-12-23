# Review rules

Apply to every pull request, by humans and by automated review. Block the change if any fails.

1. **Traceability.** The description names a charter job and links one spec item. The change does
   only what that spec item asks.
2. **Tests first.** New behaviour has tests that map to acceptance criteria. Tests are not frozen:
   a test that already existed may change to improve correctness or coverage (a refactor, a spec
   change, a bug in the test, a missing case, a stronger assertion), and the description says which.
   A change that makes a test accept more or check less needs a spec change or a bug in the test as
   its reason. Tests added during implementation for cases the spec missed are welcome
   when the spec gains the matching criterion. A test weakened, deleted or rewritten to make code or
   CI pass blocks the change. A test and the code it tests changing together gets a closer look.
   The tests were committed before the code that makes them pass, and CI is green: a pull request
   that fails CI stays a draft and is not merged.
3. **Decisions.** Nothing contradicts an ADR (an out-of-date ADR is fixed in its own pull request).
   A new dependency, interface or architecture change comes with an ADR. No compatibility code before
   pre-release (ADR-0030).
4. **Boundaries.** Crate dependency rules hold. Heads use only `engine-api`. No GDAL outside
   `chart-compiler`. No new `unsafe` outside the allowlist.
5. **Safety.** No panics on external input, no `unwrap` outside tests, no stale data shown as live,
   no AI path to alarms or the autopilot outside the user's policy (ADR-0003).
6. **Polish.** UI changes match design frames in every state, with designer-approved visual diffs.
   No placeholder UI outside a feature flag.
7. **Performance.** Changes to measured paths report budget results from Pi hardware.
8. **Naming.** The working project name does not appear in code, crates, binaries, paths or docs.
9. **Decisions are explained.** Every choice the maintainer must make has an entry with the question,
   the alternative, the trade-off, a recommendation with its reason, and the cost if wrong. A bare
   list of what the code does, a number with no reason, or a "please check" with no context fails
   this rule.
