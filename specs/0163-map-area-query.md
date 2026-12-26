# SPEC-0163: Which waypoints and routes are in a map area

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0003, ADR-0014, ADR-0030
- **Issues:** #599
- **Builds on:** SPEC-0103 (route library), SPEC-0143 (active course), SPEC-0004 (geodesy)

## User story

As a skipper with years of waypoints and routes, I want the chart to show what is in front of me without
delay, so that panning and zooming do not slow down as my library grows.

## The idea

The library keeps, for each thing it can draw, the **boxes** in latitude and longitude that hold what is
drawn. A screen asks which things have a box that meets the area it shows, and reads only those. The
test may answer yes for a thing that turns out to be just outside (a long diagonal leg), which costs a
little drawing. It never answers no for a thing that is inside.

## The operation

In `engine-api`, in `LibraryRead` (ADR-0003, **read**):

`within(area)` gives the waypoints and the routes that may be drawn in the area.

| | |
| --- | --- |
| Area | south, north, west, east in degrees, WGS84. South is not above north. West greater than east means the area crosses the 180° meridian. West −180 and east 180 is every longitude |
| Waypoints | each as `waypoints` lists them (id, revision, position, name, note) |
| Routes | id, revision and name; the points are read with `route`, and a client may keep them until the revision changes |

The order is that of `waypoints` and `routes`, and nothing is listed twice. The edges are part of the area.
The client adds its own margin for symbols and labels, and asks again when the view leaves what it asked.

## Boxes

A waypoint has one box of no size. A route is cut into **chunks** of at most 64 points, each starting
with the last point of the one before, so that every leg is wholly in one chunk. Each chunk has a box:

- **Longitude:** each leg takes the shorter way round, as it is drawn and steered. A box that crosses
  180° is kept as two.
- **Latitude, rhumb line leg:** the latitudes of its ends.
- **Latitude, great circle leg:** the latitudes of its ends, and that of its highest or lowest point
  when that lies between them. The leg leaves the box of its ends otherwise: London to Tokyo ends at
  51° N and 36° N and goes above 70° N. The point is found from the leg's azimuths (Clairaut), without
  sampling the leg.
- A leg whose ends are 180° of longitude apart, to within 1e-9°, takes every longitude.

A route of one point has one box of no size.

## What is not in the query

- **The active course** is in the snapshot, in memory, and is always drawn, whatever the area (a copy of
  a route may differ from the saved one).
- **AIS targets, own ship, anchor watch and guard zones** are in the snapshot too. They are few and move,
  so a client tests them itself and no index is kept.
- **Chart features** have their own index in the chart store (ADR-0006).

## Acceptance criteria

1. **Given** waypoints and routes, **when** an area is asked, **then** every waypoint in it and every route
   with a leg through it is listed, rhumb line and great circle legs both (property: points sampled
   along random legs are never missed).
2. **Given** a waypoint or a chunk whose box does not meet the area, **then** it is not listed for it.
3. **Given** a great circle leg that rises above both its ends, **when** an area that holds only its
   highest part is asked, **then** its route is listed. The same for the southern hemisphere.
4. **Given** a leg or an area that crosses 180°, **then** criteria 1 and 2 hold on both sides of it, and
   nothing is listed twice.
5. **Given** a route of more than 64 points, **when** an area that lies inside its whole extent but away
   from every chunk is asked, **then** it is not listed.
6. **Given** any change (add, replace, delete, import, a waypoint replaced so that route points move with
   it), **then** the next answer is that of the new content. A change that is refused or cut short leaves
   the boxes as they were.
7. **Given** an area with south above north, or a value that is not a number or is out of range, **then**
   it is refused and says so.

## Storage

In `library.db`, schema version 4: an R*-tree `extent_box` (south, north, west, east) with a table `extent`
that says which thing each box belongs to, written in the same transaction as the thing. SQLite's R*-tree
keeps 32-bit numbers rounded outward, so a box only ever grows, by under 2 m.

## Design

No UI. The boxes are computed in `route` (pure, ADR-0014), from `geodesy`; `database` stores and searches
them. No new dependency: the bundled SQLite of `rusqlite` has the R*-tree.

## Budgets

None of `goals/budgets.toml` applies. Measured on 2026-12-26 on an x86 cloud machine with SQLite 3.55.0
in memory, one area holding about 0.2% of the boxes: the R*-tree answers in 0.002, 0.009 and 0.05 ms for
1,000, 10,000 and 100,000 boxes; a scan of a plain table takes 0.035, 0.36 and 3.7 ms.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The boxes are stored, in an R*-tree.** Alternative: each client loads every route and filters in
   memory. That needs no schema change and is enough for hundreds of routes, but every client, MCP and
   network ones included, would repeat the great circle and 180° rules, and saved tracks (#408) would
   make loading everything too slow. Cost if wrong: a table and the code that keeps it.
2. **A new schema version.** A library of version 3 stops opening (ADR-0030): export it as GPX before
   updating. Alternative: add the tables without a new version, where an older engine would change
   routes and leave the boxes wrong, so things would vanish from the map. Cost if wrong: none after
   pre-release starts.
3. **The engine takes an area, not a scale, and leaves out nothing for being small.** What is too small
   or too crowded to draw is the screen's choice (ADR-0003). Cost if wrong: an argument is added.
4. **Route points are read with `route`, not returned by the query.** A screen reads a route once and
   keeps it while panning. Cost if wrong: one more field.
5. **64 points a chunk.** A route of ordinary length is one box. The longest route (10,000 points) is 159,
   and a season of saved track at a million points would be about 16,000, well inside the measurements
   above. Smaller chunks reject more and store more. Cost if wrong: one constant and a rebuild.
6. **No `cli` command.** The users of this are screens and tools through `engine-api`. Cost if wrong: an
   option on `waypoints` and `routes`.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `route::extent::tests` | unit, property |
| 2, 4 to 7 | `crates/database/tests/extent.rs` | integration (temporary directory) |

## Out of scope

- **Saved tracks** do not exist yet (#408). Their spec adds them to this query with the same chunks and
  boxes, and draws them simplified: the client gives a tolerance in metres, and each track point keeps,
  from when it was saved, the largest tolerance at which it is still needed (Douglas-Peucker), so that
  one copy of the track serves every zoom.
- Tracks read from recordings and vessel history (#505) are not indexed.
- The chart layer itself, and a screen: they come with charts and a head.
