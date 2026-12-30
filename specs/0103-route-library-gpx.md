# SPEC-0103: Route and waypoint library, with GPX import and export

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0033, ADR-0003, ADR-0014, ADR-0023, ADR-0030
- **Issues:** #391, #396, #397, #408
- **Builds on:** SPEC-0086 (engine-api and the `cli` client)

## User story

As a skipper, I want to keep my waypoints and routes, bring in the ones I have from other tools and save
them as GPX, so that my plans are not locked in one place.

## What is kept

SI units, WGS84. An id is 32 random hexadecimal digits, never changes and names one thing, waypoint or route. A name is not
blank, and names and notes hold only characters that XML allows.

| Thing | Fields |
| --- | --- |
| Waypoint | id, revision, name (1 to 200 characters), position, note (to 10 000) |
| Route | id, revision, name, note, the id of its routing profile (may be absent), 1 to 10 000 points in order |
| Route point | position, name (may be empty), waypoint id (may be absent); the leg that ends here: `rhumb` (when not said) or `great-circle`, arrival radius (m, may be absent), cross-track limit (m, may be absent) |

The first point has no leg. A route point has its own position and name, also when it came from a
waypoint.

**Kept for other tools.** The engine does nothing with these; a client reads and sets them, and they
come back in an export. A waypoint and a route point have: elevation (m), time, symbol, type (both to
200 characters), comment and links; a route point also a note. A route has type, comment and links.
A comment and a route point's note are up to 10 000 characters. There are at most 16 links, each an
address (not blank, to 2 000 characters), a text and a media type (both to 200, may be empty).

## Operations

