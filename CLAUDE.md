# Working in this repository

A marine navigation engine and chartplotter for cruisers and racers. Read before any task:

1. `CHARTER.md`: the fixed goal, the five jobs, principles, quality bar, non-goals.
2. `adr/README.md`: decisions. ADRs on `main` are the current direction: follow them. They are high
   level and are updated as the work teaches us, in a pull request of their own (merging it is the
   approval). Never work around one in code or change one inside an unrelated pull request, and ask
   before deviating. Never re-argue a decided item in code.
3. The spec in `specs/` for the task. No spec, no feature work: ask for one or draft one first.
   A spec file has no status field. Its state is that of its pull request: **draft** while you are
   writing it, **ready** when you think it is done and want review (the maintainer may still
   request changes; iterate until it merges), **merged** when the maintainer has approved it.
   Start feature work only from a merged spec, or when the maintainer tells you to go ahead on one
   that is still open. Never add `Approved`, `Draft` or `Implemented` to a spec, and never open a
   commit just to record an approval. **Draft means more commits are coming; ready means
   review it now**, so the maintainer can tell them apart at a glance. Open a pull request as a
   draft when you will push more to it: the red tests of a feature, work that waits on a decision, a
   part that is not written yet. Open it ready when it is complete and you expect it to pass: the
   local checks are green and you have nothing more to add (a spec, an ADR, a small change). If CI
   then fails, convert it back to a draft until it is green. A pull request whose CI fails is never
   left ready and never merged.
4. `docs/plan.md` for background; the crate's own `CLAUDE.md` for its invariants.

## Workflow (test-driven, always)

1. Use plan mode for anything beyond a small fix. State which spec item and charter job it serves.
2. **Red.** Write failing tests that encode the spec's acceptance criteria (unit tests in
   `<module>/tests.rs`, integration tests in `crates/<crate>/tests/`). Commit them on their own and
   open the pull request as a **draft**. CI is expected to fail at this point, and the draft is what
   keeps a failing pull request from merging.
3. **Pause only if you need the maintainer.** If something needs a decision (the "Decisions" section
   of the description), stop and ask. Otherwise carry on: the maintainer can review the draft at any
   time. Approval is the pull request's state or the maintainer's reply, never a commit.
4. **Green.** Implement in the same pull request until the tests pass and CI is green; commit as you
   go. Implementation finds cases the spec missed: add tests for them as you go, and add the
   matching criterion to the spec so spec and tests stay in step. Tests are code: change an existing
   test whenever that improves correctness or coverage (a refactor, a spec change, a bug in the test,
   a missing case, a stronger assertion) and say which and why in the description (CI lists changed
   existing tests for the reviewer). A change that makes a test accept more or check less needs a
   spec change or a bug in the test as its reason. **Never weaken, delete or rewrite a test to make
   code or CI pass.** If an existing test looks wrong, say so and explain why first.
5. **Refactor** (optional), with the tests green.

   A test names the criteria it covers in its comment (`SPEC-0103, criteria 6 to 10`). A criterion
   without a test names its issue in the spec (`Not implemented: #N, criteria 3 to 5`, or the line
   without criteria for the whole spec), and the pull request that implements it removes the line.
   CI checks this; `mise run spec-status` reports what is tested and what is not.
6. Before marking the pull request ready, review the change against the spec, the ADRs and the
   definition of done in `CONTRIBUTING.md` (use the `reviewer` subagent for anything non-trivial) and
   run the checks below. **A pull request whose CI fails is never marked ready and never merged.**

## Rules

- **Stage: pre-alpha** (ADR-0030; only the maintainer changes it). Nothing of the project's own is kept
  backward compatible: change it and everything that uses it, and leave no shim, alias, migration or
  old-format reader behind. Prefer refactoring to working around a shape that no longer fits.
- **Project name:** the name is a working name. Never write it in code, crate names, binaries,
  identifiers, paths, environment variables or docs. Say "the project", "the engine" or "the app".
  It appears only in the README title, the GitHub repository name and the `repository` URL in
  `Cargo.toml`. One thing outside the files carries it: the default data directory on a user's disk,
  named at build time from that URL (SPEC-0076).
- **Dependencies:** none may be added without an entry in `tools/allowed-deps.txt` and an ADR.
  Licences must pass `deny.toml` (MPL-2.0 compatible).
- **Architecture:** respect crate boundaries (`tools/check-deps.py`). Heads talk to the engine only
  through `engine-api`. Only `chart-compiler` may use GDAL. Core crates stay free of UI, windowing,
  GPU and browser code (ADR-0014).
