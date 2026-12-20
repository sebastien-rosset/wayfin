# SPEC-0003: Reference routes for the router

- **Status:** Draft (needs approval, and the choice of named real-world cases)
- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0007, ADR-0015, ADR-0017, ADR-0018, ADR-0019, ADR-0020,
  ADR-0021

## User story

As a sailor planning a passage from one berth to another, I want the router to give a route that
is safe on every leg and as fast as the accuracy I asked for, without choosing time steps or
angles, so that I can trust it from the marina channel to the open ocean.

As a racing navigator, I want the route to respect the course (marks left on the required side,
gates, lines, keep-out areas) and my race margins, while still applying wider margins at night or
in heavy weather.

This spec defines the reference cases and the checks the router must pass. It comes before the
router, so its tests drive the implementation.

## Reference cases

### Synthetic cases (in `crates/route/tests/`)

Built from hand-written chart features with the routing-index builder in the `chart` crate
(ADR-0020), and analytic weather and water levels. No chart compiler is involved (ADR-0014).

| Id | Case | What it catches |
| --- | --- | --- |
| S1 | Uniform wind and no current, open water | Accuracy against an analytic optimum |
| S2 | Islet smaller than the largest time step, on the direct line | Stepping over land |
| S3 | 20 m wide channel with paired lateral marks and a bend | Mesh moves, gates, buoyage sides |
| S4 | Obstruction with a charted depth just below draft plus under-keel clearance | Dangers with depth |
| S5 | Fixed bridge passable only below a given water level; tide rising and falling | Time-dependent vertical clearance; wait moves |
| S6 | Two overlapping charts; a rock only in the larger-scale chart; a shoal shallower in S-102 than in the ENC | Shallowest source; point dangers from every source |
| S7 | Area covered only by zone-of-confidence D data; area covered only by a small-scale chart | Data-quality margins; minimum detail for constrained water |
| S8 | Wind shift passing through at a known time | Resolution near weather changes |
| S9 | Course: three marks with alternating sides, one mark rounded twice, a gate, a finish line, a keep-out area | Course constraints |
| S10 | Same water: an inshore race profile by day; the same profile at night in heavy weather | Clearances per class and per condition |
| S11 | Start and goal separated by land with no passage deep enough | Infeasible reported, never relaxed |
| S12 | Passage crossing dusk, and the onset of forecast heavy weather | Conditions evaluated per leg |
| S13 | Traffic separation scheme, a prohibited area, an unsurveyed area | Regulation and unsurveyed water |
| S14 | Light out of order by S-124 warning; mark with unknown lit status; bridge with unknown clearance; missing water-level prediction | Fail-safe defaults |

**Reference solutions** for S1 and S8 are analytic. For S2 to S14 the checks are properties
(safety, constraints, convergence, determinism), not a stored arrival time.

### Real-world cases (in `crates/engine/tests/`, nightly)

Public data (NOAA ENC; S-102, S-104 and S-111 where published), downloaded by a script and
compiled by the chart compiler, so they run where compiler and router meet. Named when this spec
is approved:

| Id | Case |
| --- | --- |
| R1 | Marina berth to an ocean destination berth, including both marina channels |
| R2 | Narrow strait with tidal current stronger than boat speed at times |
| R3 | Island chain with narrow passes |
| R4 | Coastal leg under a bridge with charted vertical clearance |

## Acceptance criteria

Unless stated, "solved" means solved with a test profile whose accuracy target is 10 minutes or
0.5 %, the larger applying.

1. **Given** S1 or S8 and an accuracy target, **when** solved, **then** the arrival time is within
   the target of the analytic optimum.
2. **Given** any case with a route (all except S11), **when** solved, **then** an independent
   route check (written separately from the router, in the test suite) finds every leg at least
   the effective clearance of its class from every hazard, deep enough by
   `charted depth + predicted level ≥ draft + under-keel clearance`, and passing under structures
   only with `clearance − water rise ≥ air draft + overhead clearance`.
3. **Given** S2 with the largest time step forced on (test hook), **when** solved, **then** no leg
   crosses the islet or its clearance.
4. **Given** S3, **when** solved, **then** the route passes every inferred gate in order, stays
   inside the channel, and leaves each lateral mark on the side given by its category and the
   direction of buoyage.
5. **Given** S5 and a departure reaching the bridge at high water, **when** solved, **then** the
   route either waits until the water level gives the clearance or takes another way; no leg
   passes under the bridge without the clearance.
