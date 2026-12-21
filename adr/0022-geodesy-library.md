# ADR-0022: Geodesy library and property-test framework

- **Status:** Accepted
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

The `geodesy` crate (ADR-0014) needs geodesic distance and azimuth on the WGS84 ellipsoid
(the inverse and direct problems) at accuracy far beyond what navigation needs, so that every
error budget downstream (clearances, route checks, cross-track error) is spent elsewhere. Karney's
algorithms (GeographicLib) are the reference for this. The crate also needs rhumb lines,
cross-track and along-track distance, and distance from a point to a leg, which the Rust port of
GeographicLib does not provide. Every crate in the project needs property tests.

## Options

1. **Implement Karney's geodesic algorithms ourselves.** No dependency; months of careful work
   to reach the accuracy of an existing, tested port.
2. **Bind the C or C++ GeographicLib.** The reference implementation; brings a C or C++ build into
   a core crate and every target, including the web build.
3. **Use `geographiclib-rs`**, the pure-Rust port maintained under georust: direct and inverse
   geodesics, MIT licence, `no_std`-friendly through `libm`. Wrap it behind the crate's own types,
   and implement rhumb lines, intercepts and leg distances ourselves.

For property tests: `proptest` (MIT or Apache-2.0), or `quickcheck`. `proptest` has shrinking
with strategies per type and is the common choice.

## Decision

- Option 3. `geodesy` depends on `geographiclib-rs` with default features off (the optional
  `accurate` feature is only for polygon areas). Its types never appear in `geodesy`'s public
  API, so it can be replaced without changing callers.
- Rhumb lines, cross-track and along-track distance, and distance from a point to a leg are
  implemented in `geodesy`. Rhumb lines use the isometric latitude (written from exact
  colatitudes so it stays accurate at the poles) and the meridian arc, integrated numerically
  from the meridian radius of curvature with Gauss-Legendre steps and inverted with Newton's
  method; the course is the arctangent of the longitude difference over the isometric-latitude
  difference. This is accurate to nanometres and simple to verify against RhumbSolve; a series
  form (Karney) is a possible speed-up if profiling asks for it. Leg distances use the geodesic
  intercept iteration. GeographicLib is MIT licensed, so its code may be consulted and adapted with
  attribution; the clean-room rule (CONTRIBUTING.md) concerns GPL code.
- `proptest` is the property-test framework for all crates, as a dev-dependency only.
- Reference values for tests are generated with GeographicLib's command-line tools (GeodSolve,
  RhumbSolve) and committed with the exact commands that produced them, so tests need no C or
  C++ library.

## Consequences

- `tools/allowed-deps.txt` lists `geographiclib-rs` and `proptest`. `libm`, brought in by
  `geographiclib-rs`, is a transitive dependency and is checked by `deny.toml`.
- Licences: `geographiclib-rs` and `libm` are MIT (`libm` also Apache-2.0); `proptest` is MIT or
  Apache-2.0. All pass `deny.toml`.
- Upgrades of `geographiclib-rs` re-run the full reference set before merging.

## Revisit when

A needed geodesic function is missing from `geographiclib-rs` and cannot be built on its
inverse and direct solutions, or the crate stops being maintained.
