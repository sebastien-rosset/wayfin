# SPEC-0373: Routes are imported and exported as RTZ

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0032
- **Issues:** #395
- **Builds on:** SPEC-0103 (route library and GPX)

## User story

As a skipper who plans on an ECDIS or a shore planning service, I want to load its RTZ route and to
send mine back, so that I do not retype waypoints.

## Rules

RTZ is the route exchange format of IEC 61174. The standard is not free; the layout used here is the
one of the [STM extended Annex S proposal](https://stm-stmvalidation.s3.eu-west-1.amazonaws.com/uploads/20190322122013/ECDIS-Annex-S-version-1.1-STM-Extended_29032017_Final_Proposal.pdf),
version 1.1: a `route` with `routeInfo` and `waypoints`, each waypoint with a `position` and an
optional `leg` that **ends** at it, and a `defaultWaypoint` whose `leg` values apply where a
waypoint's leg says nothing.

| RTZ | Route |
| --- | --- |
| `routeInfo routeName` | name; `Route` when there is none |
| `waypoint` order | point order |
| `waypoint name` | point name |
| `leg geometryType` `Orthodrome` | great circle; otherwise rhumb |
| smaller of `leg portsideXTD` and `starboardXTD`, nautical miles | cross-track limit, metres |

The smaller of the two distances is taken because the route has one limit for both sides and an
alarm that sounds early is the safer error. The turn radius is not an arrival radius and is not
kept. Schedules and extensions are not kept.

## Acceptance criteria

1. **Given** a file whose root is `route` in the namespace `http://www.cirm.org/RTZ/1/0`, `1/1` or
   `1/2`, **when** it is imported, **then** its route is saved as the table says. Legs of the first
   waypoint are ignored.
2. A leg value that the leg does not say is that of `defaultWaypoint`. A distance of 0 is no limit.
3. A waypoint with no position or one out of range, or a file with no waypoint, refuses the route
   and says why; nothing is saved of it.
4. Schedules and extensions are counted as dropped.
5. A file with a document type, over 100 MB, over 100,000 waypoints, or that is not well-formed is
   refused whole. No input makes the reader panic.
6. **Given** a saved route of two or more points, **when** it is exported as RTZ, **then** the file
   is version 1.1 and importing it gives the same name, point positions to 1 cm, names, leg methods
   and cross-track limits (limits of 10 nautical miles or more are left out, as RTZ has no place
   for them).
7. Exporting something that is not a route, or a route of one point, is refused.
8. `cli export --rtz ID` writes the route, and `cli import FILE` reads an RTZ file.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `route::rtz::tests` | unit |
| 5 | `crates/route/fuzz/fuzz_targets/rtz.rs` | fuzz |
| 1, 6 to 8 | `cli/tests/library.rs::a_route_goes_out_and_comes_in_as_rtz` | integration |

## Out of scope

Schedules (speeds and times of a route) and the other fields of a waypoint: #1388.
