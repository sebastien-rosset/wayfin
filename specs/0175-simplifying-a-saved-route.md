# SPEC-0175: A saved route with fewer points

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0014, ADR-0032
- **Issues:** #654, #667
- **Builds on:** SPEC-0103 (route library), SPEC-0172 (line simplification)

## User story

As a skipper, I want a route cut down to the points my plotter or autopilot can take, keeping its shape,
so that I can follow the same plan on it.

## The operation

`simplified_route(id, request)`, in the **read** group of the library (ADR-0003). It gives a route and
**saves nothing**. A client that wants to keep it saves it with `add_route`, or with `replace_route` and
the revision it was given, so that a route changed in the meantime is not overwritten.

| The request | Meaning |
| --- | --- |
| `fit` | `Within(metres)`: the fewest points that stay within the tolerance. `AtMost(count)`: at most that many points, at the smallest tolerance found |
| `keep_named` | whether points that have a name or came from a waypoint stay |
| `keep` | indexes of other points that stay |
| `marks` | up to 1,000 positions that the result passes on the same side as the route does |

| The answer | Holds |
| --- | --- |
| `route` | the name and note of the saved route, and the points that stay |
| `revision` | the revision of the saved route it was made from |
| `kept` | the index in the saved route of each point that stays |
| `tolerance` | in metres: the one asked for, or the one found for `AtMost` |

The shape error is that of SPEC-0172: routes have no times.

## Which points stay

The first and last; those the request keeps; those where the leg method changes (rhumb line, great
circle); and those where the cross-track limit changes. A point that stays is unchanged: its position,
name, waypoint link and leg settings. So a new leg has the method and cross-track limit of every leg it
replaces, and the arrival radius of the point it ends at. The first point has no leg.

**No new leg is longer than 100 km.** A leg that the saved route already has stays as it is, however long.
So a 6,000 km route keeps at least 60 points, and `AtMost` below what this allows is `CannotFit`.

## Checked against the chart

`simplified_route` reads the library only, so its new legs are not checked: a new leg can cross land
or shoal water that the saved route goes round, by up to the tolerance, which `AtMost` can make
large. The answer says the tolerance so that a client can judge it, and `marks` holds the side of
what the client knows about.

A client with a chart store asks the charts instead: `simplify_checked(saved, request, boat,
profile, stop)`. It gives the same answer, except that no new leg has a finding that blocks in the
check of SPEC-0193 at the night margins of the profile, which are never less safe than the day ones
(ADR-0017). With no profile in the request the route's own is used (SPEC-0103), else
Standard. A leg that the saved route already has is not judged.

The check says some things that do not block: an area to take care in, a traffic zone, a lane
crossed at a slant, a fairway used or run along on its port side, a lateral mark passed outside its
channel, a traffic scheme passed too near. No new leg has one of these, about a charted thing,
that none of the legs it replaces has about that thing: crossing one area to take care in does not
allow a shortcut into another.

A leg where no chart covers the water blocks, so with no charts nothing is taken out. When the
check refuses so much that `AtMost` cannot be met, the answer is `CannotFit` with the fewest points
whose new legs all pass. The client may stop the work, which can take many times as long as without
the check.

## Refusals

| Case | Answer |
| --- | --- |
| no route with this id | `NotFound` |
| a tolerance that is negative or not a number; a count of 0; an index in `keep` past the end; more than 1,000 marks | `Invalid`, naming the field |
| `AtMost` fewer points than can be reached | `CannotFit { fewest }`, the fewest the request allows, and no route |

## Speed

`route::simplify` can stop early on a track, whose legs are straight, but not on a route, where it tries
every pair of points up to 1,000 apart. Measured on 2026-12-27 on a 4-core x86 cloud machine, release
build, a coastal route with rhumb legs of about 450 m, the same line as a route and as a track:

| Points, cut to | As a route (today) | As a track (early stop) |
| --- | --- | --- |
| 500 to 50 | 11 s | 0.01 s |
| 2,000 to 250 | not finished in several minutes | 0.12 s |
| 2,000 to 50 | not finished | 1.1 s |
| 10,000 to 250 | not finished | 8.6 s |
| 10,000 to 50 | not finished | 55 s |

The implementation therefore gives route legs the early stop too, with a margin for how far a leg of up to
100 km bends, and with the same result as without it. Target on such a machine: 2,000 points to 250 in
under 1 s, and to 50 in under 2 s. With it, measured the same way:

| Points, cut to | As a route |
| --- | --- |
| 500 to 50 | 0.12 s |
| 2,000 to 250 | 0.54 s |
| 2,000 to 50 | 1.5 s |
| 10,000 to 250 | 8.3 s |
| 10,000 to 50 | 57 s |

A track of a night at anchor (960 points within 40 m, to a tolerance of 100 m, where nothing can stop
early) takes 0.02 s.

Refusing a count that is too low takes longer than meeting one, since the search has to try every tolerance:
17 s for 2,000 points to 5, where the fewest is 11.

These figures are for a line that stays below 75° of latitude. The early stop holds up to 84°, with a
margin for how much the flat maps about two places differ there. Above 84° there is none: a new leg can
reach a latitude where the map about its end is too far wrong to rule anything out, and no boat's route
goes there but over the ice.
Measured on 2026-12-30 on a 4-core x86 cloud machine, release build: a coastal route of 2,000 points cut to
250 took 0.8 s at 40°, 0.7 s at 76° and 1.0 s at 83°.