- **Safety:** parsers never panic on input; no `unwrap` outside tests; no stale value shown as live;
  navigation aids are never decluttered; nothing from AI code reaches the autopilot or alarms except through an operation that the user's policy grants (ADR-0003).
- **Fuzzing is normal development, not a separate step.** Code that parses or decodes external input
  (sentences, charts, files, network data) gets a fuzz target in the same pull request, and so does
  any crate where fuzzing would find bugs the tests cannot. Put it in `crates/<crate>/fuzz` (ADR-0023).
  CI finds fuzz packages by itself, so adding one edits no workflow or configuration file. A crash
  becomes a regression test before the fix.
- **Units:** SI internally; convert only in heads.
- **unsafe:** denied; only crates in `tools/unsafe-allowlist.txt` may use it, each block with a
  `// SAFETY:` comment.
- **UI:** build only designed screens and states; unfinished UI stays behind a feature flag. Never
  approve visual regression baselines; that is the designer's call.
- **Clean room:** never copy code from GPL projects.
- **Decisions for the maintainer:** a choice the maintainer must make goes in the pull request under
  "Decisions", with enough context to decide without opening the code. That means anything the spec
  leaves open, anything you added beyond the spec, and anything costly to change later. A list of
  what the code does is not a decision. One entry each, ordered by cost of changing later:
  the question; what the change does now; at least one alternative; the trade-off in concrete terms
  (correctness, safety, performance, API breakage, test time, maintenance), with a measured number
  where one exists; your recommendation and why; what it costs if you are wrong, and any debt you
  can see. If you cannot recommend, say what you would need to know. A number or limit you chose
  (a scope, size, threshold) gets the reason for that number and what happens as the code grows. Say
  what happens if the maintainer does not answer (merging accepts the entries as written).
