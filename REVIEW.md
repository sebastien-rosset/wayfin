# Review rules

Apply to every pull request, by humans and by automated review. Block the change if any fails.

1. **Traceability.** The description names a charter job and links one spec item. The change does
   only what that spec item asks.
2. **Tests first.** New behaviour has tests that map to acceptance criteria. No locked test was
   weakened, deleted or rewritten. A test and the code it tests changing together needs a
   maintainer's explicit approval.
3. **Decisions.** Nothing contradicts an ADR (an out-of-date ADR is fixed in its own pull request). A new dependency, interface change or
   architecture change comes with an ADR.
4. **Boundaries.** Crate dependency rules hold. Heads use only `engine-api`. No GDAL outside
   `chart-compiler`. No new `unsafe` outside the allowlist.
5. **Safety.** No panics on external input, no `unwrap` outside tests, no stale data shown as live,
   no AI path to alarms or the autopilot.
6. **Polish.** UI changes match design frames in every state, with designer-approved visual diffs.
   No placeholder UI outside a feature flag.
7. **Performance.** Changes to measured paths report budget results from Pi hardware.
8. **Naming.** The working project name does not appear in code, crates, binaries, paths or docs.
