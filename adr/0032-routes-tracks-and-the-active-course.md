# ADR-0032: Routes, waypoints, tracks and the active course

- **Date:** 2026-12-24
- **Decider:** product owner

## Context

Plan and Navigate need routes; Review needs tracks; both need to move to and from other tools as
files (#344, #257). ADR-0013 has Signal K paths for live data and serves Signal K Course and Resources,
but nothing says what a route is here, how a planned route differs from the one being followed, where
they are kept, or how they map to GPX. `docs/plan.md` expected them in SQLite as an operation log.

## The model

| Thing | What it is | Holds |
| --- | --- | --- |
| **Waypoint** | A named place the user keeps | id, name, position, note |
| **Route** | A plan: where to go, in what order. A *planned route* is any saved route | id, revision, name, note, routing profile (ADR-0021), points in order |
| **Route point** | One point of a route | position, name, the waypoint it came from (if any); for the leg that ends here: rhumb line or great circle, arrival radius, cross-track limit |
| **Passage plan** | When the boat would be where: a computed result (ADR-0018) | route id and revision, departure, time at each point, the data used |
| **Active course** | What the engine is navigating to now; at most one | nothing, a position (*go to*), or an **active route** |
| **Active route** | A route being followed | a copy of one revision of the route, direction, index of the next point, where the leg began, when it was activated |
| **Track** | Where a boat has been | name, segments of positions with times; a gap starts a new segment |

The **received course** (SPEC-0069) stays what it is: what another device says it is doing. It is never
the active course, and a route received from a device is a route only after the user accepts it (#257).

## Options

Where waypoints, routes and tracks are kept:

1. **SQLite, as an operation log.** Undo and sync between devices come with it, and large tracks are
   quick to query. It is a new dependency with C code, the owner cannot read or repair it, and sync is
   not being built yet.
2. **One file for each thing, in the data directory**, under the rules of ADR-0029 documents: stable id,
   revision, checked, written so that a crash leaves the old file or the new one.
3. **GPX files as the store.** Readable everywhere, but leg settings and ids go into extensions that
   other tools drop when they save the file again.

What the active route is:

- **A reference to the saved route.** One copy; an edit changes at once what the boat steers to. A client
  allowed to change routes but not to activate one (ADR-0003) could then move the autopilot.
- **A copy of one revision.** An edit reaches the boat only when it is applied to the active route.

## Decision

- **The model is the table above.** SI units; a position is WGS84.
- **Files (option 2)** for waypoints, routes and saved tracks. They are user data, not configuration:
  they have their own folders, and the same file rules. Recorded files (ADR-0016) stay the record of the
  boat's own passage; a track of it is made from a recording, not stored twice unless the user saves it.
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
  tracks with their GPX export, from a recording's summary among them (#344).
- `docs/plan.md` "User data" changes with this record.
- A whole-library sync between devices has to be designed on files with revisions, or this record changes.
- Every GPX file a user exports names no more than they saved; nothing is exported by itself.

## Revisit when

Sync between devices or undo across routes is designed, or saved tracks grow too large to read as files.
