# SPEC-0167: Sensor values are kept with the track

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0016, ADR-0003, ADR-0029, ADR-0030, ADR-0014, ADR-0023
- **Issues:** #633
- **Builds on:** SPEC-0166 (the saved track), SPEC-0153 (the engine's date), SPEC-0156 (re-dating),
  SPEC-0095 (recordings)

## User story

As a skipper or racer, I want what my boat measured to be kept with where it went, including a sensor I add
later, so that I can look at it and take it to other tools without having chosen anything beforehand.

## What is kept

While the engine runs on live connections, at every `track.interval` it writes one **moment**: the engine's
date and each value of the own boat that is live and good, once for each source that has one. The received
cross-track error is among them, as `navigation.courseRhumbline.crossTrackError`.

- No list of paths is set in advance. A path or source that appears later is kept from then on.
- A value that is not fresh is not written, and nothing is repeated from an earlier moment.
- A moment with a track point has that point's time. Moments go on while there is no position. A point is
  added as soon as SPEC-0166 has it due, so when a position comes back inside an interval, that interval
  has two moments.
- A replayed log adds nothing. Neither does an engine with no date (SPEC-0153), or with no live value.
- Values of other vessels are not kept.

The moments are in `<data directory>/values.db`, a SQLite file apart from the library, with no backup copy.
It is written beside the input path, never on it.

| Setting | Says |
| --- | --- |
| `values.limit` | the most bytes of `values.db` and its log, 10 MB to 1 TB, 1 000 000 000 when absent; taken at the next start |

At the limit the oldest moments go first. Track points are never removed by it.

When the first satellite time of a run shows that the computer's clock was wrong (SPEC-0156), the moments
and the track points of that run get the right time, by the same rules as recorded files.

## Operations

In `engine-api`, all in the **read** group (ADR-0003). They work while an engine records, and on a data
directory with no engine.

| Operation | Gives |
| --- | --- |
| `values` | the values from one time to another (both included), of the given paths or all, oldest first: time, path, source and value in SI units. One call gives at most 10 000 and says where to go on; a moment is never cut in two |
| `export_deltas` | Signal K deltas, one JSON object a line, one line for each moment: `vessels.self`, the time, and one update for each `$source` |
| `export` | GPX as before (SPEC-0166), now also of a part of a track, from one time to another |
| `export_vtk` | Velocitek VTK of a track, all of it or from one time to another |

A track also says whether the boat made it. `export_deltas` takes a time range, or a track that the boat
made, which stands for the time from its first point to its last.

**VTK** is as [velocitek/vtk_protocol](https://github.com/velocitek/vtk_protocol) defines it: records of a
two-byte little-endian length and a protobuf message, written by our own code. Each track point that has a
time, and a speed and a course over ground at that moment, is a `Trackpoint`. Its orientation is written
only when heading (magnetic, or true with the variation of that moment), roll and pitch are all there. Timer,
button, hardware and declination records are not written.

`cli` gets `values`, `export --deltas` and `export --vtk`, and `export` takes `--from` and `--to`.

## What goes

- A recording (SPEC-0095) has `format = "candump"` or `"nmea0183"` only. `detail`, `interval` and `paths` are
  no longer fields, and no recording runs unless a document asks for one. `compress` is yes when absent.
- The CSV files, the `track` command and the operation that made GPX from them (SPEC-0105) are removed.
- SPEC-0095, SPEC-0105, SPEC-0156 and SPEC-0166 are changed to match in the implementation. No file or
  document of the old form is read (ADR-0030).

## Issues that built on the CSV track

| Issue | Becomes |
| --- | --- |
| #346 AIS targets and alarms in track recordings | reworded: keep them with the track in SQLite |
| #386 speed, course, depth in GPX | stays, reading from `values.db` |
| #409 GPX from full recordings | closed: the track is saved as it is made |
| #477 GNSS fix quality in GPX | stays; every live fix value is now kept, so its default-column question is gone |
| #605 sailed track from recordings, by area | closed: the sailed track is a saved track (SPEC-0163, #599) |

## Acceptance criteria

1. **Given** live values from several sources, **then** each `track.interval` adds one moment with each of
   them and its source, and no more, but for a position that comes back inside one.
2. **Given** a path or source that appears later, **then** it is in the moments from then on.
3. **Given** a stale value, one that its source withdrew, or another vessel's, **then** it is not written.
4. **Given** no position, **then** moments are still written; **given** a track point, **then** its moment has
   the same time.
5. **Given** a replayed log, or an engine with no date, **then** nothing is added.
6. **Given** a restart or a kill, **then** every moment that was written reads back.
7. **Given** the limit, **then** the oldest moments are deleted first, the files stay within it, and no
   track point is removed. **Given** a lower limit at the next start, **then** the files shrink to it.
8. **Given** a values file that cannot be read or written, or a full disk, **then** the engine says so once,
   leaves an unreadable file as it is, and goes on with the track and everything else.
9. **Given** a slow disk, **then** no input line is delayed or lost.
10. **Given** a wrong computer clock and a later satellite time, **then** the moments and track points of that
    run read back with the right time, once; those of earlier runs are unchanged.
11. **Given** `values` with a time range and paths, **then** exactly those come, in order, in parts of at most
    10 000 that together miss and repeat nothing.
12. **Given** `export_deltas`, **then** every line is one Signal K delta and holds every value and source of
    its moment.
13. **Given** `export_vtk`, **then** the records read back with the positions, times, speeds, courses and
    orientations that were written, and a point or orientation with a value missing is left out as above.
14. **Given** `export` of a track with a time range, **then** only its points in it are written.
15. **Given** a track added by `add_track`, **then** it says the boat did not make it, and it cannot be given
    to `export_deltas`.
16. **Given** a recording document with `detail`, `interval`, `paths` or `csv`, **then** it is reported as
    wrong; **given** no document, **then** nothing is recorded.
17. **Given** a season of moments, **then** an export's memory does not grow with the values kept.
18. **Given** any bytes as `values.db`, **then** nothing panics.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged with values kept. Measured on 2026-12-27 with a trial schema:
about 27 bytes a value, so 40 values every 30 s are about 3 MB a day and the default limit holds about ten
months. At an interval of 1 s it holds about ten days.

## Design

No UI.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Heel, pitch and other motion values are sampled like the rest.** ADR-0032 leaves out high-rate paths,
   and ADR-0016 names attitude as an example of one. No path is declared high-rate today, and one sample
   each interval is not a high-rate stream; it is the 10 to 20 Hz data that stays out. Alternative: leave
   out attitude by name. Then heel cannot be reviewed and VTK has no orientation. Cost if wrong: rows that
   age out.
2. **Values are kept by time, not tied to a track.** Deleting a track leaves its values, which age out at
   the limit. Alternative: delete them with it, which loses measurements when a track is removed only to
   tidy the list. Cost if wrong: positions stay on the boat after the track is deleted.
3. **Default limit 1 GB**, the same as a recording's. Alternative: no limit, which fills the card. Cost if
   wrong: one number.
4. **The limit is a setting.** The issue asks that a client can set it; changing settings through
   `engine-api` is #275, for all settings at once. Alternative: an operation for this one now. Cost if
   wrong: a small operation added later.
5. **VTK leaves a point out rather than write a zero.** The format reads a missing number as 0, so a point
   without speed or course would claim the boat was still. Cost if wrong: gaps for a boat with a position
   source that gives no speed.
6. **Nothing is recorded as files unless asked**, now that the track and values are always kept.
   Alternative: keep a full recording on by default, 86 to 173 MB a day on a busy NMEA 2000 bus.
7. **Re-dating covers the database**, so that dropping CSV does not lose what SPEC-0156 gave it.
8. **10 000 values in one call**, about 1 MB of answer and a few hours of a well-equipped boat at 30 s.
   Cost if wrong: one number.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `engine::values::tests`, `engine::track_log::tests`, `crates/engine/tests/values.rs` | unit, integration |
| 6, 7, 8 | `crates/database/tests/values.rs`, `engine::values::tests`, `crates/cli/tests/values.rs` | unit (temporary directory) |
| 9 | `engine::values::tests` (a disk that hangs) | unit |
| 10 | `crates/engine/tests/redate_values.rs` | integration |
| 11, 14, 15 | `crates/database/tests/values.rs`, `crates/cli/tests/values.rs`, `crates/engine/tests/values.rs` | unit, integration |
| 12 | `crates/engine/tests/values.rs` | integration |
| 17 | by construction: `database::values::ValuesStore::each` reads in parts | review |
| 13 | `route::vtk::tests` | unit, property |
| 16 | `engine::recording::documents::tests` | unit |
| 18 | `crates/database/fuzz` (`values_file`) | fuzz |

## Out of scope

- Thinning old tracks, and the values with them: #635.
- Speed, course and depth in GPX: #386. The quality of a fix is SPEC-0177.
- Changing settings through `engine-api`: #275.
- The full recording and its replay: #122, #123.
- Reading values back into the engine or a chart.
