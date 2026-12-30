# geodesy

WGS84 geodesy (ADR-0014, ADR-0022, SPEC-0004).

- Pure: no I/O, no UI, no GPU, no other workspace crate. Deterministic results.
- Angles in radians and distances in metres internally; types make units explicit.
- Every function has property tests and reference values from GeographicLib (GeodSolve,
  RhumbSolve), with the accuracy target stated in SPEC-0004.
- `geographiclib-rs` types never appear in this crate's public API.
- Handle the antimeridian, poles and zero-length legs explicitly; never return NaN silently.
- Benchmarks: `cargo bench -p geodesy` (criterion, ADR-0023). Report numbers in the pull request;
  there is no pass or fail threshold until `goals/budgets.toml` has one.
- Fuzzing: `mise run fuzz geodesy geodesy 60` (needs nightly Rust and `MISE_ENV=fuzz mise install`), or `cd crates/geodesy && cargo +nightly fuzz run geodesy`.
  The fuzz package is outside the workspace (own `[workspace]`, own `Cargo.lock`). A crash becomes a
  regression test in `tests/` before it is fixed.
