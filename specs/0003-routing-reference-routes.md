# SPEC-0003: Reference routes for the router

- **Status:** Draft (needs approval, and the choice of named real-world cases)
- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0015, ADR-0017, ADR-0018, ADR-0020

## User story

As a sailor planning a passage from one berth to another, I want the router to give a route that
is safe on every leg and as fast as the accuracy I asked for, without choosing time steps or
angles, so that I can trust it from the marina channel to the open ocean.

As a racing navigator, I want the route to respect the course (marks left on the required side,
gates, lines) and my race margins, while still applying wider margins at night or in heavy
weather.

This spec defines the reference cases and the checks the router must pass. It comes before the
router, so its tests drive the implementation.

## Reference cases

Each case is a fixture in `crates/route/tests/fixtures/`: compiled charts (or a hand-built chart),
weather and water levels, boat, safety configuration, and the expected properties.

**Synthetic cases**, with known answers:

| Id | Case | What it catches |
| --- | --- | --- |
| S1 | Uniform wind, open water | Optimal time known analytically; accuracy target met |
| S2 | Islet smaller than a coarse step, on the direct line | Stepping over land |
| S3 | 20 m wide channel with paired lateral marks and a bend | Following a channel; mesh moves |
| S4 | Obstruction with a charted depth just below draft plus clearance | Dangers with depth; under-keel clearance |
| S5 | Fixed bridge whose clearance clears air draft only at low water | Time-dependent vertical clearance |
| S6 | Two overlapping charts; a rock only in the larger-scale chart | Source selection independent of display |
| S7 | Area covered only by low-quality data | Data-quality margins |
| S8 | Wind shift passing through at a known time | Step size near weather changes |
| S9 | Course with three marks, sides alternating | Rounding side and order |
| S10 | Same water at day with the racing baseline, and at night with heavy weather | Margins per class and per leg |
| S11 | Start and goal separated by land with no passage deep enough | Infeasible reported, never relaxed |

**Real-world cases** on public data (NOAA ENC, S-102, S-104, S-111 where published), to be named
when this spec is approved:

| Id | Case |
| --- | --- |
| R1 | Marina berth to an ocean destination berth, including both marina channels |
| R2 | Narrow strait with strong tidal current |
| R3 | Island chain with narrow passes |
| R4 | Coastal leg under a bridge with charted vertical clearance |

**Reference solutions.** For each case, a reference arrival time comes from the analytical answer
(S1, S8) or from a run at very fine fixed resolution on the same data, stored with the fixture.

## Acceptance criteria

1. **Given** any reference case and an accuracy target, **when** solved, **then** the arrival time
   is within the target of the reference solution.
2. **Given** any reference case, **when** solved, **then** an independent vector route check finds
   no leg within the active clearance of any hazard, below draft plus under-keel clearance plus
   predicted water level, or under a structure without air draft plus overhead clearance.
3. **Given** S2, **when** solved at the coarsest accuracy target, **then** no leg crosses the islet.
4. **Given** S3, **when** solved, **then** the route passes every channel gate in order and stays
   inside the channel, and lateral marks are left on the side the buoyage region requires.
5. **Given** S5 and a departure that reaches the bridge at high water, **when** solved, **then**
   the route waits for, or is timed to, a water level that gives the clearance, or takes another
   way; it never passes under the bridge without the clearance.
6. **Given** S6, **when** solved with the small-scale chart displayed, **then** the route avoids the
   rock, and the result lists the large-scale chart as the source for that leg.
7. **Given** S7, **when** solved, **then** the clearance used in that area is the user's clearance
   plus the data-quality margin, and the leg is marked as relying on low-quality data.
8. **Given** S9, **when** solved, **then** each mark is left on its required side and in order;
   **and when** one side is reversed, **then** the route goes round that mark the other way.
9. **Given** S10 with the racing baseline by day, **then** the route may pass a course mark at the
   racing clearance; **given** night and heavy weather on the same legs, **then** it keeps at
   least the night clearance from every unlit mark. A mark with unknown lit status is treated as
   unlit.
10. **Given** S11, **when** solved, **then** the result is "no route", naming the binding limits and
    where they bind; no route is returned.
11. **Given** any case, **when** the accuracy target is halved, **then** the arrival time changes by
    less than the original target (the result converges).
12. **Given** the same problem and data, **when** solved twice, **then** the results are identical.
13. **Given** R1 to R4 on the Standard device profile, **then** solve time is within the routing
    budget (to be added to `goals/budgets.toml`).

## Design

No UI in this spec. Results are checked as data.

## Budgets

`[routing]` in `goals/budgets.toml` once solve-time entries per route class are added by a
maintainer (ADR-0020, Open).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 11 | `route/tests/reference.rs::accuracy_and_convergence` | property over all cases |
| 2 | `route/tests/reference.rs::independent_route_check` | property over all cases |
| 3 | `route/tests/reference.rs::islet_not_crossed` | unit |
| 4 | `route/tests/reference.rs::channel_gates_and_lateral_sides` | unit |
| 5 | `route/tests/reference.rs::bridge_clearance_with_water_level` | unit |
| 6 | `route/tests/reference.rs::source_selection_independent_of_display` | unit |
| 7 | `route/tests/reference.rs::data_quality_margins` | unit |
| 8 | `route/tests/reference.rs::course_sides_and_order` | unit |
| 9 | `route/tests/reference.rs::margins_per_class_and_leg` | unit |
| 10 | `route/tests/reference.rs::infeasible_reported` | unit |
| 12 | `route/tests/reference.rs::deterministic` | property |
| 13 | `route/benches/reference.rs` | benchmark, nightly |

## Out of scope

Ensembles, departure planner, fleet routing, learned polars, the routing UI, and the choice of
optimiser internals beyond ADR-0020.
