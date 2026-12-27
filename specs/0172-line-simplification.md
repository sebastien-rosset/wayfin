# SPEC-0172: Fewer points in tracks and routes, keeping their shape

- **Charter job:** Plan, Navigate, Review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0018, ADR-0020, ADR-0032
- **Issues:** #653
- **Builds on:** SPEC-0004 (geodesy)

## User story

As a skipper or racer, I want a long track or a computed route cut down to few points without losing its
corners, so that it is quick to draw, small to keep and short to follow, and never looks safer than it is.

## One simplification, several uses

| Use | Line | Asks for | Also | Where |
| --- | --- | --- | --- | --- |
| Track read by area | track, shape only | a value for each point, once | | SPEC-0163 (#599) |
| Thinning old tracks | track, shape and time | a tolerance | points that carry a gap or a mark | #635 |
| Device waypoint limit | route | a number of points | named points, route check | #654 |
| Weather route | computed route | a tolerance | tacks and gybes, route check | #655 |

This spec is the simplification itself, a pure module `route::simplify`. It reads and writes nothing.

## The line

Points in order, each a position and, if the caller wants time to count, a time. Each leg is straight in
latitude and longitude (track, as it is drawn and boxed in SPEC-0163), rhumb line or great circle (route). A gap is not part of a line: each segment is a line of its own.

The **error** of a point that is left out:

- **Shape:** its distance to the new leg that replaces it, ends included. A line that goes out and comes
  back therefore keeps its far end, although that lies on the straight line through the start and finish.
- **Shape and time:** its distance to where the new leg puts the boat at the point's time, going evenly
  from one kept point to the next. This keeps stops and changes of speed. It is never less than the shape
  error.

For route legs the bound holds along the whole of each leg left out, not only at its points.

## Which points stay

The first and last point; every point the caller marks to keep; every point where the kind of leg changes.
Between those, two methods, for two needs:

- **Fewest points, for one tolerance** (`simplify`, `limit`): of all the ways to join points of the line by
  legs that pass, the one with the fewest points, and among those the one with the smallest sum of squared
  errors, which puts the turns where the line turns. This is Imai and Iri's shortest path over the allowed
  shortcuts. One new leg replaces at most 1,000 points, and a new leg of a route is at most 100 km
  (SPEC-0175).
- **One value a point, for every tolerance** (`rank`): between two kept points, the point with the largest
  error against the leg joining them is added, and both halves are done the same way (Douglas-Peucker). It
  keeps more points than needed, but a larger tolerance always takes from a smaller one's points, so it is
  worked out once and stored.

## Passing marks on the same side

The caller may give **marks**: positions, such as a buoy to be rounded or a small danger, that the result
must pass as the line does. A new leg is refused when a mark lies inside the area closed by the leg and the
part of the line it replaces: the new leg would pass it on the other side. How far off the mark the leg must
stay is a matter of chart and profile, so it is part of `allowed`.

Simplification only takes points of the line. It does not make a turn wider or move it off a mark: that is
the work of whoever made the line.

## Hard constraints

The tolerance says how much shape may be lost. It never says that a leg is safe or can be sailed: a new leg
that `allowed` refuses is not used at any tolerance, and `limit` says it cannot be done before it uses one.
Offshore, where nothing is refused, long runs of computed points go; near land the test keeps what it needs.

For a route that will be followed, the caller's test covers every hard limit of the route (ADR-0018,
ADR-0020), among them:

| Constraint | Why the shortcut can break it |
| --- | --- |
| land, depth with the tide at that time, air draft, clearances, areas, traffic rules | the new leg crosses water the old one avoided |
| course marks, gates, lines and their order | marks are also given as marks |
| what the boat can sail: wind angle, sea state and wind limits at that time | a beat straightened within a wide tolerance is a course into the wind |
| time: tide gates, opening hours, night margins | a shorter leg arrives at another time |

The test judges one leg at a time, so it takes the times of the line: the new leg leaves `from` at its time
and must reach `to` close enough to its time, by the caller's allowance. Then legs do not depend on each
other. The whole result is still re-timed and route checked (ADR-0020); if that fails, the caller refuses
that leg too and simplifies again.

`rank` takes no test, so it is for drawing only. A route that will be followed is made with `simplify` or
`limit`.

## The operations

| Operation | Gives |
| --- | --- |
| `rank(line, keep)` | for each point, the tolerance below which it is needed; never more than that of the point it was split from. Kept points have no limit |
| `simplify(line, tolerance, keep, marks, allowed)` | the fewest points. `allowed(from, to)`, given as indexes of the line, is the caller's test of a new leg, so that it can see what the leg replaces |
| `limit(line, count, keep, marks, allowed)` | the points of the smallest tolerance found that gives at most `count`, with that tolerance; or that it cannot be done |

