# SPEC-0143: The active course: go to, follow a route, arrival

- **Charter job:** Navigate
- **Issue:** #392
- **Decision records:** ADR-0003, ADR-0013, ADR-0014, ADR-0032
- **Builds on:** SPEC-0099 (alerts), SPEC-0103 (route library)

## User story

As a skipper, I want to tell the engine where I am going, so that it shows me how far off the track I am,
where to steer and when I have arrived, and later tells my autopilot.

## The active course

At most one, per ADR-0032: nothing, a **go to** (a position and a name), or an **active route** (a copy of
one revision of a saved route, the direction it is followed in, the index of the point the boat is going
to). The **leg** ends at that point. It starts at the route point before it, except for the first leg after
activating or after *go to*, which starts where the boat was then. A go to follows a rhumb line. Applying
route changes keeps the point with the same name and position (of two alike, the nearer in number), else
the one with the same number. A point kept at the same place stays arrived.

## Operations

All are **safety** operations (ADR-0003). The course itself is part of the snapshot, so reading it is a
read.

| Operation | Does |
| --- | --- |
| go to (position, name) | replaces the active course |
| follow (route id, reversed or not, first point) | copies that revision and replaces the active course |
| next point, previous point | moves along the active route |
| apply route changes | copies the saved route's newest revision, keeping the point the boat is going to |
| stop | no active course |

Going to, following and applying need a fresh position. A refusal changes nothing and says why.

## What is computed

At every tick with a fresh position, on the leg's path (rhumb line or great circle, `geodesy::Leg`):

| Value | Meaning |
| --- | --- |
| distance, bearing | from the boat to the point, true, along the leg's kind of path |
| track | the direction of the leg at the boat, true |
| cross-track error | metres off the leg, and the side to steer to |
| closing speed | speed over ground toward the point; absent without a fresh speed and course |
| time to go | distance over closing speed; absent unless closing |

With no fresh position they are all absent. The course stays; nothing old is shown as live.

## Arrival

The boat **arrives** at the point when it comes within the arrival radius, or when it crosses the line
through the point at right angles to the leg (it was short of that line at an earlier fix of this leg and
is now at or past it). The radius is the leg's, else the setting `navigation.arrival_radius`, default 185.2 m
(0.1 nmi).

After *next* or *previous* the radius does not count until the boat has been outside it, so that going
back to a mark just passed is not undone at once. Whether the boat has been short of the line, and this
wait, are saved with the course.

On arrival the alert `navigation.arrival` (caution) is raised, naming the point. On a route with a next
point the course **advances** to it, at most one point a tick. At the last point, and on a go to, the course
stays and says it has arrived.

## Off course

A leg may carry a cross-track limit (SPEC-0103). While the boat has a fresh position and has been farther
from the leg than that limit for 10 s, the alert `navigation.off-course` (warning) is raised, naming the
point, with the distance off (`distance`) and the limit (`limit`) in metres as they were when raised. It
ends when the boat has been within the limit for 10 s, and at once when the leg changes or ends: another
operation on the course, an arrival, or a limit that has been taken away. Without a fresh position a raised
alert is marked unknown, never ended, and both 10 s start again. A leg with no limit, or one that is not a
positive number, raises nothing, and neither does a course that has arrived at its last point.

## Restart

The active course is saved with the library (ADR-0032) and restored at start, marked **restored** until any
operation changes it.

## Acceptance criteria

1. **Given** a go to and a position, **then** distance, bearing, track and cross-track error are those of
   the leg from where the boat was to the point, the side being the one to steer to.
2. **Given** an active route, **then** the values are those of the leg that ends at the next point, on a
   rhumb line or a great circle as that leg says, also across the antimeridian.
3. **Given** a route followed reversed, **then** the points are taken last to first and each leg keeps the
   kind, arrival radius and cross-track limit it has in the route.
4. **Given** a fix within the arrival radius, **then** one arrival alert is raised and the course advances
   to the next point.
5. **Given** a boat that passes the point outside the radius, **then** it arrives when it crosses the
   perpendicular. **Given** a boat that was already past it when the leg began, **then** it does not.
6. **Given** the last point, **then** arriving raises one alert, the course stays and says arrived, and
   leaving and coming back raises no second one.
7. **Given** no fresh position, **then** every computed value is absent and nothing arrives or advances.
8. **Given** an operation with no fresh position, an unknown route, a point outside the route, a next point
   past the end or one before the start, **then** it is refused with the reason and nothing changes.
