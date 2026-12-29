# SPEC-0003: Reference routes for the router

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
| S15 | Traffic separation scheme across the direct line, with an inshore traffic zone and a route around it | COLREGs Rule 10: crossing, using, or keeping clear |
| S16 | Strait where a strong current opposes the wind, with an alternative route | Comfort and sea-state costs |
| S17 | Calm band between two breezes | Motoring rules from the profile |
| S18 | Landfall reachable before or after dark depending on the route | Daylight landfall preference |
| S19 | Same problem with a very short solve-time limit | Time limit: best checked route, flagged |
| S20 | Dredged channel through shallows, solved for a deep-draft and a shallow-draft boat | Channel use from depth, not rules; Rule 9 starboard side |
| S21 | Shoal deep enough for the boat, with forecast swell large enough to break on it for part of the period | Breaking seas on shoals |
| S22 | Start in a slip 1 m wider than the boat, between charted pontoons, in a basin charted 0 to 1.8 m with zone of confidence B, for a boat that draws 2 m; the goal in open water | A route from where the boat is, in close quarters |
| S23 | S22 reversed; and the same slip with its basin closed by a charted breakwater | Arrival in a berth; no route where there is no way out |
| S24 | Along a coast to a goal past a strait 1 NM wide, with a passage profile wanting 1 NM from land and accepting 100 m | Wanted and minimum clearances; the close-quarters set not used at sea |
| S25 | The only way to the goal is a pass between rocks and a shore, narrower than twice the passage minimum | The least bad way, near the middle, with warnings |

**Reference solutions** for S1 and S8 are analytic. For S2 to S14 and S22 to S25 the checks are properties
(safety, constraints, convergence, determinism), not a stored arrival time.

### Real-world cases (in `crates/engine/tests/`, nightly)

Public data (NOAA ENC; S-102, S-104 and S-111 where published), downloaded by a script and
compiled by the chart compiler, so they run where compiler and router meet. All of them use NOAA
data, which a workflow snapshots into the repository (`third-party-data/noaa/`):

| Id | Case |
| --- | --- |
| R1 | A San Francisco Bay marina to Kaneohe Bay, Hawaii (the Pacific Cup finish), berth to berth, out through the Golden Gate and the San Francisco traffic separation scheme |
| R2 | The Golden Gate on a strong ebb |
| R3 | The San Juan Islands, through narrow passes with strong currents |
| R4 | Anacortes to Everett, Washington, by the Swinomish Channel (two bridges, one of them fixed at about 75 ft, 22.9 m, above mean high water) or the other way round Fidalgo Island through Deception Pass (strong current, passable near slack water), for three test boats that differ only in air draft (21 m, 23.5 m and 26.5 m, to be set against the charted clearance). There is an alternative way, and the clearance is referenced to mean high water, not to chart datum. |
| R5 | Brisbane Marina, San Francisco Bay, to an anchorage in Drakes Bay: the length of the bay, the Golden Gate, the coast past Point Reyes, arrival at anchor |

## Acceptance criteria

Unless stated, "solved" means solved with a test profile whose accuracy target is 10 minutes or
0.5 %, the larger applying.

1. **Given** S1 or S8 and an accuracy target, **when** solved, **then** the arrival time is within
   the target of the analytic optimum.
2. **Given** any case with a route (all except S11), **when** solved, **then** an independent
   route check (written separately from the router, in the test suite) finds every leg at least
   the effective clearance of its class from every hazard, deep enough by
   `charted depth + predicted level ≥ draft + under-keel clearance`, and passing under structures
   only with `clearance − water rise ≥ air draft + overhead clearance`. In S22 to
   S25 the effective clearance is that of the set and the warnings the result names (criteria 27
   to 30).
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
11. **Given** S1, S2, S3, S8, S9 and R1 to R5, **when** the accuracy target is halved, **then** the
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
17. **Given** R2 to R5 on the Standard device profile, **then** solve time is within
    `coastal_route_s_max_pi5`; **given** R1, the solve time is measured and reported (no budget
    until the first measurements set one; ADR-0020, Open).
18. **Given** S15, **when** solved with a profile that allows crossing, **then** the route uses no
    lane against its direction, enters the separation zone only where it crosses, and while
    crossing a lane keeps a heading within the profile's tolerance of perpendicular to the
    direction of traffic; **when** solved with a profile that avoids schemes, **then** the route
    keeps at least the profile's margin from the scheme or uses the inshore traffic zone, and
    the result lists Rule 10 as shaping those legs.
19. **Given** S16 and S17, **when** solved with a comfort-weighted profile, **then** the route takes
    the alternative to the wind-against-current strait; **and** in the calm band the boat motors
    exactly when the profile's motoring rule says so, within its fuel limit.
20. **Given** S18 and a profile preferring daylight landfall, **then** the route arrives in
    daylight if a route within the profile's limits does; otherwise the result says landfall is
    after dark.
