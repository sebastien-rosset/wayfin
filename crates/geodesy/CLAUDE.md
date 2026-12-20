# geodesy

WGS84 geodesy and projections (ADR-0014).

- Pure: no I/O, no UI, no GPU, no other workspace crate. Deterministic results.
- Angles in radians and distances in metres internally; types make units explicit.
- Every function has property tests and reference values from GeographicLib, with the accuracy
  target stated in its spec.
- Handle the antimeridian, poles and zero-length legs explicitly; never return NaN silently.