6. **Given** S6, **when** solved, **then** the route avoids the rock and the shoal at its S-102
   depth, and the result lists the large-scale chart as the source for the rock's leg. **Given**
   the same problem built while each chart is the one displayed, **then** the problems and
   results are identical.
7. **Given** S7, **when** solved, **then** clearances in the zone-D area equal the effective
   clearance plus the data-quality margin and those legs are flagged; and no automatic route
   enters the constrained water covered only by the small-scale chart unless the problem carries
   a user override for that area.
8. **Given** S9, **when** solved, **then** an independent winding-number check confirms each mark
   is left on its required side, in course order, including the mark rounded twice; the gate is
   passed between its marks; the finish line is crossed in its direction; and no leg enters the
   keep-out area. **When** one mark's side is reversed, **then** that check confirms the new side.
9. **Given** S10 by day with the inshore race profile, **then** the minimum distance from the
   hull to each course mark is at least the profile's course-mark clearance and at most that
   clearance plus 10 %, and roundings below position accuracy are marked visual. **Given** the
   same profile at night in heavy weather, **then** every unlit mark that is not a course mark is
   at least the profile's night unlit-mark clearance from the hull.
10. **Given** S11, **when** solved, **then** the result is "no route", naming the binding limits and
    where they bind, and no route is returned.
11. **Given** S1, S2, S3, S8, S9 and R1 to R4, **when** the accuracy target is halved, **then** the
    arrival time changes by less than the original target.
12. **Given** S12, **when** solved, **then** legs before dusk use the day effective settings and
    legs after use the night ones; legs in forecast heavy weather use the heavy-weather set; the
    result lists the sets per leg.
13. **Given** S13, **when** solved, **then** the route uses traffic lanes only in their direction,
    never enters the prohibited area, and does not enter the unsurveyed area unless the problem
    carries a user override.
14. **Given** S14, **when** solved, **then** the mark whose light is out and the mark with unknown
    lit status get the unlit clearance (or the lit one if larger); the bridge with unknown clearance
    is not passed; and with no water-level prediction, no tide credit is taken.
15. **Given** an AI- or plugin-supplied problem field that would loosen a setting or limit, **when**
    the problem is built, **then** the effective setting is unchanged; a problem naming a profile
    without a recorded user selection is rejected.
16. **Given** the same problem and data, **when** solved twice, **then** the results are identical.
17. **Given** R1 to R4 on the Standard device profile, **then** solve time is within the
    `[routing]` budgets: coastal cases (R2 to R4) within `coastal_route_s_max_pi5`; R1 within the
    dock-to-dock budget once a maintainer adds it.

## Design

No UI in this spec. Results are checked as data.

## Budgets

`[routing]` in `goals/budgets.toml`: `coastal_route_s_max_pi5` (1.0 s) and
`weather_route_s_max_pi5` (30 s) apply now; a dock-to-dock entry is needed for R1 (ADR-0020,
Open).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `crates/route/tests/reference.rs::analytic_accuracy` | unit |
| 2 | `crates/route/tests/reference.rs::independent_route_check` | property over cases |
| 3 | `crates/route/tests/reference.rs::islet_not_crossed` | unit |
| 4 | `crates/route/tests/reference.rs::channel_gates_and_buoyage_sides` | unit |
| 5 | `crates/route/tests/reference.rs::bridge_clearance_and_waiting` | unit |
| 6 | `crates/route/tests/reference.rs::shallowest_source_independent_of_display` | unit |
| 7 | `crates/route/tests/reference.rs::data_quality_and_minimum_detail` | unit |
| 8 | `crates/route/tests/reference.rs::course_constraints_winding_check` | unit |
| 9 | `crates/route/tests/reference.rs::clearances_per_class_and_set` | unit |
| 10 | `crates/route/tests/reference.rs::infeasible_reported` | unit |
| 11 | `crates/route/tests/reference.rs::convergence` and `crates/engine/tests/reference_routes.rs::convergence` | property; nightly |
| 12 | `crates/route/tests/reference.rs::conditions_per_leg` | unit |
| 13 | `crates/route/tests/reference.rs::regulation_and_unsurveyed` | unit |
| 14 | `crates/route/tests/reference.rs::fail_safe_defaults` | unit |
| 15 | `crates/route/tests/problem.rs::non_user_sources_only_tighten` | property |
| 16 | `crates/route/tests/reference.rs::deterministic` | property |
| 17 | `crates/engine/benches/reference_routes.rs` | benchmark, nightly |

## Out of scope

Ensembles, departure planner, fleet routing, learned polars, the routing UI, and optimiser
internals beyond ADR-0020.
