# SPEC-0163: Which waypoints, routes and tracks are in a map area

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0003, ADR-0014, ADR-0030
- **Issues:** #599
- **Builds on:** SPEC-0103 (route library), SPEC-0143 (active course), SPEC-0004 (geodesy), SPEC-0172 (simplification)

## User story

As a skipper with years of waypoints, routes and tracks, I want the chart to show what is in front of me
without delay, so that panning and zooming do not slow down as my library grows.

## The idea

The library keeps, for each thing it can draw, the **boxes** in latitude and longitude that hold what is
drawn. A screen asks which things have a box that meets the area it shows, and reads only those. The
test may answer yes for a thing that turns out to be just outside (a long diagonal leg), which costs a
little drawing. It never answers no for a thing that is inside.

A track is like a route in shape but can have millions of points, so it is also read in part: only the
pieces near the area, with only the detail that the zoom can show.

## Saved tracks

| Thing | Fields |
| --- | --- |
| Track | id, revision, name (1 to 200 characters), segments in order, 1 to 5,000,000 points in all |
| Track point | position, time (UTC, may be absent) |

A gap starts a new segment (ADR-0032), and nothing is drawn across it. A saved point does not change: a track is
added whole or grows point by point while it is the current track (SPEC-0166), and is renamed or deleted. This spec gives the store what drawing needs, adding and
deleting in `database`; how a user saves, lists, renames and imports tracks is #408, built on it.

## The operations

In `engine-api`, in `LibraryRead` (ADR-0003, **read**):

`within(area)` gives the waypoints, routes and tracks that may be drawn in the area.

| | |
| --- | --- |
| Area | south, north, west, east in degrees, WGS84. South is not above north. West greater than east means the area crosses the 180° meridian. West −180 and east 180 is every longitude |
| Waypoints | each as `waypoints` lists them (id, revision, position, name, note) |
| Routes | id, revision and name; the points are read with `route`, and a client may keep them until the revision changes |
| Tracks | id, revision and name; the points are read with `track_lines` |

The order is that in which things were added, and nothing is listed twice. The edges are part of the area.
The client adds its own margin for symbols and labels, and asks again when the view leaves what it asked.

`track_lines(id, area, tolerance)` gives the lines to draw for one track: each a list of track points in
order, from every chunk whose box meets the area, chunks that follow each other joined into one line. The
tolerance is in metres, 0 or more: points that move the line by no more than that are left out. At 0 none is, so that positions and times come as they were added. A screen
passes about what one pixel covers, so that the answer grows with what is seen, not with the track.

## Boxes

A waypoint has one box of no size. A route, and each segment of a track, is cut into **chunks** of at most 64 points, each starting
with the last point of the one before, so that every leg is wholly in one chunk. Each chunk has a box:

- **Longitude:** each leg takes the shorter way round, as it is drawn and steered. A box that crosses
  180° is kept as two.
- **Latitude, rhumb line leg:** the latitudes of its ends.
- **Latitude, great circle leg:** the latitudes of its ends, and that of its highest or lowest point
  when that lies between them. The leg leaves the box of its ends otherwise: London to Tokyo ends at
  51° N and 36° N and goes above 70° N. The point is found from the leg's azimuths (Clairaut), without
  sampling the leg.
- A leg whose ends are 180° of longitude apart, to within 1e-9°, takes every longitude.

A route or segment of one point has one box of no size. A track leg is straight between its points, so its
box is that of its ends.

## Less detail when zoomed out

Routes are returned whole: their points are the plan. Tracks are simplified, without keeping copies. Each
point of a chunk gets its value from `rank` (SPEC-0172, shape error), the chunk being the line, so the first
and last point of each chunk are always kept. `track_lines` reads the points whose value is above the
tolerance.

