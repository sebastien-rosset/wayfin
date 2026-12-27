# ADR-0032: Routes, waypoints, tracks and the active course

- **Date:** 2026-12-24; sensor values kept with the track 2026-12-27
- **Decider:** product owner

## Context

Plan and Navigate need routes; Review needs tracks; both need to move to and from other tools as
files (#344, #257). ADR-0013 has Signal K paths for live data and serves Signal K Course and Resources,
but nothing says what a route is here, how a planned route differs from the one being followed, where
they are kept, or how they map to GPX.

## The model

| Thing | What it is | Holds |
| --- | --- | --- |
| **Waypoint** | A named place the user keeps | id, name, position, note |
| **Route** | A plan: where to go, in what order. A *planned route* is any saved route | id, revision, name, note, routing profile (ADR-0021), points in order |
| **Route point** | One point of a route | position, name, the waypoint it came from (if any); for the leg that ends here: rhumb line or great circle, arrival radius, cross-track limit |
| **Passage plan** | When the boat would be where: a computed result (ADR-0018) | route id and revision, departure, time at each point, the data used |
| **Active course** | What the engine is navigating to now; at most one | nothing, a position (*go to*), or an **active route** |
| **Active route** | A route being followed | a copy of one revision of the route, direction, index of the next point, where the leg began, when it was activated |
| **Track** | Where a boat has been | name, segments of positions with times; a gap starts a new segment. The *current track* is the one the boat is adding to |
| **Track value** | What the boat measured along the way | time, Signal K path, source, value in SI units |

The **received course** (SPEC-0069) stays what it is: what another device says it is doing. It is never
the active course, and a route received from a device is a route only after the user accepts it (#257).

## Options

Where waypoints, routes and tracks are kept:

1. **One file for each thing**, as ADR-0029 does for documents. The owner can read and repair them. A boat
   with years of use has thousands of waypoints and tracks, so thousands of files to open at start and to
   search, and a change of several things at once (an import, a renamed waypoint in ten routes) cannot
   be made whole or not at all.
2. **SQLite**, as for charts (ADR-0006): transactions, indexes by name and place, one file to copy. The
   owner cannot edit it by hand, and damage to it can reach everything in it.
3. **GPX files as the store.** Readable everywhere, but leg settings and ids go into extensions that
   other tools drop when they save the file again.
4. **Another database.** `redb` is Rust only, but stores keys and values: indexes by name and place would
   be ours to write, and fewer tools open it. `turso`, SQLite rewritten in Rust, reads the same files,
   but is not yet 1.0, has no R*-tree (which ADR-0006 uses) and its build still compiles some C
   (checked 2026-12-24 with 0.8.4). DuckDB is made for analysis, not for many small changes. A database server is
   one more thing to run on a boat.

What the active route is:

- **A reference to the saved route.** One copy; an edit changes at once what the boat steers to. A client
  allowed to change routes but not to activate one (ADR-0003) could then move the autopilot.
- **A copy of one revision.** An edit reaches the boat only when it is applied to the active route.

## Decision

- **The model is the table above.** SI units; a position is WGS84.
- **SQLite (option 2)** for waypoints, routes, saved tracks and the active course: one database in the
  data directory, apart from the chart and environment stores, in WAL mode, a change being durable when
  it is answered. `rusqlite` with the SQLite it bundles is added for it (MIT; SQLite is public domain).
  The engine keeps a backup copy, and everything in it can be exported as GPX. A database that cannot be
  read is reported and left as it is, never replaced by an empty one.
- **Files stay where they are the better fit:** settings and documents (ADR-0029), which are few and are
  edited by hand, and recordings (ADR-0016), which other tools read as they are.
- **Tracks are kept as they are made.** The engine adds points to the current track in the database
  while it runs (by default one every 30 seconds, a setting), so the track is there after a restart and
  is read like routes and waypoints. It is not a separate "history" kept in memory or in another file.
  A recording still holds what was received, for other tools. Thinning old tracks is not decided here.
- **Sensor values are kept with the track, in SQLite.** When a point is due, the engine also adds every
  live value of the own boat, from each source that has one. There is no list of paths fixed in
  advance: a sensor that comes online later is new rows. A value that is not live is not written and
  never repeated. High-rate paths (ADR-0016) are left out. Values are kept also while there is no
  position.
- **The values have a database file of their own.** They grow far faster than the rest, and the backup
  copy of the library must not rewrite them each time. They have a size limit, and the oldest go first;
  track points are never removed by it. They have no backup copy of their own.
- **Other formats are exports, not stores:** Signal K deltas, one JSON object a line, hold every value
  and its source; GPX holds the track; Velocitek VTK holds only position, speed, course, attitude and
  its own timer and button events.
- **The active route is a copy.** Editing the saved route leaves it as it is, and the difference is
  shown. Applying the edit to the active route is a **safety** operation, as activating is.
- **The active course is saved** and restored after a restart, shown as restored. Outputs that the
  autopilot reads (ADR-0013 rule 2) do not start again until the user, or a client granted it, confirms.
- **The engine owns all of it.** Clients read and change it through `engine-api`; saving a route that
  nobody has activated is **change**, offering one is **propose** (ADR-0003). The pure model and its
  checks are in a core crate (ADR-0014).
- **GPX 1.1 is read and written**: waypoint `wpt`, route `rte` with `rtept`, track `trk` with `trkseg`.
  What GPX cannot hold is written as extensions of our own, and the spec lists what another tool loses.
  Import makes new things: it never overwrites one without the user's say and never activates. A GPX
  reader takes any bytes without panicking and is fuzzed.
- The same model is what is served as Signal K Course and Resources (ADR-0013), and what IEC 61174 RTZ
  maps to later.

## Consequences

- Specs, in this order: the route and waypoint library with GPX (#391), the active course (#392), then
  tracks with their GPX export, from a track recording among them (#344).
- The spec of the library gives the tables, the schema version, when the backup is made and how it is
  brought back.
- Undo and sync between devices, which `docs/plan.md` wants from an operation log, are not decided here.
  Stable ids and revisions are what they can build on.
- Nothing is exported by itself: a file is written only when asked for.

## Revisit when

Sync between devices or undo is designed, or the database is slow or too large on the smallest supported
device.
