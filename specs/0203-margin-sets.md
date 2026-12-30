# SPEC-0203: Passage and close-quarters margins, and routes from a berth

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0017, ADR-0018, ADR-0020, ADR-0021
- **Issues:** #815. Builds on SPEC-0193, SPEC-0194 and SPEC-0199. Reference cases: SPEC-0003,
  criteria 27 to 30.

## User story

As a skipper, I want one set of margins for the open water and a tighter one for leaving and
arriving, so that a route starts where my boat is and still keeps well off everything at sea.

## What this is

Today a profile has one value per margin, and the router gives a route that keeps them all or none.
From a berth that is none. This spec adds what ADR-0020 and ADR-0021 decided.

## The profile

The settings a document states today are the **wanted** passage values. Two tables are added:

```toml
[minimum]              # on passage, never passed
land = 25.0
[close_quarters]       # leaving and arriving
land = 0.5
length = 1000.0
```

| Setting | Wanted (Standard) | Minimum (Standard) | Close quarters (Standard) |
| --- | --- | --- | --- |
| 1 | `route::profile::tests` (`standard_has_the_three_sets_of_the_spec` and the three after it) | unit |
| 2 to 4 | `route::router::tests` (`a_way_that_keeps_what_is_wanted_is_taken_without_a_warning`, `a_gap_narrower_than_wanted_is_taken_with_a_warning`, `a_gap_narrower_than_the_minimum_is_the_least_bad_way`, `the_depth_under_the_keel_is_given_up_in_steps`) | unit |
| 5, 6 | `route::router::tests::close` | unit |
| 13 | `route::router::tests::margins::the_depth_under_the_keel_is_given_up_in_steps` | unit |
| 7 | `route::router::tests::berth` | unit |
| 8 | `route::router::tests::berth` | unit |
| 9 | `route::router::tests::sets` | unit |
| 14 | `route::margins::tests`, `route::router::tests::sets`, `database/tests/library.rs`, `navcore` `active_course::tests` | unit |
| 10 | `engine` `course_output::tests`, `signalk/tests/server.rs`, `engine-api` `routing::tests` | unit |
| 12 | `crates/route/tests/reference.rs` | unit |
| 15 | `chart` `index::tests`, `crates/route/tests/reference.rs` | unit |
| 11 | `chart-compiler/tests/router.rs::a_route_from_a_marina_berth_is_found` | NOAA, nightly |
| `land` | 50 | 25 | 0.5 |
| `dangers` | 50 | 25 | 0.5 |
| `lit_marks` | 20 | 10 | 0.5 |
| `unlit_marks` | 30 | 15 | 0.5 |
| `structures` | 20 | 10 | 0.5 |
| `zone_margin` | 500 | 50 | 0 |
| `under_keel` | 0.5 | 0.3 | 0.2 |
| `length` | | | 2,000 |

All in metres. Passage clearances go up to 2 NM (3,704 m). A minimum is at most its wanted value,
and a minimum not stated is the smaller of Standard's and the wanted value. Close-quarters
clearances and `zone_margin` go down to 0, `under_keel` to 0.1, `length` is 50 to 5,000. `overhead`
and `cable_margin` are the same in every set. The night table changes wanted values only: the
minima and the close-quarters values are the same day and night.

## Acceptance criteria

1. **Given** a profile document with the two tables, **then** each set has the values stated and
   Standard's where it states none; a minimum above its wanted value, a value outside its limits or
   an unknown field refuses the document; a value less safe than Standard's is named with its set.
2. **Given** a way that keeps every wanted value, **then** it is the route, with no warning.
3. **Given** no such way and one that keeps every minimum, **then** that is the route; each leg
   nearer than wanted warns with the place, the thing and the distance kept, and in a passage it
   keeps as far from both sides as the water allows.
4. **Given** no way that keeps every minimum, away from both ends, **then** the route whose worst
   place is farthest from things is given, then the least length below the minimum, with warnings;
   it crosses no charted depth below the draft and nothing ADR-0020 lists as never given.
5. **Given** a start from which no way keeps the minimum, **then** the legs from it to the first
   water from which the passage set holds are under the close-quarters set, and the same towards a
   goal. From and to open water, no leg is.
6. **Given** a place farther than `length` from both ends, **then** the close-quarters set does not
   apply there: what passage keeps does, or the least bad way.
7. **Given** a basin that even the close-quarters set does not keep (shallow, unsurveyed, unknown
   depth or too coarse a chart), **then** the deepest charted way is given with a warning at each
   place; **given** a way closed by something never given, **then** no route names it.
8. **Given** a start that charts as land or on a structure, **then** it is joined to the nearest
   charted water by a straight piece of at most 50 m, marked as such.