The values of a chunk are worked out when it is complete: when a track is added, and for the current track
when the chunk reaches 64 points or its segment ends. Until then all its points are returned.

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
7. **Given** an area with south above north, or a value that is not a number or is out of range, or a
   tolerance that is negative or not a number, **then** it is refused and says so.
8. **Given** a track, **when** an area is asked, **then** it is listed when any of its legs passes through
   the area, and `track_lines` returns every such leg at tolerance 0, with positions and times as added.
9. **Given** a track with a gap, **then** no returned line crosses it.
10. **Given** a tolerance, **then** every point left out of a returned chunk is within it of the returned
    line (property, chunks under 100 km across, 1% allowed for the flat projection).
11. **Given** a larger tolerance, **then** the points returned are among those of a smaller one.
12. **Given** a track, **when** an area holds only part of it, **then** points of chunks away from the area
    are not returned.
13. **Given** the current track, **when** it grows, **then** its new legs are found by area at once, the
    points of its unfinished chunk are all returned, and criteria 10 and 11 hold for its complete chunks.
14. **Given** a track of up to 5,000,000 points that is being added, **when** another writer logs the current
    track, **then** no point is refused.
15. **Given** a track that is being added or deleted, **then** no operation lists, reads or changes it; it
    appears whole, and is gone from the start of its deletion.
16. **Given** an add or a delete that is cut short by the process ending, **then** no client sees the track,
    and what was written of it is taken away later, while what another is still writing is left.
17. **Given** a long track that is deleted, **when** another writer logs the current track, **then** no point is
    refused.
18. **Given** a saved track, **then** a point takes less than 60 bytes in `library.db`, boxes and indexes
    included.

## Storage