- **Real cases outrank the letter of a rule.** The charter, the ADRs and these rules were written
  before the cases were known, and real ones will show where they are too rigid (a device that sends
  what the standard says it should not; a need nobody foresaw). When a real, legitimate use seems to
  break a principle, be pragmatic and do the right thing for the crew and the five jobs: do not
  apply the rule mechanically, and do not work around it silently either. Say so in the pull request
  under "Decisions": the real case with a concrete example, the rule it meets, what keeping the
  rule costs the user, what bending it costs, your recommendation, and the cost if you are wrong.
  A rule in an ADR or a spec is changed in a pull request of its own (merging is the approval); a
  rule in this file you may propose to change the same way; `CHARTER.md` is protected, so a charter
  change needs the maintainer. Open a `deferred` issue for the case so the pattern is visible. This
  is about being too strict, not about convenience: the safety rules (parsers never panic, no stale
  value shown as live, nothing from AI code reaches the autopilot or alarms except through an operation that the user's policy grants (ADR-0003)) are not bent to make a
  test or a deadline pass; a case that seems to need it goes to the maintainer first.
- **Small changes:** one spec item per pull request. Do not refactor unrelated code.
- **Deferred work is an issue.** Anything a spec, design or implementation postpones, or finds and does not
  fix, gets a GitHub issue labelled `deferred` before the pull request is opened, and the spec's
  "Out of scope" links to it. Partial support is a milestone, never the outcome: where the goal is
  broad coverage (protocols, sentences, PGNs, chart products), a tracking issue lists what is left and
  stays open until it is done or each gap has a recorded reason. No TODO comment without an issue
  number.
- **Every issue has an end.** Issues must not accumulate, so:
  - **Done when.** An issue you open ends with a `Done when:` sentence that someone can check (a
    merged spec, a decoder with a fuzz target, a number measured). No checkable end, no issue: write
    it into the spec or the pull request instead. A tracker is a checklist of linked issues and
    closes when every box is ticked or has a recorded reason; never open a bare umbrella.
  - **A pull request names its issues.** The description has a line `Closes #N` for each issue the
    change finishes, and `Part of #N` for one it only advances, never both for the same issue. Say
    `Issues: none` when there is none. `Closes` works only when the pull request merges into `main`:
    in a stack, put it on the pull request that reaches `main`, or close the issue by hand with a
    comment linking the merged pull request.
  - **Split, do not carry.** If a pull request finishes only part of an issue, do not leave the
    issue open because "a bit remains". Before marking the pull request ready, edit the issue to
    say what this pull request does (and its `Done when`), open a new `deferred` issue for the
    rest with its own `Done when` and a link back, and use `Closes` for the narrowed one.
  - **Close what is finished.** When you find an issue that is already done, superseded or a
    duplicate, close it with a comment that links the merged pull request, spec or issue that
    settles it. When you start a task, glance at the open issues it touches. Never close an issue
    that still has an unrecorded gap.
  - **Link dependencies on GitHub.** An issue that cannot start until another is finished gets a
    "blocked by" link to it, not only a sentence in the text, and a tracker's issues are its
    sub-issues. Add the links when you open the issue or find the dependency. A related issue that
    does not have to come first is not a blocker.
- **Backend and UI are separate issues.** Current focus (maintainer, 2026-12-27, for the next couple
  of months): the library, `engine-api` and the engine. No UI work until the maintainer says so.
  - An issue is backend or UI, never both. A feature that needs both is two or more issues, and the UI
    one names the backend issues it depends on.
  - A UI issue (anything a crew sees or operates on a screen) has the label `ui` and a title starting
    `UI:`.
  - A backend issue says what a client of the library or `engine-api` can read, change or subscribe
    to. It does not use words such as "show" or "display", and asks for nothing on a screen.
- **Protected files** (blocked by hooks; need a human): `CHARTER.md`, `goals/budgets.toml`, `wit/`,
  the hooks and their configuration (`.claude/hooks/`, `.claude/settings.json`) and the files that
  gate merging (`.github/CODEOWNERS`, `.github/workflows/ci.yml`, `.github/workflows/pr-rules.yml`).
  Every other file, including the other workflows, `dependabot.yml`, the PR template, agents and
  skills, you change in an ordinary pull request. CODEOWNERS still requires the maintainer's review
  of every pull request.

## Commands

`mise run check` is the one command to run before pushing (ADR-0024). It runs `lint` (format,
crate boundaries, `unsafe`, the project name, specs, data, lock files, Clippy), `test:rust`,
`test:tools`, `deny` (licences and advisories, workspace and fuzz packages) and `fuzz-build`. CI
runs the same tasks. `mise run build`, `test`, `lint` and `fmt` are the everyday ones; `mise tasks`
lists the rest (`bench`, `fuzz`, `aarch64`, `mutants`, `mutants:diff`, `coverage`, `data:*`,
`outdated`).

The tasks wrap these commands, which still work on their own:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 tools/check-deps.py
python3 -m unittest discover -s tools/tests   # when tools/ changes
sh tools/check-unsafe.sh
sh tools/check-name.sh
python3 tools/fetch_third_party_data.py verify
```

## Crate map

Core crates (pure logic; no UI, windowing, GPU or browser dependency, even transitively;
ADR-0014):
`config` (setting definitions, registry, layers) · `engine-api` (public API; depends only on `geodesy` and `config`) · `geodesy` (WGS84, legs, XTE, projections) ·
`timezones` (the time zone file: zone of a position, offset at an instant) ·
`mapview` (the map view screens share: camera, gestures, world map as drawing data; ADR-0056) ·
`navcore` (data store, nav state, alerts) · `ingest` (NMEA, Signal K) · `chart` (store,
portrayal, drawing instructions) · `envstore` (environment, timeline) · `s100-grid` (S-104 and S-111 files into grids) · `route` (checks, coastal
and weather routing).

Others: `chart-render` (wgpu; only `head` may use it, and `engine` in its tests) · `engine` (assembly,
end-to-end chart conformance) · `cli` (the headless binary, a client of `engine-api`) · `chart-compiler` · `plugin-host` · `head`
(native UI: the screens, shared by every platform, and the desktop program) · `head-android`
(the Android entry point, ADR-0056) · `signalk` (the Signal K server, a client of `engine-api` that `cli` starts; ADR-0039) · `transport` (serial ports, sockets and log files as lines; threads and I/O; only `engine`
may use it; ADR-0028) · `mail` (SMTP, IMAP, POP3 and messages over a stream the caller opens; only
`engine` may use it; ADR-0055) · `secrets` (passwords and other secrets, in the system's key stores or a
private file; only `engine` and `chart-compiler` may use it; ADR-0057) · `database` (the SQLite stores; only `engine` and `chart-compiler` may use it; ADR-0032, ADR-0006).

Outside the crates: `garmin/` (the Garmin watch app in Monkey C, a client of the engine; `*:garmin`
tasks of `mise.garmin.toml`; ADR-0043).

Test behaviour in the core crate that owns it, never through a head or a rendered frame.

Worked example of the workflow: `specs/0002-nmea0183-checksum.md` and
`crates/ingest/src/nmea0183.rs`.
