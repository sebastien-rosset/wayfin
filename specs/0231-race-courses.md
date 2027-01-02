# SPEC-0231: Race courses in route planning

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0018, ADR-0020

## User story

As a racing navigator, I want the planned route to sail the course (marks left on the side I am
told, gates, lines, areas I must stay out of), so that the route is one I am allowed to sail.

## Words

- **Course:** an ordered list of **elements** and a set of **keep-out areas**, given with a routing
  problem. An element is a **mark** to leave to port or to starboard, or a **line**: two ends to
  pass between, crossed either way or only in a given direction. A gate, a start line and a finish
  line are lines.
- **Course-mark clearance:** a setting of the routing profile, the least distance from the boat to a
  position of the course that it rounds or passes between. Standard: 100 m.

## Acceptance criteria

1. **Given** a mark to leave to port, **when** a route is solved, **then** the route goes round it
   with the mark on the boat's port side (anticlockwise seen from above), and with the side
   reversed it goes round the other way.
2. **Given** any mark of the course, **then** every leg of the route keeps the course-mark clearance
   from its position.
3. **Given** a course that names the same mark twice, or two marks in an order other than the
   nearest, **then** the route rounds them in the order given, each on its side.
4. **Given** a line, **then** the route passes between its two ends; **given** a direction, it
   crosses that way, going round an end to get to the other side where it must.
5. **Given** a keep-out area, **then** no leg enters or crosses it, on the way to any element.
6. **Given** a course that cannot be sailed (land, depth or a keep-out area closes the way to an
   element), **then** the result is "no route", and no part of a route is returned.
7. **Given** a course with a line whose ends are the same place, an area of fewer than three
   corners, an area of more than 100 corners, or more than 100
   elements and areas together, **then** the problem is refused as a bad
   request.
8. **Given** a departure or arrival time, **then** each leg is timed after the one before it, so
   night margins apply where and when the boat is there.
9. **Given** a problem with no course, **then** the result is what it was without this spec.
10. **Given** SPEC-0003 case S9 (three marks with alternating sides, one rounded twice, a gate, a
    finish line, a keep-out area), **then** a check written apart from the router confirms each
    mark's side by the angle the route sweeps about it, the order, the crossings and the keep-out
    area.
11. **Given** a line that cannot be crossed at the place first picked but can elsewhere along it,
    **then** the route crosses it there. **No** route that goes round an end of a line counts as
    crossing it.

## Design

- The router sails the course as a chain of searches. Before searching, each element becomes one or
  more places the route must go through: for a mark, places on a circle about it on the required
  side, close enough together that a straight leg between two keeps the clearance; for a line, a
  place on each side of it, level with a crossing place between its ends.
- ADR-0020's barrier keeps the side: while a mark is next, a ray from it on the side that the
  boat must not pass is closed to the search. Where the course turns more than half a turn about
  the mark the legs in and out cross and no ray is closed. In every case the finished route is
  checked: the angle it sweeps about the mark turns the required way, or there is no route.
- A mark about which the course turns more than 225° towards its side is passed, not rounded:
  turning the other way is the shorter way to say the same.
- The crossing place first tried is where the straight way from the element before to the one
  after meets the line. Where no route is found that crosses there, or the whole route is refused,
  up to nine other places along the line are tried, nearest first. With several lines, the last
  line that still has a place moves on and those after it start again; 40 tries are made for a
  course at most.
- While the route comes to a line and leaves it, the line itself is closed, so it is crossed only
  from the place before it to the place after it, between its ends.
- Keep-out areas are closed to every search of the course.
- The mark's position is the one the course gives. The profile's clearances from charted things
  still apply, also to a charted mark at that position.
- The whole course shares the profile's time limit. The route check of the whole line is as for any
  route; it does not know the course.

## Budgets

The solve time budgets of `goals/budgets.toml` are for cases without a course and are unchanged.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5, 10 | `crates/route/src/router/tests/course.rs` | unit |
| 6 to 9, 11 | `crates/route/src/router/tests/course.rs` | unit |

## Out of scope

- A charted course mark at the course-mark clearance, clearances by condition, and visual
  roundings: #1016.
- The search choosing the crossing that makes the route shortest: #1361.
- Laylines, tacking and the boat's speed: weather routing, #803.
- A screen to draw a course: #1018.