In `library.db`, with a new schema version (ADR-0030): an R*-tree `extent_box` (south, north, west, east) with a table `extent`
that says which thing each box belongs to and, for a line, its first and last point; tables `track` and
`track_point` (position, time, segment, and the tolerance value). The key of a point is the number of its
track times 2^32 plus its place in the track, so a point holds no id of its track and needs no other index.
All are written in the same transaction as the thing, but for a long track: it is added, and deleted, in
parts of about 20,000 points (an add takes whole chunks; a delete removes at most 20,000 points and 20,000 boxes), each a transaction of its own with a pause of 110 ms after it (longer than
SQLite's longest wait between two tries, 100 ms). Until the track is whole, and from the start of its
deletion, a column says so and no operation knows of it. Whoever writes or removes parts holds the file
`library.lock` shared. A track that is not whole while nobody holds it was left behind: the daily copy,
which also runs when an engine starts, notes which those are while it has the lock alone, then removes them
as a delete does, so that it holds nobody out. A track is deleted once it is hidden: what cannot be removed
then is left for that. SQLite's R*-tree
keeps 32-bit numbers rounded outward, so a box only ever grows, by under 2 m.

## Design

No UI. The boxes and the simplification are computed in `route` (pure, ADR-0014), from `geodesy`; `database` stores and searches
them. No new dependency: the bundled SQLite of `rusqlite` has the R*-tree.

## Budgets

None of `goals/budgets.toml` applies. Measured on 2026-12-26 on an x86 cloud machine with SQLite 3.55.0
in memory, one area holding about 0.2% of the boxes: the R*-tree answers in 0.002, 0.009 and 0.05 ms for
1,000, 10,000 and 100,000 boxes; a scan of a plain table takes 0.035, 0.36 and 3.7 ms.

A track of 1,000,000 points on the same machine, one row a point in a file: 45 MB; all points read in
360 ms; all of it at a coarse tolerance (15,874 points) in 43 ms; 100 chunks in full (6,301 points) in
1.7 ms. A slower computer such as a Raspberry Pi was not measured.

The implementation, in a release build on an x86 cloud machine (2026-12-27), with 10,000 waypoints and a track of
1,000,000 points: `within` 0.3 ms for a small area and 44 ms for the whole world, all 10,000 waypoints
listed.

Measured again on 2026-12-27 with the points keyed as above, on the same kind of machine, a track of
1,000,000 points: `within` 0.3 ms for a small area; `track_lines` 1.3 ms for a small area in full, 60 ms for
all of it at 1,000 m (15,874 points); a point added to the current track 0.2 ms (the median of 200); adding the track 6.4 s and
deleting it 6.1 s, about 5.4 s of each being pauses in which others write; `library.db` 49 MB (140 MB when each
row also held its own id and the track's 32 characters, both indexed). A track of 5,000,000 points: added
in 34 s and deleted in 30 s, while 1,500 points were logged to the current track, the longest wait 36 ms. A
track of 100,000 segments of one point, with a box each: deleted in 1.2 s, no part and its pause over 270 ms.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The boxes are stored, in an R*-tree.** Alternative: each client loads every route and filters in
   memory. That needs no schema change and is enough for hundreds of routes, but every client, MCP and
   network ones included, would repeat the great circle and 180° rules, and saved tracks (#408) would
   make loading everything too slow. Cost if wrong: a table and the code that keeps it.
2. **The engine takes an area, not a scale, and leaves out nothing for being small.** What is too small
   or too crowded to draw is the screen's choice (ADR-0003). Cost if wrong: an argument is added.
3. **Route points are read with `route`, not returned by the query.** A screen reads a route once and
   keeps it while panning. Cost if wrong: one more field.
4. **64 points a chunk.** A route of ordinary length is one box. The longest route (10,000 points) is 159,
   and a track of a million points is 15,873, well inside the measurements above. Smaller chunks reject
   more and store more. Cost if wrong: one constant and a rebuild.
5. **Simplification is worked out once, within each chunk.** Alternative: simplify at each
   query, which reads every point each time the zoom changes. Within a chunk, at least one point in 63 stays
   (79,366 for the longest track seen whole); simplifying a whole segment would go lower, but a track that
   jitters at anchor can make that very slow, and clipping to an area gets harder. Cost if wrong: the values
   are worked out again.
6. **One row a track point.** Alternative: each chunk packed into one value, 32 MB instead of 45 MB in the
   measurement, but no longer readable with SQLite tools. Cost if wrong: a new table.
7. **5,000,000 points a track.** A boat that records every 10 s without stopping for half a year has 1.6
   million. The limit keeps a hostile import from filling the card. Cost if wrong: one constant.
8. **No `cli` command.** The users of this are screens and tools through `engine-api`. Cost if wrong: an
   option on `waypoints` and `routes`.
9. **A long track is written in parts and hidden until it is whole.** Alternative: one transaction, simpler,
   which holds other writers out for as long as it takes. Cost if wrong: every new query of `track` must ask
   for whole ones.
10. **20,000 points a part, 110 ms between parts.** A part holds the database about 50 ms on x86, so a
    machine 50 times slower stays within the 5 s that a writer waits. Larger parts add fewer pauses: 50,000
    would take a 5,000,000 point track about 16 s, not 33 s, and hold it about 125 ms. A track of no more than
    20,000 points has no pause. Recommended as is, as long tracks are added rarely. Cost if wrong: two
    constants.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `route::extent::tests` | unit, property |
| 10, 11 | `route::simplify::tests` | unit, property |
| 13 | `crates/database/tests/extent.rs` | integration (temporary directory) |
| 2, 4 to 9, 12 | `crates/database/tests/extent.rs` | integration (temporary directory) |
| 14 to 18 | `crates/database/tests/long_track.rs` | integration (temporary directory); the largest size is run in release, by hand |

## Out of scope

- Saving a track from a recording, listing, renaming and GPX import and export of saved tracks: #408. A
  GPX file is limited to 100,000 points (SPEC-0103), which long tracks pass; #408 settles that.
- The boat's track that is only in recordings: #605. Vessel history (#505) is not indexed.
- The chart layer itself, and a screen: they come with charts and a head.
