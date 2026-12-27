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

Points in order, each a position and, if the caller wants time to count, a time. Each leg is straight
(track), rhumb line or great circle (route). A gap is not part of a line: each segment is a line of its own.

The **error** of a point that is left out:

- **Shape:** its distance to the new leg that replaces it, ends included. A line that goes out and comes
  back therefore keeps its far end, although that lies on the straight line through the start and finish.
- **Shape and time:** its distance to where the new leg puts the boat at the point's time, going evenly
  from one kept point to the next. This keeps stops and changes of speed. It is never less than the shape
  error.

For route legs the bound holds along the whole of each leg left out, not only at its points.

## Which points stay

The first and last point; every point the caller marks to keep; every point where the kind of leg changes.
Between two kept points, the point with the largest error against the leg joining them is added, and both
halves are done the same way (Douglas-Peucker) until no error is above the tolerance. The corners that
matter most are therefore taken first.

## The operations

| Operation | Gives |
| --- | --- |
| `rank(line, keep)` | for each point, the tolerance below which it is needed; never more than that of the point it was split from, so one pass serves every tolerance. Kept points have no limit |
| `simplify(line, tolerance, keep, allowed)` | the points that stay. `allowed(from, to)` is the caller's test of a new leg; a leg it refuses is split again, whatever the error |
| `limit(line, count, keep, allowed)` | the points of the smallest tolerance found that gives at most `count`, with that tolerance; or that it cannot be done |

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

## Design

No UI. `route` core crate, distances from `geodesy`. No new dependency. A leg under 100 km may be measured
on a flat projection; longer ones are measured on the ellipsoid and sampled. The work list is explicit, not
recursion, so a long line cannot overflow the stack.

The time taken grows with the points times the depth of splitting, and with the square of the points in the
worst case. A caller with a very long line gives it in windows, whose ends stay (SPEC-0163 uses 64 points).

## Budgets

None in `goals/budgets.toml`. The implementation adds a benchmark and reports it.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The promise is a largest distance in metres.** Alternative: Visvalingam-Whyatt, which drops the point
   with the smallest triangle and gives smoother lines, but no bound. In a trial on a made-up beating track
   (2,013 points, 59 tacks, 3 m of noise) both kept every tack; at the same 124 points the largest error was
   25 m against 35 m, and at 61 points 81 m against 59 m. A bound is what a route check and thinning, which
   deletes, can rely on. Cost if wrong: a second method beside this one.
2. **No rule by turn angle.** A turn smaller than the tolerance is left out, however sharp. Alternative:
   also keep every turn above some angle, but position noise at anchor or at low speed is all sharp turns,
   so most of those points would stay. A turn that matters regardless, such as a tack in a computed route,
   is marked by the caller. Cost if wrong: one more option.
3. **A route's safety is the caller's test.** A shortcut within a small distance can still cross a shoal,
   so the module asks before it uses a new leg and knows nothing of charts. The route check of the whole
   result still runs (ADR-0020). Cost if wrong: an argument changes.
4. **Time is the only extra error.** Alternative: heel, depth or speed also count. Values along a track are
   kept by time (SPEC-0167), and thinning them is #635's. Cost if wrong: a third kind of error.
5. **In `route`, not `geodesy`,** which holds positions and legs, not what a track or a route needs. Cost if
   wrong: a module moves.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8 | `route::simplify::tests` | unit, property |
| 9 | `crates/route/fuzz` (`simplify`) | fuzz |

## Out of scope

- When and how hard to thin saved tracks: #635.
- The `engine-api` operation that simplifies a saved route: #654.
- Simplifying and re-timing a weather route: #655.
