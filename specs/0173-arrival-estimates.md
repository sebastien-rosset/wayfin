# SPEC-0173: Estimated arrival at each point of a course

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0014, ADR-0015
- **Issues:** #607
- **Builds on:** SPEC-0103 (route library), SPEC-0143 (active course), SPEC-0155 (local time),
  SPEC-0161 (history)

## User story

As a skipper, I want to know about when I will be at each point ahead, in the local time there, both for
the route I am following and for one I am only planning.

## Two questions

Both are **read** operations (ADR-0003), worked out when asked. Neither changes the snapshot.

- **The course:** the points still ahead on the active course: the one the boat is going to and those
  after it, or the single point of a go to. The caller may give a speed.
- **A saved route:** all its points, in either direction, without following it. The caller gives a speed,
  and may give a departure time; without one it is the engine's date now.

## The answer

For each point, in order: its position and name, the distance to it along the legs (metres), the time to
it (seconds), the arrival (UTC), and the local time there with its zone and offset (SPEC-0155).

Each leg is measured on its own path, rhumb line or great circle. For the course, the first distance is
from the boat; for a saved route, its first point is the departure: distance 0, arrival at the departure
time.

The arrival is the departure or the engine's date plus the time to the point. Without a date (SPEC-0153)
and with no departure given, distances and times to each point are still answered, and the arrival and
local time are absent.

## The speed

One estimate is a distance over a speed. The answer says which speed was used.

| Case | To the point the boat is going to | Each leg after it |
| --- | --- | --- |
| speed given | the given speed | the given speed |
| course, none given | the course's time to go (speed toward the point, SPEC-0143) | the average speed over ground of the last 10 minutes |

There is **no estimate** where there is nothing honest to divide by. The point is still listed, and every
later one has none either:

- with no speed given: the boat is not closing on the point at 0.25 m/s (about half a knot) or more, or
  has no fresh speed and course;
- with no speed given, for the later points: the average speed over ground is under 0.25 m/s;
- the course has arrived at its last point or at its go to;
- the arrival would be past the last instant a calendar has (the time to the point is still given).

A given speed that is not finite or is outside 0.25 to 50 m/s is refused. With no fresh position the course
question answers no distance either, only the points. With no active course it answers that there is none.

## Acceptance criteria

1. **Given** a saved route, a speed and a departure, **then** each point has the summed leg distances, on
   each leg's kind of path, that distance over the speed, and the departure plus that time.
2. **Given** the route reversed, **then** points and legs are taken last to first, as when following it.
3. **Given** no departure, **then** it is the engine's date; **given** an unknown date, **then** times to
   each point are answered and arrivals and local times are absent.
4. **Given** an active route, **then** only the point the boat is going to and those after it are listed,
   the first distance being the course's own.
5. **Given** no speed, **then** the first time is the course's time to go and each later leg adds its length
   over the average speed over ground of the last 10 minutes.
6. **Given** a speed for the course, **then** it is used for every leg, also when the boat is not closing.
7. **Given** any case of "no estimate" above, **then** that point and every later one have none, and no
   speed or value that is not fresh is used.
8. **Given** points in different zones and instants each side of a daylight saving change, **then** each has
   the zone and offset of its own position and arrival.
9. **Given** an unknown route, a speed out of range or no active course, **then** it is refused with the
   reason.
10. **Given** an arrival past the calendar, **then** it is absent and nothing panics.
11. **Given** the `cli` tool started with `--interactive`, **then** `eta` and `eta <knots>` print the course's
    points with distance, arrival in UTC and local time with its offset.

## Design

No UI. A pure function in `navcore` takes the points, the distance to the first, the speeds and the start
instant. `engine` gives it the course or the saved route and the average from the history (SPEC-0161), and
adds the local time from `timezones`. `engine-api` gets the two operations and their answer types. No
dependency is added and nothing is saved.

## Budgets

No entry of `goals/budgets.toml` changes. Nothing is computed until asked.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7, 10 | `navcore::arrivals::tests` | unit, property |
| 3, 4, 7 to 9 | `crates/engine/tests/arrivals.rs` | integration |
| 11 | `cli` `typed::tests`, `report::tests` | unit |

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **Planned routes are answered too, not only the course.** The issue says "course"; the planning screen
   that depends on it (#570) needs a route that is not being followed. Alternative: the course only, and a
   planner gets nothing until the boat sets off. Cost if wrong: one operation removed.
2. **Asked for, not part of the snapshot.** A snapshot field would be read without asking, but every tick
   would look up a zone for every point ahead. Cost if wrong: the same answer type moves into the snapshot.
3. **Later legs use the average speed over ground, not the speed toward the next point.** Speed toward
   this mark says nothing about a leg on another heading: beating to it and reaching after it would make the
   rest of the passage look far too long. The average speed over ground has the opposite fault, too early
   for a leg that will need tacking, until #662. Alternative: estimate only the next point under way. Cost
   if wrong: later arrivals are dropped.
4. **The first point keeps the time to go the course already gives**, so two answers never disagree. It
   moves with each gust and tack. Alternative: average it over 10 minutes too, steadier but unlike the
   course and the arrival time sent to instruments. Cost if wrong: one line.
5. **No planned speed is saved**, neither a setting nor on the route: the caller gives it. Alternative: a
   setting with a default such as 5 kn, so that a route always has times, from a number that fits few
   boats. Cost if wrong: a setting added.
6. **10 minutes** is long enough to cover a tack or a lull and short enough to follow a change of wind.
   **0.25 m/s** is above the speed a still receiver reports, so an anchored boat gets no arrival weeks
   away. **50 m/s** (97 kn) is above any boat this serves and catches a speed given in the wrong unit.
   Alternative: settings for the three. Cost if wrong: a number.

## Out of scope

- Screens that show this: #570.
- Wind angle, forecast and tides on the legs ahead: #662.
- Arrival at waypoints in data sent to instruments: it stays as SPEC-0145 and SPEC-0152 say.