`allowed` is not asked about a leg the line already has. The tolerance is in metres, 0 or more.

## Acceptance criteria

1. **Given** any line and tolerance, **then** the result keeps the order, holds the first and last point
   and every marked point, and has only points of the line.
2. **Given** shape error, **then** every point of the line, and every place along its legs, is within the
   tolerance of the leg that replaces it (property, straight, rhumb and great circle legs, 1% allowed).
3. **Given** time error, **then** every point is within the tolerance of the position the result gives for
   its time. **Given** a boat that stops and then goes on in a straight line, **then** the stop stays.
4. **Given** a corner farther than the tolerance from the line between its neighbours in the result, or a
   line that goes out and back, **then** the corner or the far end stays.
5. **Given** a larger tolerance, **then** `rank` selects a subset of what a smaller one selects.
6. **Given** a leg that `allowed` refuses, **then** the result does not have it, unless the line did.
7. **Given** `limit`, **then** the result has at most `count` points; **given** that the marked and checked
   points alone are more, **then** it says so and gives no line.
8. **Given** lines that cross 180°, go near a pole, repeat a position or have one or two points, **then**
   criteria 1 to 5 hold.
9. **Given** any line of valid positions and times, equal or out of order times included, **then** nothing
   panics and the call ends.
10. **Given** a line of up to 12 points, **then** `simplify` gives as few points as the best found by trying
    every choice of points (property).
11. **Given** a line that rounds a mark more closely than the tolerance, **then** the result passes the mark
    on the same side, for a mark left to port and to starboard, and for a mark rounded twice (property: the
    mark is never inside the area between a new leg and what it replaces).
12. **Given** a test that refuses some legs, at any tolerance and in `simplify` and `limit` alike, **then**
    no leg of the result is a new leg that it refuses (property, random tests).

## Design

No UI. `route` core crate, rhumb lines and great circles from `geodesy`. No new dependency. A route leg is
cut into straight pieces (at most 2 km for legs up to 100 km, then at most 20 km), and distances are
measured on a flat map about the place measured, within the 1% of criterion 2. The work list is explicit, not
recursion, so a long line cannot overflow the stack.

`rank` takes, in the worst case, the square of the points. `simplify` can take their cube on a long straight
run, which the limit of 1,000 points a new leg bounds; an implementation may test a flat leg's errors
incrementally to do better. A caller with a very long line may give it in windows, whose ends stay
(SPEC-0163 uses 64 points).

## Budgets

None in `goals/budgets.toml`. The implementation adds a benchmark and reports it.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The promise is a largest distance in metres, with the fewest points for it.** Alternatives:
   Douglas-Peucker alone, which is simpler and faster but keeps more points and can put a turn beside the
   corner; Visvalingam-Whyatt, which gives smooth lines and no bound. A trial on a made-up beating track
   (2,013 points, 59 tacks, 3 m of noise):

   | Tolerance | Douglas-Peucker | Fewest points | Furthest a tack moved (D-P / fewest) |
   | --- | --- | --- | --- |
   | 10 m | 512 points | 366 | 0 / 0 m |
   | 25 m | 124 | 98 | 0 / 0 m |
   | 100 m | 61 | 61 | 88 / 0 m |

   The fewest-points search took about 0.07 s in Python against 0.02 s. Without the tie-break on squared
   errors it moved a tack by 100 m. Cost if wrong: `rank` alone does everything, with more points.
2. **No rule by turn angle.** A turn smaller than the tolerance is left out, however sharp. Alternative:
   also keep every turn above some angle, but position noise at anchor or at low speed is all sharp turns,
   so most of those points would stay. A turn that matters regardless, such as a tack in a computed route,
   is marked by the caller. Cost if wrong: one more option.
3. **The side of a mark is checked here; safety of a leg is the caller's test.** A shortcut within a small
   distance can still cross a shoal or cut inside a buoy. The side is geometry, so the module does it from
   the marks it is given; clearance needs the chart and the profile, so the module asks before it uses a new
   leg. The route check of the whole
   result still runs (ADR-0020). Cost if wrong: an argument changes.
4. **Time is the only extra error.** Alternative: heel, depth or speed also count. Values along a track are
   kept by time (SPEC-0167), and thinning them is #635's. Cost if wrong: a third kind of error.
5. **In `route`, not `geodesy`,** which holds positions and legs, not what a track or a route needs. Cost if
   wrong: a module moves.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8, 10 to 12 | `route::simplify::tests` | unit, property |
| 9 | `crates/route/fuzz` (`simplify`) | fuzz |

## Out of scope

- When and how hard to thin saved tracks: #635.
- The `engine-api` operation that simplifies a saved route: #654.
- Simplifying and re-timing a weather route: #655.