## Acceptance criteria

1. **Given** a saved route and `Within`, **then** every point of the route is within the tolerance of the
   leg that replaces it, and the answer's points are those of the route at `kept`, unchanged.
2. **Given** `AtMost(n)`, **then** the answer has at most `n` points and says the tolerance used; **given**
   a route of `n` points or fewer, **then** all of them, at tolerance 0.
3. **Given** `keep_named`, **then** every named point and every point from a waypoint stays; **given** not,
   **then** they go where the shape allows.
4. **Given** a change of leg method or of cross-track limit, **then** the point between stays.
5. **Given** a mark that the route rounds closer than the tolerance, **then** the result passes it on the
   same side.
6. **Given** a count that cannot be reached, **then** `CannotFit` with the fewest that can, and asking for
   that many succeeds.
7. **Given** each refusal of the table, **then** that answer.
8. **Given** any answer, **then** the library is unchanged, and the answer's route can be saved.
9. **Given** any route and fit, **then** no leg of the answer that the saved route does not have is longer
   than 100 km.
10. **Given** any route of rhumb and great circle legs, **then** the early stop changes no result (property,
   against the search without it).
11. **Given** a route or a track between 75° and 84° of latitude, **then** `route::simplify` stops early as
    it does below 75°.
12. **Given** such a line, **then** the result is the one without the early stop (property).
13. **Given** a route that goes round a danger or an area to take care in, **when** it is
    simplified with the check, **then** no new leg of the answer is one that the check blocks or
    that says something that none of the legs it replaces says, and the other points go as without it; a leg
    of the saved route that stays is not judged.
14. **Given** a check that refuses so much that the count cannot be met, **then** `CannotFit` with a
    fewest that can be met.
15. **Given** a stopped request, or a check that fails, **then** that answer and no route.
16. **Given** a route that names a profile and a request that names none, **then** the route's is used;
    **given** both, the request's.

## Design

No UI, no new dependency. The types, `LibraryRead::simplified_route` and `ChartRead::simplify_checked`
are in `engine-api`; which points stay and the call into `route::simplify` are a pure function in
`route`; `database::Library` reads the route and calls it, and the engine's charts give the check.

The check is asked only of the new legs of an answer. Those it blocks are left out and the line is
cut again, until an answer passes. That is the answer a search that asked about every leg would
give, for far fewer checks.

## Budgets

None in `goals/budgets.toml`. The benchmark of `route::simplify` gains the cases of the table above up to 2,000 points, and the night at
anchor; the cases of 10,000 take too long to repeat and were timed once.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **It reads; it does not save.** Alternative: an operation in the change group that saves a new route.
   Reading lets a client that may not change the library fit a route to a device, and saving is already an
   operation. Cost if wrong: one more operation.
2. **The client says whether named points stay.** Alternative: they always stay (the table of SPEC-0172).
   A file from another tool can name every point, with numbers, and then nothing could be removed. Cost if
   wrong: a field.
3. **Two operations, one checked.** The library has no charts, so its operation stays unchecked and
   the charts give a checked one. Alternative: one operation that checks when there is a chart store,
   where a client cannot tell which answer it got. Cost if wrong: a client calls the unchecked one and
   a shortcut over a shoal is followed.
3a. **A shortcut takes on nothing new of what the check only notes.** Alternative: refuse only what
   blocks, which removes more points and lets a shortcut run up a fairway that the route stays out
   of. Cost if wrong: a few more points near channels and schemes.
4. **Marks come from the request, not from the saved waypoints.** Alternative: every saved waypoint is a
   mark, which is safer without the client doing anything, but a marina or anchorage near the route would
   then hold points for no reason the client can see. Cost if wrong: the engine adds marks itself.
5. **A change of cross-track limit keeps a point.** Alternative: the new leg takes the smallest limit it
   replaces, which removes more points but applies a limit where nobody set it. Cost if wrong: a few more
   points.
6. **A new leg is at most 100 km.** Alternative: no limit, which lets a long ocean route shrink to a
   handful of points, with legs that bend far from a straight line on a chart. 100 km is about half a day's
   sail; a longer route keeps more points, one for each 100 km at least. Cost if wrong: one constant.
7. **`AtMost` uses the fewest-points search, made faster.** Alternative: Douglas-Peucker (`rank`), which
   takes 13 ms for 10,000 points but needs a tolerance 1.0 to 1.9 times as large for the same count
   (2,000 to 250: 160 m against 122 m; 10,000 to 250: 902 m against 583 m) and does not look at marks. The
   search still takes tens of seconds for 10,000 points to 50, which no device asks often. Cost if wrong:
   the method changes behind the same operation.
8. **The answer comes from one call.** Alternative: a job with progress and cancel (ADR-0003, run jobs).
   A route of a few hundred points answers in well under a second; 10,000 points can take a minute, which
   the caller cannot stop. There is no job machinery yet. Cost if wrong: the operation becomes a job.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8 | `crates/route/src/library/tests/simplified.rs` | unit |
| 1, 2, 6 to 8 | `crates/engine/tests/library.rs` | integration |
| 9 to 12 | `route::simplify::tests` | property |
| 13 to 15 | `crates/route/src/library/tests/simplified.rs`, `crates/engine/tests/charts.rs` | unit, integration |

## Out of scope

- Timing: the check keeps the night margins whenever the leg would be sailed.
- Stopping early above 84° of latitude: not wanted (see Speed).
- Simplifying and re-timing a weather route: #655.
