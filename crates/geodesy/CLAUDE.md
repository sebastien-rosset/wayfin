# geodesy

WGS84 geodesy (ADR-0014, ADR-0022, SPEC-0004).

- Pure: no I/O, no UI, no GPU, no other workspace crate. Deterministic results.
- Angles in radians and distances in metres internally; types make units explicit.
- Every function has property tests and reference values from GeographicLib (GeodSolve,
  RhumbSolve), with the accuracy target stated in SPEC-0004.
- `geographiclib-rs` types never appear in this crate's public API.
- Write "rhumb line" in prose and `rhumb_line` in code (module, types, functions), never the
  first word alone: `tools/check-name.sh` cannot tell it from the project's working name.
- Handle the antimeridian, poles and zero-length legs explicitly; never return NaN silently.
