# SPEC-0004: Geodesy on the WGS84 ellipsoid

- **Status:** Draft (needs approval)
- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0022

## User story

As the engine, I need positions, distances, bearings, legs and distances to legs computed far
more accurately than any chart or sensor, so that clearances, route checks, cross-track error and
routing never lose accuracy to geometry.

As a navigator, I want cross-track error, distance and bearing to a waypoint, and clearances to
be right everywhere: across the antimeridian, near the poles, for very short and very long legs.

## Scope

Pure functions in the `geodesy` core crate, with no I/O. Internally angles are radians and
distances metres; the types make units explicit.

1. **Position:** latitude and longitude on WGS84, built from degrees or radians. Construction
   rejects NaN, infinities and latitudes outside ±90°; longitudes are normalised to (−180°, 180°].
2. **Geodesic inverse:** distance, initial azimuth and final azimuth between two positions.
3. **Geodesic direct:** position and final azimuth from a start, an azimuth and a distance.
4. **Rhumb line inverse and direct:** constant-course legs on the ellipsoid.
5. **Leg:** a geodesic or rhumb-line leg between two positions.
6. **Cross-track and along-track distance** of a position relative to a leg, signed: positive to
   starboard of the direction of travel.
7. **Distance from a position to a leg segment** (closest point on the segment, end points
   included) and the closest point itself.

## Acceptance criteria

Reference values come from GeographicLib's GeodSolve and RhumbSolve (ADR-0022), committed in
`crates/geodesy/tests/data/` with the commands that produced them. "Long" means up to 20,000 km.

1. **Given** the geodesic reference set (random pairs, short, long, nearly antipodal, equatorial,
   meridional and polar cases), **when** the inverse is solved, **then** distance is within
   0.1 mm of the reference, and azimuths within 1e-9 rad of the reference except within 1 km of
   the antipodal point, where the distance criterion alone applies.
2. **Given** the same set, **when** the direct problem is solved from the reference start,
   azimuth and distance, **then** the end position is within 0.1 mm of the reference.
3. **Given** the rhumb-line reference set (including legs along a parallel, along a meridian, crossing
   the antimeridian, and ending at a pole), **when** solved, **then** distance is within 1 mm and
   the course within 1e-9 rad of the reference.
4. **Given** any two valid positions, **when** the inverse and then the direct problem are solved,
   **then** the end position is within 0.1 mm of the second position (property test).
5. **Given** a leg crossing the antimeridian, **when** any function in scope is used, **then** the
   result equals the result for the same leg rotated in longitude so that it does not cross, to
   within the stated accuracy (property test).
6. **Given** two identical positions, **then** the distance is exactly 0; the azimuth follows a
   documented convention; a zero-length leg gives cross-track distance equal to the distance to
   its start point and along-track distance 0.
7. **Given** a leg of up to 1,000 km and a position up to 100 km from it, **when** cross-track and
   along-track distances are computed, **then** each is within 1 mm of the reference computed by
   the intercept method on GeographicLib; the sign is positive when the position is to starboard.
8. **Given** a position and a leg segment, **when** the distance to the segment is computed,
   **then** it is within 1 mm of the reference, the closest point lies on the segment, and when
   the perpendicular foot falls outside the segment the result is the distance to the nearer end
   point (property test against brute-force sampling of the segment).
9. **Given** invalid input (NaN, infinite or out-of-range latitude), **when** a position is built,
   **then** an error is returned; no function in the crate panics or returns NaN for valid
   positions (property and fuzz tests).
10. **Given** the same inputs, **when** a function runs twice on one platform, **then** the results
    are bit-identical. Across x86_64 and aarch64, results agree within the stated accuracy.

## Design

No UI.

## Budgets

No entry in `goals/budgets.toml` yet. The benchmarks below record the cost of the inverse, direct,
cross-track and point-to-leg functions on a Raspberry Pi 5 and a laptop; routing will set the
budget from the first measurements (a weather solve evaluates in the order of 10⁷ legs).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `crates/geodesy/tests/reference.rs::geodesic_inverse` | reference data |
| 2 | `crates/geodesy/tests/reference.rs::geodesic_direct` | reference data |
| 3 | `crates/geodesy/tests/reference.rs::rhumb_inverse_and_direct` | reference data |
| 4 | `crates/geodesy/tests/properties.rs::inverse_then_direct_round_trip` | property |
| 5 | `crates/geodesy/tests/properties.rs::antimeridian_invariance` | property |
| 6 | `crates/geodesy/tests/edge_cases.rs::coincident_points_and_zero_legs` | unit |
| 7 | `crates/geodesy/tests/reference.rs::cross_and_along_track` | reference data |
| 8 | `crates/geodesy/tests/properties.rs::distance_to_segment` | property |
| 9 | `crates/geodesy/tests/properties.rs::no_nan_no_panic` and `crates/geodesy/fuzz/` | property, fuzz |
| 10 | `crates/geodesy/tests/properties.rs::deterministic` | property |
| — | `crates/geodesy/benches/geodesy.rs` | benchmark |

## Out of scope

Map projections for display (a separate spec with the renderer), fast local approximations for
routing inner loops (added with the router, with their own error bounds), geodesic intersections,
polygon areas, and datums other than WGS84.
