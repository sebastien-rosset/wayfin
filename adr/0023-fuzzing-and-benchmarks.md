# ADR-0023: Fuzzing and benchmark tooling

- **Date:** 2026-12-20
- **Decider:** product owner

## Context

SPEC-0004 (geodesy) asks for a fuzz target (criterion 9: no panic and no NaN or infinity for any
valid position) and a benchmark (criterion 8: report solve and cross-track times). Other crates will
need both: the NMEA and Signal K parsers must never panic on input (CLAUDE.md, Safety), and the
routing and chart paths have time budgets. The project needs one tool for each, chosen once.

Fuzzing needs a coverage-guided engine. `libfuzzer-sys` links LLVM's libFuzzer and needs a nightly
compiler and the sanitizer runtime. The workspace pins a stable toolchain
(`rust-toolchain.toml`), and the core crates must build on every target, so fuzz code cannot be a
normal workspace member.

## Options

For fuzzing:

1. **`cargo-fuzz` with `libfuzzer-sys`**, in a separate fuzz package per crate (`crates/<crate>/fuzz`)
   with its own `[workspace]` table. The usual Rust choice; works on nightly only; the fuzz package
   builds on stable too (without instrumentation), which lets CI type-check it. `libfuzzer-sys` is
   `(MIT OR Apache-2.0) AND NCSA` licensed; NCSA is a permissive, MIT-style licence.
2. **`bolero`**, one harness that runs under libFuzzer, AFL or Honggfuzz, or as an ordinary test.
   Flexible, but a larger dependency tree, and it hides which engine found a bug.
3. **A hand-written random-input loop** in `tests/`, with no dependency. It runs on stable and in the
   normal test run, but without coverage guidance it finds far fewer bugs, and it needs the harness
   to be written again for each crate.

For benchmarks:

1. **`criterion`** (MIT or Apache-2.0): statistical sampling, outlier handling, regression
   comparison against a saved baseline; the common choice, stable-compatible. Its default features
   pull in plotting, `rayon` and `clap`; with default features off it needs far fewer crates.
2. **`divan`**: lighter, with attribute-based benchmarks; younger, and with less tooling for
   comparing against baselines.
3. **`#[bench]`** (nightly only) or **a hand-written timing loop**: no dependency, but no statistics.

## Decision

- Fuzzing uses option 1. Each crate that needs it gets `crates/<crate>/fuzz`, a package with its own
  `[workspace]` table so that `libfuzzer-sys` never enters the core workspace, with a committed
  `Cargo.lock`. Fuzz packages are run with `cargo +nightly fuzz run <target>` from the crate folder.
  Nightly is used for fuzzing only; nothing else depends on it.
- Fuzz packages are discovered, never listed: `tools/fuzz-targets.py` finds every
  `crates/*/fuzz/Cargo.toml` and its `[[bin]]` targets, and CI, `mise run deny`, `mise run
  fuzz-build`, the fuzz workflow and Dependabot all work from that. Adding fuzzing to a crate is
  files under `crates/<crate>/fuzz` plus the lock file, in the same pull request as the code, and
  edits no workflow or configuration file.
- Benchmarks use criterion as a dev-dependency, with default features off and only
  `cargo_bench_support`. Benchmarks live in `crates/<crate>/benches/`, with `harness = false`.
- `tools/allowed-deps.txt` lists `criterion` and `libfuzzer-sys`. `deny.toml` adds `NCSA` to the
  allowed licences, and CI checks every fuzz package's dependencies with it.
- Benchmark results are reported in the pull request and in the spec. A benchmark has no pass or
  fail threshold until `goals/budgets.toml` has a budget for it; budgets are set from measured
  results on target hardware (Raspberry Pi class), not from a laptop.

## Consequences

- The workspace builds and tests on stable only. CI type-checks each fuzz package on stable and runs
  a short fuzz smoke test on nightly for each crate with a fuzz package that a pull request
  changes, plus a longer scheduled run of all of them.
- Crashes found by fuzzing are turned into regression tests in the crate's own test folder before the
  fix, never fixed by weakening a test.
- Fuzz corpora are not committed; crash inputs are, as regression tests.
- The criterion dependency tree is part of every `cargo build --all-targets`, so it is a dev-only
  cost; `cargo-deny` checks it with the rest of the workspace.

## Revisit when

`libfuzzer-sys` or `cargo-fuzz` stops being maintained, the project builds on a nightly toolchain
anyway, or a benchmark needs features criterion lacks (for example instruction counts, for stable
numbers on shared CI runners).