9. **Given** an edit to the saved route, **then** the active course does not change and says the saved
   route differs, until the changes are applied.
10. **Given** a restart, **then** the course is restored with the same leg and marked restored.
11. **Given** a saved course that cannot be read, **then** there is no active course, a notice says why, and
    the file is left as it is.
12. **Given** the `cli` tool started with `--interactive`, **then** `goto <latitude> <longitude>`,
    `follow <route id>`, `next`, `previous`, `apply` and `goto off` do what the operations do and the print shows the
    course.
13. **Given** a course that cannot be saved, **when** it is stopped, **then** it stops and the answer says it
    was not saved. Any other operation that cannot be saved is refused and leaves the course as it was.
14. **Given** *previous* inside the arrival radius of that point, **then** the course stays on it until the
    boat has left the radius and come back.
15. **Given** a leg with a cross-track limit and a boat farther off it than that for 10 s, on either side,
    **then** one off-course warning is raised, with the distance, the limit and the point; a shorter excursion
    raises none.
16. **Given** an off-course warning, **then** it ends when the boat has been within the limit for 10 s, and at
    once when the leg changes, by any operation or by arriving, or the course is stopped.
17. **Given** an off-course warning and no fresh position, **then** it is unknown and not ended.
18. **Given** a leg with no limit, or a course arrived at its last point, **then** no off-course warning is
    raised.

## Design

No UI. The pure model is in `navcore::active_course`; the types a client reads and changes are in
`engine-api`; `database` keeps it in two tables of the library; `engine` puts them together as it does the anchor watch.

## Budgets

No new entry. A tick computes one leg when a course is active.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `navcore::active_course::tests` | unit, property |
| 8, 9 | `navcore::active_course::tests`, `crates/engine/tests/api.rs` | unit, integration |
| 10, 11 | `crates/database/tests/library.rs`, `crates/engine/tests/api.rs` | integration |
| 12 | `cli` `typed::tests`, `report::tests` | unit |
| 13 | `engine` `active_course::tests` | unit |
| 14 to 18 | `navcore::active_course::tests` | unit |

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The course advances by itself on arrival.** The alternative is to wait for the skipper at every point,
   so the autopilot never gets a new heading unasked. Advancing is what plotters and crews expect, and most
   autopilots ask before a large course change themselves. Cost if wrong: a setting and one branch. The
   autopilot output spec decides what the pilot is told at that moment.
2. **The course is its own record in the snapshot, not store paths.** Signal K's `navigation.course*` paths
   say what another device steers to today (SPEC-0069), and one value per path would mix the two. Outputs
   read the record. Cost if wrong: a mapping to paths when Signal K is served (#312).
3. **A passed perpendicular counts as arrival, without a limit on how far off.** A boat tacking wide of a
   mark would otherwise never advance. The alternative is to require it within the cross-track limit. Cost
   if wrong: a course advances early for a boat that crosses the line far from the mark.
4. **Default arrival radius 0.1 nmi.** A common plotter default; tight enough for coastal marks and wide
   enough for a fix that jitters. It is a setting, read when the engine starts.
5. **The library's schema goes to version 2** for the two new tables, with no reader for version 1
   (ADR-0030). A library made before this is reported as unreadable and left as it is. The alternative is
   a migration. Cost if wrong: a tester exports to GPX with the older build and imports again.
6. **Bearings are true only.** Magnetic ones need the variation at the boat; the output spec adds them if a
   sentence needs them. Cost if wrong: two fields.

7. **Off course is a warning after 10 s.** An unacknowledged warning escalates to an alarm (SPEC-0100).
   The alternative is an alarm at once, as for a dragging anchor: louder, but a tacking boat with a narrow
   limit would sound it on every board. 10 s is the anchor watch's delay: long enough for a fix that jumps,
   short enough to matter. Cost if wrong: two constants.
8. **A restored course is watched like any other**, so a restart under way does not silently stop the
   watching. A boat left moored with yesterday's course may then get one warning, which stopping the course
   ends.

## Out of scope

Sending to an autopilot or any output (#150, #74), accepting a route another device sends (#257), tracks
(#344), the bow offset from the antenna, a cross-track limit for a leg that has none, and laylines or weather
routing. The activation time of a route is #534.
