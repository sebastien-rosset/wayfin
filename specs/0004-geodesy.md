# SPEC-0004: Geodesy on the WGS84 ellipsoid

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
   starboard of the direction of travel. For a geodesic leg, cross-track is the length of the
   geodesic through the position that meets the leg at right angles, and along-track is the
   distance along the leg to that point. For a rhumb-line leg, cross-track is the same
   perpendicular geodesic to the rhumb line, and along-track is measured along the rhumb line.
7. **Distance from a position to a leg segment** (closest point on the segment, end points
   included) and the closest point itself.

Cross-track and along-track distance are also available from one call, for a caller that needs
both: finding the foot of the perpendicular is the costly part, and each call finds it again.

## Acceptance criteria

Reference values come from GeographicLib's GeodSolve and RhumbSolve (ADR-0022), committed in
`crates/geodesy/tests/data/` with the commands that produced them. "Long" means up to 20,000 km.

1. **Given** the geodesic reference set (random pairs, short, long, nearly antipodal, equatorial,
   meridional and polar cases), **when** the inverse is solved, **then** distance is within
   0.1 mm of the reference, and azimuths within the azimuth allowance of the reference except
   within 1 km of the antipodal point, where the distance criterion alone applies. The azimuth
   allowance is the larger of 1e-9 rad and 2e-9 m divided by the leg length, because a
   coordinate in degrees is resolved only to 0.8 to 1.6 nm, and the solver's rounding, which
   differs between platform maths libraries, adds a similar amount, so a centimetre leg cannot be
   held to 1e-9 rad.
2. **Given** the same set, **when** the direct problem is solved from the reference start,
   azimuth and distance, **then** the end position is within 0.1 mm of the reference and the
   final azimuth is within the azimuth allowance (not checked at a pole, where it is undefined).
3. **Given** the rhumb-line reference set (including legs along a parallel, along a meridian, crossing
   the antimeridian, and ending at a pole), **when** solved, **then** distance is within 1 mm and
   the course within the azimuth allowance of the reference.
4. **Given** any two valid positions, **when** the inverse and then the direct problem are solved,
   **then** the end position is within 0.1 mm of the second position (property test).
5. **Given** a leg crossing the antimeridian, **when** any function in scope is used, **then** the
   result equals the result for the same leg rotated in longitude so that it does not cross, to
   within the stated accuracy (property test).
6. **Given** two identical positions, **then** the distance is exactly 0; the azimuth follows a
   documented convention; a zero-length leg gives cross-track distance equal to the distance to
   its start point and along-track distance 0.
7. **Given** a leg from 1 m to 1,000 km and a position up to 100 km from it, **when** cross-track
   and along-track distances are computed, **then** each is within 1 mm of the reference computed
   by the intercept method on GeographicLib; the sign is positive when the position is to
   starboard. A shorter leg is not held to this, at a pole or anywhere else: a coordinate is
   resolved only to about 1 nm, so the direction of a very short leg is uncertain, by about 0.2 m
   across at 100 km for a 1 mm leg. Its distance to a position still holds: it is within the
   leg's length, plus 1 mm, of the distance from its start.
8. **Given** a position and a leg segment, **when** the distance to the segment is computed,
   **then** it is within 1 mm of the reference, the closest point lies on the segment, and when
   the perpendicular foot falls outside the segment the result is the distance to the nearer end
   point (property test against brute-force sampling of the segment).
9. **Given** invalid input (NaN, infinite or out-of-range latitude), **when** a position is built,
   **then** an error is returned; no function in the crate panics or returns NaN for valid
   positions (property and fuzz tests).
10. **Given** the same inputs, **when** a function runs twice on one platform, **then** the results
    are bit-identical. Across x86_64 and aarch64, results agree within the stated accuracy.
11. **Given** any leg and position, **when** cross-track and along-track distances are asked for in
    one call, **then** they are bit-identical to those of the two separate calls.

## Design

No UI.

## Budgets

No entry in `goals/budgets.toml` yet. The benchmark (`cargo bench -p geodesy`) records the cost of
the inverse, direct, cross-track and point-to-leg functions; routing will set the budget from the
first measurements on target hardware (a weather solve evaluates in the order of 10⁷ legs).

First measurements, release build on the development machine (a cloud x86_64 VM, not Raspberry Pi
hardware; median of criterion samples, 2026-12-20):