9. **Given** a route the router found, **then** each leg names its set, and a check of its points
   judges each leg by that set and answers the warnings the router gave; a leg that names none, as
   one drawn by hand, is judged by the wanted values, and one that names close quarters farther
   than `length` from both ends is judged as on passage.
10. **Given** an activated route, **then** no course along a close-quarters leg, or a leg below a
    minimum, is sent to an instrument.
11. **Given** the NOAA cells, **then** a route from a berth in a marina to open water is returned.
12. **Given** SPEC-0003 cases S22 to S25, **then** its criteria 27 to 30 pass.
13. **Given** no way that keeps every minimum, **then** the margin of depth and of position that a
    zone of confidence asks for is given up too where the way needs it, never the charted depth
    below the draft.
14. **Given** a route that is saved, activated or exported, **then** each leg keeps its set and its
    warnings.
15. **Given** a rock, wreck, obstruction, mark or structure in water that the charts outline as one
    area, with a way round it, **then** the router finds that way.

## Design

The router tries the wanted values first, over both areas it looks at. Only if neither holds a way
does it lower the margins in the larger one: three steps between wanted and minimum (of which the
last is the minimum), then sixteenths of the minimum from a half down (a half, three eighths, a
quarter, three sixteenths, an eighth, a sixteenth) and nothing, found by halving. The steps are
fine so that in a pass narrower than a zone's margin of position and a clearance together the way
stays near the middle. In the way
found, a metre below wanted counts as 1,000, and a metre below the minimum or in close quarters as
1,000,000, so that a leg keeps the wanted values wherever it can. Close quarters come between the
minimum and half of it, and only for a leg within `length` of an end, as the crow flies. A berth
(criterion 7) comes last, also only near an end: no clearance, and a charted depth of an area of
at least three quarters, half, a quarter of the draft, then any, unsurveyed included. The highest
that gives a way is taken. The check does not find such a route clear. A zone
margin of nothing asks no margin of any zone of confidence, of position or of depth. A zone margin
below that of a zone's position (A1 5 m, A2 20 m, B 50 m), as on a level below the minimum, is all
that such a zone asks.

No UI. No new dependency. The work is in pull requests, in this order: the profile (criterion
1); wanted, minimum and the least bad way (2 to 4); close quarters and berths (5 to 8, 11); each leg's set
and the check by it (9); what a route keeps and what is not steered (14, 10).

## Budgets

`coastal_route_s_max_pi5` of `goals/budgets.toml` is not met today (SPEC-0199). Trying wanted
values first may search twice; each pull request records the times on the NOAA cells.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The document keeps today's names for wanted values** and adds two tables. Alternative: a table
   per set, renaming today's. Cost if wrong: a change of layout, free before beta.
2. **Standard's minima are half the wanted values.** Alternative: equal to them, so that nothing
   changes until a skipper lowers one; then a strait narrower than 100 m gets only the least bad
   way. Cost if wrong: a route passes nearer than a skipper expects, with a warning.
3. **Standard's zone minimum is 50 m**, that of zone B, for 500 m wanted. On the NOAA cells 500 m
   refuses legs in South Sound and Colvos Passage that 50 m finds. Cost if wrong: a poorly surveyed
   danger lies nearer than charted; the warning names the zone.
4. **Close quarters in Standard: 0.5 m from things, 0.2 m under the keel, no data margin, 2,000 m
   long.** A slip is often 1 m wider than the boat (S22), and most berths on the NOAA cells chart as
   shallow or on land. Alternative: wider values and more berths with no route. Cost if wrong: the
   skipper relies on a chart that is less accurate than these numbers, which the warnings say.

5. **Close quarters reach 2,000 m, not the 1,000 first written**: the way from a Brisbane Marina
   berth to water that a 2 m boat floats in is about 1.5 km. A longer length lets the tight margins
   apply farther out.
6. **A joining piece is at most 50 m**, the error of a position fix and of a chart: it may cross
   charted land or a structure, so it must not be long enough to cross a breakwater.
7. **A leg with no set is judged by the wanted values**, so a route drawn by hand is checked as
   before. Alternative: judge every leg as on passage; then a hand-drawn leg 30 m off land reads
   clear, with a warning.
8. **A course that is not steered is also not served by the Signal K server**, since a client of
   it may steer the boat. Alternative: serve it, and leave the check to each client. Cost if
   wrong: an app over Signal K shows no next point while leaving a berth.
9. **An end is in close quarters only where the passage set gets no farther than `length` from
   it.** Without this, a narrow pass near a start in open water was taken under close quarters,
   against criterion 5. Cost if wrong: from a harbour wider than `length` with a narrow entrance,
   the way out counts as below the minimum, with the same warnings.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `route::profile::tests` (`standard_has_the_three_sets_of_the_spec` and the three after it) | unit |

## Out of scope

Margins around tacks and gybes: #2. Waiting for a water level: #757. Alarm settings per profile
(ADR-0021): #815 does not need them.
