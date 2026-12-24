# SPEC-0105: A GPX track from a summary recording

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0033, ADR-0016, ADR-0031, ADR-0014, ADR-0023
- **Issues:** #344
- **Builds on:** SPEC-0095 (recordings), SPEC-0102 (compressed files), SPEC-0103 (GPX)

## User story

As a skipper or racer, I want the path my boat sailed as a GPX track, so that I can look at it in other
chart and logbook tools.

## The operation

In `engine-api`, a **read** operation (ADR-0003): the track of one recording, all of it or between two
times. It starts no connection and works while an engine records.

The `cli` client gets `track [--from TIME] [--to TIME] [--gap SECONDS] [RECORDING]`, after the optional
`--data-dir`. It writes GPX to its output. `RECORDING` is a recording id, `default` when absent. `TIME`
is UTC, as `2026-12-24` or `2026-12-24T17:00:00Z`; a date alone means the start of that day for
`--from` and its end for `--to`. Both ends are included.

## The track

- One `trk`, named after the recording and the time of its first point, with one `trkseg` for each
  stretch without a gap. A point is `trkpt` with `lat`, `lon` and `time`, as recorded.
- It is read from the `.csv` and `.csv.gz` files of the recording, in their order (SPEC-0095). Columns
  are found by the header of each file.
- **A gap starts a new segment** (ADR-0032), where any of these holds between two points:
  - a row between them has no position, because it was not live;
  - they are more than the gap apart in time. The gap is twice the `interval` of the recording's
    document (10 s when it says none), or `--gap`;
  - the second is earlier than the first (the clock was set back).

## Acceptance criteria

1. **Given** a summary recording of a position, **then** each row with a position is one point, in order,
   with its time, and the output is well-formed GPX 1.1.
2. **Given** a row without a position, a step longer than the gap, or a time that goes back, **then** a
   new segment starts there. Two files that follow on within the gap are one segment.
3. **Given** `--from` and `--to`, **then** only the points between them are written.
4. **Given** compressed and plain files, **then** both are read. **Given** both forms of one file (a
   compression that was cut short), **then** it is read once.
5. **Given** an engine that is writing the recording, **then** every complete line that is on the disk is
   read, and a line that is not complete is left out without a complaint.
6. **Given** a line that cannot be read, or a damaged file, **then** the rest is written as a complete
   GPX document, the file is named on the error output and the command ends with a failure.
7. **Given** a recording that does not exist, or no position in the chosen time, or files without the
   position columns, **then** nothing is written and the command says which and ends with a failure.
8. **Given** a season of files, **then** memory does not grow with the number of points.
9. **Given** any bytes as a recorded file, **then** nothing panics (fuzz target).
10. **Given** the command, **then** it changes no file in the data directory.
11. **Given** a wrong document of the recording and no `--gap`, **then** nothing is written and the command
    says what is wrong and that `--gap` gets past it.
12. **Given** a full recording with no summary files, **then** the command says that it is not a summary.
    **Given** summary files whose document is gone or is now full, **then** the gap is 20 s.
13. **Given** a file without the position columns among others, **then** its rows are rows without a
    position. A file that has no complete header yet says nothing.

## Design

No UI. Reading a summary's rows is pure and beside the code that writes them (`engine`, recording). The
GPX track writer is in `route::gpx`. No new dependency.

## Budgets

None of `goals/budgets.toml` applies.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A track is made when asked for and not stored** (ADR-0032). Saving tracks in the library is
   #408. Cost if wrong: nothing to undo.
2. **The gap comes from the recording's document.** The files do not say their interval. Alternatives:
   write it into each file, which puts a line in the CSV that spreadsheets would read as data; or guess
   it from the steps between rows, which fails for short files. Cost if wrong: after the interval of a
   recording is changed, older files are cut too often or too seldom until `--gap` is given.
3. **Twice the interval.** A row written a little late does not cut the track; one missing row does.
4. **Only summaries, position and time.** The default recording is a summary, so every boat has one.
   Full recordings and other values are #409. Cost if wrong: they are added later.
5. **One `trk` for one export.** Alternative: one for each day, which a logbook tool lists better but which
   splits an overnight passage. The user can choose the time with `--from` and `--to`.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4, 6, 8 | `engine::recording::track::tests` | unit (temporary directory), property |
| 1 | `route::gpx::tests` (track writer) | unit |
| 5 | `crates/engine/tests/track.rs` | integration |
| 3, 7, 10 | `crates/cli/tests/track.rs` | integration |
| 9 | `crates/engine/fuzz` (`summary_file`) | fuzz |

## Out of scope

- Saved tracks and importing GPX tracks: #408.
- Tracks from full recordings, and values besides position and time: #409.
- A track on a chart: it comes with a head.