| Function | Time |
|---|---|
| geodesic inverse, short and long | 0.44 µs, 0.72 µs |
| geodesic direct, 100 km | 0.25 µs |
| rhumb-line inverse | 0.18 µs |
| rhumb-line direct, 100 km | 0.98 µs |
| geodesic leg: cross-track, along-track, distance to segment | 2.5 µs, 2.4 µs, 3.3 µs |
| rhumb leg: cross-track, distance to segment | 7.2 µs, 7.8 µs |
| rhumb leg reaching above 75° latitude: distance to segment (search path) | 258 µs |

The polar search path is two orders of magnitude slower than the iteration; it is used only for
rhumb legs that reach above 75° latitude or when the iteration does not converge. Pi 5 numbers are
a follow-up (the CI aarch64 job runs under emulation and says nothing about speed).

## Conventions

- Coincident positions: distance exactly 0; both azimuths and the rhumb-line course are 0 (north).
- The same pole given with different longitudes is one position; `Position` keeps the longitude
  it was given at a pole.
- Rhumb-line direct: going past a pole returns `BeyondPole`; ending exactly at a pole returns the
  pole; a non-finite azimuth, course or distance returns `NotFinite`. Both direct functions
  therefore return `Result`.
- Cross-track, along-track and distance to a segment are found by the geodesic intercept
  iteration. A rhumb line is not defined beyond a pole, so for a rhumb-line leg the extended path
  stops at the poles, and for a rhumb-line leg reaching above 75° latitude, where the line
  spirals tightly, the foot is the point of the path closest to the position (searched within one
  leg length either side of the leg, then refined by the iteration). A rhumb-line leg ending at a
  pole has the pole as its foot for a position beyond it.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `crates/geodesy/tests/reference.rs::geodesic_inverse_distance_within_0_1_mm_of_reference` | reference data |