A **library** handle, which `engine` opens on a data directory without starting a connection. It
works while an engine runs on the same directory. `engine-api` defines what it does, as one trait
for each group, so that a policy can grant reading without changing (#317).

| Operation | Group (ADR-0003) |
| --- | --- |
| list waypoints; list routes (id, name, revision, points, length); get one | read |
| export the chosen things, or all, as GPX | read |
| save a new one; replace one, naming the revision it replaces; delete one; import GPX | change |

Replacing a waypoint says whether the route points that came from it move with it or stay.

The `cli` client gets `waypoints`, `routes`, `import FILE`, `export [ID...]` (GPX to its output; all
when no id is given) and `delete ID`, each after the optional `--data-dir`. Names from a file are printed
on one line, without control characters.

## GPX

| GPX 1.1 | Here |
| --- | --- |
| `wpt` with `lat`, `lon`, `name`, `desc` (else `cmt`) | waypoint: position, name, note |
| `rte` with `name`, `desc` | route: name, note |
| `trk` with `name`, its `trkseg`, each `trkpt` with `lat`, `lon`, `time` | track (SPEC-0166): name, segments, points |
| `rtept` with `lat`, `lon`, `name`, `desc` | route point: position, name, its note |
| `ele`, `time`, `sym`, `type`, `cmt`, `link` | the fields kept for other tools; a `url` and `urlname` of 1.0 are a link |
| `extensions`, namespace `urn:x-marine:gpx:1` | the ids, the link of a point to its waypoint, the leg settings, the profile of a route |

Another tool may drop the extensions; what is lost then is the ids, the waypoint links and the leg
settings. A kept field that is over its limit or cannot be read (an elevation that is no number, a
time that is no date and time) is left out and counted as not kept; the rest of the thing is taken.
A time is read with any fraction of a second and any offset, and written in UTC to the millisecond.
Not kept, and counted: `src`, `number`, `magvar`, `geoidheight`, the fix fields of a waypoint, and
the elements of other tools inside `extensions`. A file written has positions as they are kept, not rounded, longitudes from
-180 up to 180, and `creator="engine"`.

## Acceptance criteria

1. **Given** a saved waypoint or route, **when** the library is opened again, **then** every field is as
   saved.
2. **Given** a value outside the table above, or a position that is not within ±90 and ±180 degrees,
   **then** saving is refused and says which field.
3. **Given** a replace that names another revision than the saved one, **then** it is refused and nothing
   changes.
4. **Given** a waypoint that route points came from, **when** it is replaced, **then** those points and
   their routes' revisions change only if asked to, all in one change. **When** it is deleted, **then**
   they keep their position and name and lose the link.
5. **Given** a kill at any moment, **then** every change that was answered is there, and none is there in
   part.
6. **Given** routes and waypoints, **when** they are exported and the file is imported into an empty
   library, **then** every field above is the same, ids included. **Given** a choice that would make a file that
   cannot be imported (over 100 MB, or 100 000 waypoints and route points), **then** the export is refused and says to choose
   fewer.
7. **Given** a GPX file from another tool (version 1.0 or 1.1, any namespace prefix), **then** its
   waypoints, routes and tracks are imported, and the report counts what was added, what was there
   already, and what was not kept.
8. **Given** an item with the id of a saved one and the same content, or without an id and the same
   fields as a saved one, **then** it is not added again. **Given** the same id and other content,
   **then** it is added with a new id and reported, unless one with the same fields is saved already;
   the saved one does not change. A route whose points lead to such a new waypoint has other content too.
9. **Given** a waypoint without a usable position, **then** it is skipped and reported. **Given** a route
   with such a point, or with no point, or a field outside the table above, **then** the whole route is skipped and reported; a leg setting that cannot be read counts as such
   a field. A missing name
   of a waypoint or route becomes `Waypoint N` or `Route N`.
10. **Given** a file that is not well-formed XML or not UTF-8, has a document type definition, is larger
    than 100 MB, holds more than 100 000 points, a tag over 64 KiB or elements more than 64 deep, **then** nothing of it is imported and the reason is given.
11. **Given** any bytes as a GPX file, **then** nothing panics (fuzz target).
12. **Given** a database that cannot be read, or of another schema version, **then** every operation of
    the library says so, the file is left as it is, and the rest of the engine runs.
13. **Given** a library that changed since its last copy, **when** it is opened and passes its check, and
    when an engine starts and once a day while it runs, **then** `library.backup.db` is replaced by a whole copy; a library
    that fails its check replaces no copy. **Given** a copy and a library file that is missing or empty,
    **then** no empty library is made. To go back to the copy, it is renamed to `library.db`, and
    `library.db-wal` and `library.db-shm` are removed.
14. **Given** the `cli` commands, **then** import, the two lists, export and delete do what the
    operations do, and a failure ends the command with a failure.
15. **Given** a file with the fields kept for other tools on waypoints, routes and route points,
    **when** it is imported, saved, exported and imported into an empty library, **then** they are the
    same, also after the library is opened again and on an active course.
16. **Given** such a field that is over its limit or cannot be read, **then** the thing is imported
    without it and it is counted as not kept; **given** it in a save, **then** the save is refused and
    says which field.
17. **Given** two waypoints or routes of a file that differ only in such a field, **then** both are
    added.
18. **Given** a file with tracks, **when** it is imported, **then** each becomes a saved track, not the
    current one, with its name (else `Track N`), segments, positions and times. A file a library
    wrote gives the same ids and points. A point with no usable position is left out and ends its
    segment, and is reported; a time that cannot be read leaves the point without one and is counted;
    a track with no point is reported and not added.
19. **Given** a track that is saved already (the same id and content, or without an id the same name
    and points), **then** it is not added again; **given** the same id and other content, **then** it is
    added with a new id and reported.
20. **Given** a track of more points than a file may hold waypoints and route points, **then** it is
    imported; **given** an export with tracks over 100 MB, **then** it is refused. **Given** a file of
    more than 1,000 tracks, **then** nothing of it is imported.
21. **Given** a route, **when** it names a routing profile (SPEC-0194), another or none, **then** that
    is saved, read back, and kept by an export and an import. **Given** a name that is not the id of a
    profile, **then** saving is refused. **Given** the id of a profile that is not there or cannot be
    used, **then** the route is saved and read as usual, and a check asked for that profile says why
    it cannot be used (SPEC-0194, criterion 9).

## A route's profile

A saved route can name the routing profile it was planned for (ADR-0032). The library keeps the id
and does not look for the profile: profiles are files the user can add, change and remove beside it.
A client passes the id to a check or a routing problem. A checked simplification with no profile of
its own uses the route's (SPEC-0175).

## Tracks in a file

Track points do not count against the 100 000 points of a file: a track passes that within weeks.
The 100 MB of a file bounds them, and a track has at most 5 000 000 (SPEC-0166). The waypoints and
routes are added in one change; each track is then added whole, a part at a time (SPEC-0163), so the
boat's own track goes on being written. A failure or a kill can leave some tracks added; importing the
file again adds only the rest. What a file says of each fix (elevation, satellites and the like) is
not kept: values along a track are those the boat recorded (SPEC-0167).

## Storage

`<data directory>/library.db`: SQLite in WAL mode with `synchronous=FULL` and foreign keys on. The schema
version is `PRAGMA user_version`. Tables `waypoint`, `route` and `route_point`; a change is one
transaction.

## Design

No UI. The types that a client reads and changes are in `engine-api`; their checks, what is computed
from them and the GPX reader and writer are in `route` (pure, ADR-0014). The database
is in a new crate, `database`, which only `engine` may use (`check-deps.py` enforces it). It holds what
any SQLite store of the engine needs (open, settings, schema version, check, backup), and the library's
tables in a module of their own. Each later store has its own file, so damage to one does not reach the
others. `rusqlite` (bundled) is its dependency; `route` gets `quick-xml`.

## Budgets

None of `goals/budgets.toml` applies.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A route point keeps its own position.** Moving a waypoint moves route points only when the caller
   says so. Alternative: a live link, where a route that was checked changes without being looked at.
   Cost if wrong: one rule, and points that differ from their waypoint have to be settled.
2. **Import never overwrites (criterion 8).** Alternative: the file replaces the item with its id, which
   keeps a round trip through another tool tidy but lets an old file undo newer work. Cost if wrong: an
   option on import.
3. **The leg is a rhumb line when not said.** It is a constant course, what a helm steers, and on coastal
   legs differs little from the great circle. Cost if wrong: one default.
4. **The extension namespace is `urn:x-marine:gpx:1`.** The project's name stays out of files. Files
   written keep it, so changing it later means reading both.
5. **No migration before pre-release (ADR-0030).** A new schema version makes an old library unreadable
   to the engine: export before updating. Alternative: migrate from the start, against that record.
   Cost if wrong: routes a tester has to import again.
6a. **The standard GPX fields are kept; other tools' extensions are not.** The extensions are XML of
   any shape and size that the engine would have to hold and write back without understanding.
   Alternative: keep each as text, with a size limit. Cost if wrong: colours and display hints of
   other tools are lost on a round trip.
6b. **Tracks are added one at a time**, after the waypoints and routes, not in one change with them:
   one change of a million points would stop the boat's track being written. Alternative: one change.
   Cost if wrong: a failed import leaves some tracks, which importing again completes. At most 1,000
   tracks in a file, since each is a change of its own; a season's log has fewer.
6. **The limits** (names 200, notes 10 000, 10 000 points a route, files 100 MB and 100 000 points) are
   far above any passage and keep a hostile file from filling the card.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5, 12, 13 | `crates/database/tests/library.rs`, `crates/engine/tests/library.rs` | integration (temporary directory) |
| 6 to 10 | `route::gpx::tests`, `crates/database/tests/import.rs` | unit, property |
| 11 | `crates/route/fuzz` (`gpx`) | fuzz |
| 14 | `crates/cli/tests/library.rs` | integration |
| 13, the daily copy | `engine::copies::tests` | unit |

## Out of scope

- The active route and *go to*: #392. Routes received from devices: #257.
- IEC 61174 RTZ: #395.
- Undo and sync: #398. The library over the network and what a remote client may do: #311, #317.
- Route check against the chart and a route editor on screen: they come with charts and a head.
