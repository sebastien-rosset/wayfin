# SPEC-0156: Correcting what was recorded before the date was known

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0016, ADR-0035, ADR-0031, ADR-0014, ADR-0023
- **Issues:** #565
- **Builds on:** SPEC-0153 (the engine's date), SPEC-0095 (recordings), SPEC-0102 (compressed files)

## User story

As a skipper whose computer has no clock battery, I want what was recorded while the computer's clock
was wrong to carry the right time once the satellites have said it, so that my track and logs are right in
every tool.

## What happens

The engine takes the first satellite time of a run (SPEC-0153). Whatever this run had recorded with a
time that is more than 2 s from that time is corrected **in the files**: the lines and rows get the right
time and the files get the right names. So every reader is right: the GPX export, a replay, and other
programs that read `candump`, NMEA 0183 or CSV files.

| Form | What is corrected |
| --- | --- |
| `csv` | the `time` column |
| `candump` | the time of each line |
| `nmea0183` | the `c:` of the tag block that the recorder added |

A tag block that a device sent is never changed, and nothing but the time of a line is changed.

The correction is by how long ago each line was received, measured on the monotonic clock. A computer
clock that was set or stepped during the run is therefore followed: lines written after it was set right
are left as they are.

Recording does not wait for it. The files that are open are closed, later lines go to new files, and the
files are renamed at once. A name never goes before one that an earlier run left, so that the newest is
not deleted first at the limit (SPEC-0095, criterion 13). Their contents are rewritten one at a time beside the recorder, each in a new
file that replaces the old one in one step. A file is only ever its old or its new self.

## Acceptance criteria

1. **Given** a recording started with a wrong computer clock, **when** satellite time is accepted, **then**
   the lines and rows received before it read back with the right time, in `csv`, `candump` and `nmea0183`.
2. **Given** such a recording, **then** each corrected file is named by the right time of its first line,
   and no file is lost or made twice.
3. **Given** a computer clock within 2 s of satellite time, **then** no file is changed.
4. **Given** a computer clock that was set right during the run and before satellite time, **then** only
   the lines written before it was set are changed.
5. **Given** a sentence with a tag block of its own, **then** it is left byte for byte.
6. **Given** compressed files, **then** they are corrected and stay compressed.
7. **Given** files of an earlier run, **then** they are not changed.
8. **Given** a kill during the correction, **then** every file reads back, with the old or the new times,
   and nothing that was half written is left after the next start.
9. **Given** a file that cannot be rewritten (a full disk), **then** it keeps its lines, the crew is told,
   and recording and the other files go on.
10. **Given** a later satellite time, **then** nothing is corrected a second time.
11. **Given** any bytes as a recorded line, **then** nothing panics (fuzz targets).

## Design

The rewriting of a line is pure: `ingest::record` for the two line forms, `engine` for a CSV row. The
recorder keeps, for each file of this run, the offset between the times it wrote and the monotonic clock,
a new one only where that offset moves by more than 1 s. It keeps them until the first satellite time, so
they are a few bytes for each file. No dependency is added. No screen.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged: the input path does no more than pass one time on.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The files are rewritten.** Alternative: leave them and keep the offset beside them, for readers to
   apply (the clock anchor of ADR-0016). That never touches recorded data, but only this project's readers
   would be right: a `candump` or CSV file taken to another program would still say 1970. Recommendation:
   rewrite; only the recorder's own times change, and each file is replaced in one step. The full
   recording (#122) is append-only and keeps anchors instead. Cost if wrong: a fault in the rewriting can
   damage the first minutes of a run.
2. **Only the run that received satellite time is corrected.** A run that ended without one stays as it
   was written: nothing says by how much its clock was wrong. The same holds for a recording that was
   turned off before the time came. Alternative: keep the offsets on disk for a later run, which cannot
   use them without a clock that both runs share. Cost if wrong: those files keep their wrong times, as
   before.
3. **2 s**, as SPEC-0153 decides which clock is right. Alternative: correct any difference, which would
   rewrite the first seconds of nearly every run for nothing, satellite time being no better than that.
   Cost if wrong: one number.
4. **1 s** before a new offset is kept. Alternative: the exact offset of every line, which grows with the
   recording; satellite time as received is only good to about a second. Cost if wrong: one number.
5. **A computer that sleeps before the first satellite time** looks like one whose clock was set forward
   (the monotonic clock does not count the sleep), and the lines before the sleep are then late by the time
   it slept. Alternative: the boot-time clock, which Linux has and Rust's standard library does not give.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 5, 11 | `ingest::record::tests` | unit, property |
| 1 to 4, 6 to 10 | `engine::recording::writer::tests` | unit (temporary directory) |
| 1, 2 | `crates/engine/tests/redate.rs` | integration |
| 11 | `crates/ingest/fuzz` (`record`), `crates/engine/fuzz` (`track_file`) | fuzz |

## Out of scope

- The full recording and its clock anchors: #122.
- Setting the computer's clock: #564.
