# SPEC-0166: The track is saved as it is made

- **Charter job:** Navigate, Review
- **Owner:** product owner
- **Decision records:** ADR-0032 (as changed by PR 632), ADR-0029, ADR-0003, ADR-0030
- **Issues:** #408
- **Builds on:** SPEC-0103 (route library), SPEC-0153 (date and time), SPEC-0163 (saved tracks by area)

## User story

As a sailor, I want where my boat has been to be saved while I sail and to be there with my routes and
waypoints, so that I can look at it at any time, after a restart too.

## A track

A track is in the library (`library.db`) like a route: an id, a revision, a name (1 to 200 characters) and
segments of points in order. A point is a position and a time (UTC, absent when the engine has no date).
Nothing is drawn across a gap: a gap starts a new segment.

At most one track is the **current track**, the one the boat is adding to.

## Recording

While the engine runs on live connections, it adds the boat's position to the current track, one point
every `track.interval`.

| Setting | Says |
| --- | --- |
| `track.interval` | seconds between points, 1 to 3600, 30 when absent; taken at the next start |

- The first point makes a current track, named `Track` with the date when the date is known.
- A position that is not fresh adds nothing. The next point after a time without one, or after a restart,
  starts a new segment.
- Replayed logs add nothing.
- Points are written to the disk as they are added.

## The operations

In `engine-api`, beside those for waypoints and routes (ADR-0003):

| Operation | Group | Does |
| --- | --- | --- |
| `tracks` | read | lists tracks: id, revision, name, number of points, first and last time, whether current |
| `track` | read | one track with its segments |
| `export` | read | GPX now takes a track by its id: `trk` with a `trkseg` for each segment, and on each point what is kept of its fix (SPEC-0179). With no id it is waypoints and routes, as before |
| `add_track` | change | saves a whole track |
| `rename_track` | change | gives a track another name |
| `delete` | change | deletes a track too |
| `finish_track` | change | the current track stops being current; the next point starts a new one |

`cli` gets `tracks` (the list); `export` and `delete` take a track's id.

## Acceptance criteria

1. **Given** a live position, **then** the current track gets a point every `track.interval`, and no more.
2. **Given** no setting, **then** the interval is 30 s.
3. **Given** a position that stops being fresh and comes back, or an engine that is started again, **then**
   the next point starts a new segment of the same current track.
4. **Given** a replayed log, **then** nothing is added.
5. **Given** a restart, **then** every point that was added is there.
6. **Given** `finish_track`, **then** the next point is the first of a new track.
7. **Given** the current track is deleted, **then** the next point is the first of a new track.
8. **Given** tracks, **when** they are exported by id, **then** the GPX has each segment and each point, with its
   time where it has one.
9. **Given** a track that is added, renamed or deleted, **then** `tracks` says so; a rename with an old
   revision is refused; a name that is empty or too long is refused.
10. **Given** a library that cannot be written, **then** the engine says so once and goes on.

## Out of scope

- Thinning old tracks, and reading a track by area with less detail (SPEC-0163, #599).
- Importing GPX tracks: SPEC-0103, criteria 18 to 20.
- Tracks of other vessels. Other values over time are SPEC-0167.
- A screen.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One current track until it is finished.** It goes on across restarts. Alternative: a new track each
   day or each start, which cuts an overnight passage. Cost if wrong: tracks have to be split or joined.
2. **An export of everything has no tracks**, which are asked for by id: a track passes the 100 000 points of an
   importable file within weeks. Alternative: put them all in one file that may not import.
3. **A point by time only**, also at anchor: 2 880 a day, about a million a year (45 MB, as measured for
   SPEC-0163). Alternative: skip points while the boat does not move. Cost if wrong: thinning removes them.
4. **Only the boat's own track.** Alternative: other vessels too, which grows with the traffic.
5. **The track recording is gone** (SPEC-0167): the track and the values along it are kept in SQLite.
