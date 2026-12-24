# SPEC-0103: A summary recording as a GPX track

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0016, ADR-0014, ADR-0023
- **Issues:** #344
- **Builds on:** SPEC-0095 (recordings and their CSV)

## User story

As a skipper or racer, I want the summary of a passage as a GPX track, so that I can open it in a chart or
logbook tool, and see where the track is not known instead of a straight line across it.

## The command

```
engine gpx FILE... > passage.gpx
```

The files are CSV files of a summary recording, for example `recorded/default/20260614T*.csv`, also a copy
of them on another computer. The command reads them, writes one GPX 1.1 document to its output and ends.
It starts no connection and reads no settings. Its reports go to the error output.

The document has one track. Each point has the latitude, longitude and time of one row. A **track
segment** ends where the position is not known, and the next point starts a new one.

The **step** of a file is the median time between its consecutive rows. A file with fewer than three rows
has the step of the file before it, or 10 s when it is the first.

## Acceptance criteria

1. **Given** the files of a summary with a live position at each interval, **then** the output is a GPX 1.1
   document with one track of one segment, with one point for each row, its latitude, longitude and UTC
   time as written in the CSV. The columns are found by their names in the header.
2. **Given** a row with an empty latitude or longitude, **then** it gives no point and the segment ends.
3. **Given** two rows further apart than twice the step of the later row's file, **then** the segment ends
   between them. Rows of two files in a row that are no further apart are in one segment.
4. **Given** a row whose time is earlier than the row before it, **then** the segment ends between them.
5. **Given** files in any order, **then** they are read in the order in which the recording made them (the
   time in the name, then the number after it). A file with another name is read after them, in the order
   given.
6. **Given** a last line with no line end, or a line with another number of cells than the header, a time
   that cannot be read, or a position that is not a number within ±90 and ±180 degrees, **then** it gives no
   point, the segment ends, and the number of such lines of each file is reported.
7. **Given** a file that cannot be read, or whose first line has no `time` or position columns, **then** it
   is reported by name, the segment ends, the other files are written, and the command ends with a
   failure.
8. **Given** no file, or files with no point, **then** nothing is written to the output, the reason is
   reported and the command ends with a failure.
9. **Given** any bytes as a file, **then** nothing panics and the output, if any, is well-formed XML (fuzz
   target).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A command that converts the CSV files.** It is the only thing given on the command line besides the
   data directory. ADR-0029 keeps configuration off the command line, and this configures nothing.
   Alternative: `format = "gpx"` for a summary recording, written while it records. A GPX file is one XML
   document, so a file cut by a kill or a power loss is not valid until something repairs it, and the
   summary would have to be recorded twice to keep the CSV. Cost if wrong: the command stays useful, and a
   format is added.
2. **A gap is more than twice the file's usual step.** The CSV does not say the interval, and a copy on
   another computer has no recording document. Twice allows one late row. A position lost for under one
   interval can go unseen, as it can in the CSV itself. Alternative: the interval of the recording
   document, which is wrong for files made before it was changed. Cost if wrong: one number; no file
   changes.
3. **Position and time only.** GPX 1.1 has no element for speed, course or depth. Extensions that other
   tools read are a choice of their own (#386). Cost if wrong: elements are added.
4. **The files are named, not a time range.** Segments are an hour by default and their names are their
   start times, so a shell pattern picks a day. Alternative: `--from` and `--to`. Cost if wrong: two
   arguments are added.

## Design

No UI. The conversion is a function of the CSV text in `engine::recording`, pure; `main.rs` reads the files.
The writer of the XML is our own: it writes numbers, times and fixed names, so it needs no dependency.

## Budgets

None of `goals/budgets.toml` applies: the command does not run beside the engine's work. It holds one file
at a time in memory.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3, 4, 6 | `engine::recording::gpx::tests` | unit |
| 1 | `engine::recording::gpx::tests` (the rows that `summary::row` writes) | unit, property |
| 5, 7, 8 | `crates/engine/tests/gpx.rs` | integration (runs the binary) |
| 9 | `crates/engine/fuzz` (`summary_gpx`) | fuzz |

## Out of scope

- Other values than position and time: #386.
- Asking for the export through `engine-api` or a head: #387.
- Compressed summaries (`.csv.gz`, only with `compress = true`, SPEC-0102): unpack them first; reading
  them here is #388.
