# ADR-0025: Test quality goals

- **Date:** 2026-12-21
- **Decider:** product owner
- **Open:** the line-coverage floor has no measured baseline yet; it is set from the first CI report (see Decision, step 3)

## Context

The project has one quality number for tests today: `testing.mutation_score_min_core = 0.70` in
`goals/budgets.toml`. Two things are wrong with how it is used.

- The nightly `mutants` task does not read that number. `cargo mutants` exits with an error when any
  mutant survives, so one equivalent mutant (a change no input can tell apart from the original)
  fails the job however good the tests are. The decoder in #84 has six, in 182 mutants, and its
  score is 164 of 170, or 96%.
- Nothing measures which code the tests run. A mutation score only judges lines that a test reaches
  and a mutant changes, so code no test touches can be missed by both.

The maintainer asked for a coverage goal. The core crates carry the safety rules in `CLAUDE.md`
(parsers never panic, no stale value shown as live), so the goal should measure whether tests check
behaviour, and not only whether they run the code.

## Options

1. **Mutation score only.** Keep the number, make the nightly job compare against it, and handle
   equivalent mutants. It measures whether tests would notice a wrong result, which is the point.
   It is slow (about 4 minutes for one 800-line file on two cores, growing with the code), so it
   cannot run in full on every pull request, and it does not show the code a test never reaches.
2. **Line coverage only,** with `cargo-llvm-cov`. Fast (one instrumented test run), easy to read, and
   it shows untested code. It is easy to satisfy with tests that run code and check nothing, so on
   its own it rewards the wrong thing.
3. **Both, with different jobs.** Mutation score is the quality gate; line coverage is a floor that
   only goes up and a way to find untested code. A change that raises coverage with weak tests still
   has to hold the mutation score.
4. **Coverage of changed lines only** (diff coverage). Fairer to a pull request that touches old
   code, but it needs one more tool and says nothing about the whole crate. Left for later if the
   floor proves too coarse.

## Decision

Option 3, in three steps so that no number is set without a measurement.

1. **Mutation score is a gate.** A crate's score is caught mutants divided by caught plus missed
   (unviable mutants are left out). The threshold is 0.85 for parser and decoder crates
   (`ingest`, and later any crate that decodes external input) and 0.70 for the other core crates,
   both in `goals/budgets.toml`. The nightly job computes the score from `mutants.out/outcomes.json`
   and fails below the threshold; a surviving mutant alone no longer fails it. Equivalent mutants
   are not excluded: they count as missed, which is why there is headroom. The pull request that
   adds a crate to the mutation job adds the crate's score to its description.
2. **Pull requests run mutation testing on what they change** (`cargo mutants --in-diff`), and the
   run over whole packages is nightly, one part at a time: all their mutants would take about 90
   runner-hours (9,215 mutants of about 35 s each, estimated 2026-12-30), so each night tests a
   tenth, spread over every file, and judges each package on that sample. A package is judged against its minimum once at least 10 of its mutants
   were tested; with fewer the result is reported only, because one survivor in three says little.
   The full run took 7 minutes on CI for `ingest` alone when this was added (#95), so the diff run
   was added early, before it reached the 10 minutes that had been the trigger. By 2026-12-30 the
   full run no longer fitted in a job's 6 hours and reported nothing (#881).
3. **Line coverage is reported, then floored.** CI runs `cargo-llvm-cov` on the core crates and posts
   the per-crate line coverage in the pull request, without failing. After the first report, the
   floor for each crate is set to its measured value minus two points, and it never goes down: a
   pull request that raises coverage may raise the floor. The goal for core crates is 90% of lines.
   Excluded: `chart-render`, `head` and the fuzz packages (GPU and UI code is tested by other means,
   ADR-0014), and code under `#[cfg(test)]`.

Both numbers are floors, not targets. A test is never added only to move a number: a pull request
that adds a test with no assertion on a result is a review finding.

## Consequences

- Equivalent mutants stop failing the nightly job. The cost is that a real survivor can hide in the
  headroom (15 points at 0.85), so the nightly artifact lists the survivors and reviewers read them.
- `cargo-llvm-cov` becomes a developer tool in `mise` (ADR-0024). It is not a workspace dependency, so
  `tools/allowed-deps.txt` does not change. It needs the `llvm-tools-preview` component, which the
  toolchain file does not list yet: step 3 adds `llvm-tools-preview` to `rust-toolchain.toml`.
- Changing a threshold in `goals/budgets.toml` stays a maintainer edit (protected file).
- The work was done as three pull requests: the score script and nightly change (step 1, #95), the
  coverage job (step 3, #96) and the diff run (step 2).

## Revisit when

The nightly part no longer fits in its jobs' time limit (take smaller parts, over more nights); the
measured coverage shows a crate far below or above the
90% goal for a reason the floor does not capture; or the repository's plan allows required checks, at
which point the floors could be required status checks.