| 2 | `crates/geodesy/tests/reference.rs::geodesic_direct_final_azimuth_within_1e_9_rad_of_reference` | reference data |
| 1 | `crates/geodesy/tests/reference.rs::geodesic_inverse_azimuths_within_1e_9_rad_of_reference_outside_1_km_of_antipode` | reference data |
| 1, 2, 3, 7, 8 | `crates/geodesy/tests/reference.rs::reference_sets_cover_every_case_the_spec_lists` | reference data (guard) |
| 2 | `crates/geodesy/tests/reference.rs::geodesic_direct_end_position_within_0_1_mm_of_reference` | reference data |
| 3 | `crates/geodesy/tests/reference.rs::rhumb_line_inverse_distance_within_1_mm_of_reference` | reference data |
| 3 | `crates/geodesy/tests/reference.rs::rhumb_line_inverse_course_within_1e_9_rad_of_reference` | reference data |
| 3 | `crates/geodesy/tests/reference.rs::rhumb_line_direct_end_position_within_1_mm_of_reference` | reference data |
| 3 | `crates/geodesy/tests/edge_cases.rs::rhumb_line_direct_past_a_pole_is_an_error` | unit |
| 3 | `crates/geodesy/tests/edge_cases.rs::rhumb_line_direct_from_a_pole_due_south_reaches_the_reference_latitude` | unit |
| 4 | `crates/geodesy/tests/properties.rs::inverse_then_direct_lands_within_0_1_mm_of_second_position` | property |
| 4 | `crates/geodesy/tests/properties.rs::inverse_then_direct_round_trip_holds_for_nearly_antipodal_and_very_close_pairs` | property |
| 5 | `crates/geodesy/tests/properties.rs::antimeridian_geodesic_inverse_equals_result_for_leg_rotated_off_it` | property |
| 5 | `crates/geodesy/tests/properties.rs::antimeridian_geodesic_direct_equals_result_for_start_rotated_off_it` | property |
| 5 | `crates/geodesy/tests/properties.rs::antimeridian_rhumb_line_inverse_and_direct_equal_results_for_rotated_leg` | property |
| 5 | `crates/geodesy/tests/properties.rs::antimeridian_leg_distances_equal_results_for_leg_rotated_off_it` | property |
| 6 | `crates/geodesy/tests/edge_cases.rs::coincident_positions_have_exactly_zero_geodesic_and_rhumb_line_distance` | unit |
| 6 | `crates/geodesy/tests/edge_cases.rs::same_pole_given_with_different_longitudes_is_one_position_with_zero_distance` | unit |
| 6 | `crates/geodesy/tests/edge_cases.rs::coincident_positions_have_azimuths_and_course_of_zero_by_convention` | unit |
| 6 | `crates/geodesy/tests/edge_cases.rs::zero_length_leg_cross_track_equals_distance_to_its_start` | unit |
| 6 | `crates/geodesy/tests/edge_cases.rs::zero_length_leg_along_track_is_zero` | unit |
| 6 | `crates/geodesy/tests/edge_cases.rs::zero_length_leg_distance_is_distance_to_start_and_closest_point_is_start` | unit |
| 7 | `crates/geodesy/tests/reference.rs::cross_track_within_1_mm_of_intercept_reference_and_positive_to_starboard` | reference data |
| 7 | `crates/geodesy/tests/reference.rs::along_track_within_1_mm_of_intercept_reference` | reference data |
| 7 | `crates/geodesy/tests/reference.rs::cross_track_sign_matches_reference_side_of_the_leg` | reference data |
| 7 | `crates/geodesy/tests/edge_cases.rs::cross_track_is_positive_to_starboard_and_negative_to_port` | unit |
| 7 | `crates/geodesy/tests/edge_cases.rs::a_one_metre_leg_holds_the_cross_track_accuracy_up_to_a_pole` | unit |
| 7 | `crates/geodesy/tests/edge_cases.rs::a_leg_under_a_centimetre_still_gives_the_distance_to_its_segment` | unit |
| 11 | `crates/geodesy/tests/edge_cases.rs::offsets_of_a_zero_length_leg_are_the_distance_to_its_start_and_zero_along` | unit |
| 11 | `crates/geodesy/tests/properties.rs::offsets_are_bit_identical_to_cross_track_and_along_track` | property |
| 8 | `crates/geodesy/tests/reference.rs::distance_to_segment_within_1_mm_of_reference` | reference data |
| 8 | `crates/geodesy/tests/reference.rs::closest_point_of_segment_within_1_mm_of_reference` | reference data |
| 8 | `crates/geodesy/tests/properties.rs::distance_to_segment_matches_brute_force_sampling` | property |
| 8 | `crates/geodesy/tests/properties.rs::closest_point_lies_on_the_segment` | property |
| 8 | `crates/geodesy/tests/properties.rs::foot_outside_segment_gives_distance_to_nearer_end_point` | property |
| 9 | `crates/geodesy/tests/edge_cases.rs::position_from_degrees_rejects_nan` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::position_from_degrees_rejects_infinities` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::position_from_degrees_rejects_latitude_beyond_90_degrees` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::position_from_radians_rejects_invalid_input` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::position_accepts_the_poles_and_keeps_their_longitude` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::longitude_is_normalised_into_minus_180_exclusive_to_180_inclusive` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::longitude_in_radians_is_normalised_into_minus_pi_exclusive_to_pi_inclusive` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::degree_and_radian_accessors_agree` | unit |
| 9 | `crates/geodesy/tests/edge_cases.rs::direct_problems_reject_non_finite_azimuth_course_or_distance` | unit |
| 9 | `crates/geodesy/tests/properties.rs::position_from_degrees_accepts_exactly_the_valid_inputs` | property |
| 9 | `crates/geodesy/tests/properties.rs::position_from_radians_accepts_exactly_the_valid_inputs` | property |
| 9 | `crates/geodesy/tests/properties.rs::no_function_panics_or_returns_nan_for_valid_positions` | property |
| 9 | `crates/geodesy/fuzz/fuzz_targets/geodesy.rs` | fuzz (ADR-0023; run `cargo +nightly fuzz run geodesy` in `crates/geodesy`; CI smoke run in `.github/workflows/fuzz.yml`) |
| 3, 9 | `crates/geodesy/src/rhumb_line/tests.rs` (polar inverse and direct against RhumbSolve; finite near a pole; pole limits) | unit |
| 8 | `crates/geodesy/src/leg/tests.rs` (rhumb legs ending at, or spiralling into, a pole; eight high-latitude legs against brute force) | unit |
| 10 | `crates/geodesy/tests/properties.rs::repeated_calls_give_bit_identical_results` | property |
| 10 | Cross-platform agreement: the reference tests run on x86_64 and aarch64 in CI | reference data and the property tests (CI job `aarch64`, qemu user-mode emulation of `aarch64-unknown-linux-gnu`) |
| — | `crates/geodesy/benches/geodesy.rs` | benchmark (criterion, ADR-0023; results above) |

Reference data, its generator and the exact commands: `crates/geodesy/tests/data/` (see its
`README.md`).

## Out of scope

Map projections for display (a separate spec with the renderer), fast local approximations for
routing inner loops (added with the router, with their own error bounds), geodesic intersections,
polygon areas, and datums other than WGS84.