21. **Given** S19, **then** a result is returned within the profile's time limit plus 10 %; it is
    either a route that passes criterion 2's checks, flagged with its estimated accuracy when the
    target was not met, or "no checked route found in time". Never an unchecked route.
22. **Given** R5, **when** solved, **then** the route ends at the anchorage inside the anchoring
    restrictions and depth limits for anchoring, and uses no traffic lane against
    its direction.

23. **Given** S20, **when** solved for the deep-draft boat, **then** the route stays in the channel
    where outside is too shallow for it and, along the channel, on the starboard side; **when**
    solved for the shallow-draft boat with a profile that avoids ship channels, **then** the route
    leaves the channel wherever the depth allows and crosses it rather than following it.
24. **Given** S21, **when** solved, **then** no leg crosses the shoal while the forecast swell
    exceeds the profile's breaking fraction of its depth, and the shoal is usable at other times.
25. *(Withdrawn 2026-12-20 with case R4a. The number stays so that references to criterion 26 and
    the test table keep their meaning.)*
26. **Given** R4, **when** solved for each of the three test boats, **then** (a) the 21 m boat may
    use either way and the independent check confirms any pass under the bridges, with the water
    level taken from the bridge's own reference (mean high water) and not from chart datum;
    (b) the 23.5 m boat passes the Swinomish bridges only when the check finds the clearance, and
    otherwise waits for the water level or takes Deception Pass at slack current, whichever the
    profile prefers, and the result says which; (c) the 26.5 m boat never uses the channel,
    takes Deception Pass, and the result names the bridge as the reason the channel was excluded.
    The test reads the clearance and tide from the data and fails if the data no longer put a boat
    in the class above.
27. **Given** S22, **when** solved, **then** a route is returned from the start to the goal; its
    departure leg crosses no pontoon and no land, is under the close-quarters set, ends at the
    first water from which the passage set holds, and warns where even that set is not kept, with
    the charted depth and the draft. The same holds from a wide basin whose only entrance is
    narrower than the passage set allows. **When** the route is activated, no course along the
    departure leg is sent to the autopilot.
28. **Given** S23, **when** solved, **then** the reversed case arrives under the close-quarters set
    as in criterion 27; a charted rock shallower than the draft on the shortest way out is gone
    round, not over; with the basin closed there is no route and the result names the breakwater;
    and from a start in open water no leg is under the close-quarters set.
29. **Given** S24, **when** solved, **then** legs keep 1 NM from land except in the strait, where
    they keep as far off as it allows and never less than 100 m, with a warning naming the place
    and the distance; and no leg is under the close-quarters set.

30. **Given** S25, **when** solved, **then** a route is returned through the pass; in it, the
    smaller of the distances to the two sides is at least 80 % of half the water's width; each such
    leg warns with the distance kept; no charted depth shallower than the draft is crossed; and no
    course along those legs is sent to the autopilot. **Given** also a longer way that keeps the
    minimum, **then** the route takes it.

Not implemented: #850, criteria 28

## Design

No UI in this spec. Results are checked as data.

Criterion 28 is met but for naming the breakwater (#850). S23's rock is found round only where
the chart outlines the water at the slip's mouth (#849).

## Budgets

`[routing]` in `goals/budgets.toml`: `coastal_route_s_max_pi5` (1.0 s) applies to R2 to R5
(R5 is close to its 30 NM reference); R1 has no budget yet, deliberately: it is measured and reported until the first results set a
target (ADR-0020, Open).
These are engine performance targets; each profile's own solve-time limit is a user setting.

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
| 18 | `crates/route/tests/reference.rs::traffic_separation_rule_10` | unit |
| 19 | `crates/route/tests/reference.rs::comfort_and_motoring` | unit |
| 20 | `crates/route/tests/reference.rs::daylight_landfall` | unit |
| 21 | `crates/route/tests/reference.rs::time_limit_returns_checked_route` | unit |
| 22 | `crates/engine/tests/reference_routes.rs::brisbane_to_drakes_bay` | nightly |
| 23 | `crates/route/tests/reference.rs::channel_use_by_draft_and_rule_9` | unit |
| 24 | `crates/route/tests/reference.rs::breaking_seas_on_shoals` | unit |
| 25 | (withdrawn) | |
| 26 | `crates/engine/tests/reference_routes.rs::bridge_by_air_draft` | nightly |
| 27 to 30 | `crates/route/tests/reference.rs` | unit |
| 27, 28 | `crates/route/tests/reference.rs::close_quarters_from_and_to_a_berth` | unit |
| 29 | `crates/route/tests/reference.rs::wanted_and_minimum_clearances` | unit |
| 30 | `crates/route/tests/reference.rs::least_bad_way_through_a_narrow_pass` | unit |

## Out of scope

Ensembles, departure planner, fleet routing, learned polars, the routing UI, and optimiser
internals beyond ADR-0020.
