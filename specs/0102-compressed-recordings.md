# SPEC-0102: Compressed recording files

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0031, ADR-0016, ADR-0014, ADR-0023
- **Issues:** #343
- **Builds on:** SPEC-0095 (recordings), SPEC-0021 (log replay)

## User story

As a skipper or racer, I want closed recording files to take less room, so that my card keeps a longer
history, and I want to replay or open them as easily as before.

## The setting

A recording (SPEC-0095) gets one field:

| Field | Values | When absent |
| --- | --- | --- |
| `compress` | yes or no | yes for `detail = "full"`, no for `detail = "summary"` |

## What happens to a file

A file is **closed** when the recording will not write to it again: a new file has started, or the
engine has stopped or been killed. With `compress` on, each closed file of an enabled recording is
rewritten as gzip under `<name>.gz` and the plain file is removed. The file being written stays plain.
Files left plain (a stop, a kill, `compress` turned on later) are compressed when the engine next runs
that recording.

The compressed text goes to `<name>.gz.part`, is synced to the disk and renamed to `<name>.gz`, and
only then is the plain file deleted.

## Acceptance criteria

1. **Given** a recording document, **then** `compress` is read with the defaults above and the committed
   schema has it.
2. **Given** `compress` on, **when** a new file starts, **then** the closed one becomes `<name>.gz`, which
   decompresses to exactly the bytes that were written, and the plain file is gone. The open file is
   plain.
3. **Given** `compress` off, **then** nothing is compressed. `.gz` files made before stay.
4. **Given** plain closed files of an enabled recording when it starts, **then** they are compressed,
   oldest first.
5. **Given** a kill at any step, **when** the recording runs again, **then** each file is there once and
   whole: a `.gz.part` is removed, and where both `<name>` and `<name>.gz` exist the plain one is
   removed.
6. **Given** the limit, **then** `.gz` files count with their size on disk and are deleted oldest first
   like plain ones. A name ranks as it did before compression. A new file never takes a name whose
   `.gz` exists (also under criterion 13 of SPEC-0095).
7. **Given** a slow compression, **then** recording goes on and no line is lost or delayed because of it.
   A stop of the engine does not wait for it beyond what SPEC-0095 allows.
8. **Given** a disk that is full or fails during compression, **then** the plain file is kept, the
   `.gz.part` is removed, the crew is told once, and it is tried again when the next file closes. A file
   that cannot be compressed holds up no other, and a closed file that someone removed is forgotten.
9. **Given** a connection that replays a log that is gzip (known by its first two bytes, whatever its
   name), **then** the lines and their timing are those of the plain log, at every speed, with memory
   that does not grow with the file.
10. **Given** a gzip log that is cut short or damaged, **then** the lines read before the damage are
    delivered and the connection reports `ReadFailed`, as for any read error. Several gzip members in
    one file are read as one log.
11. **Given** any bytes as a log file, **then** nothing panics (fuzz target).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **gzip** (ADR-0031; read it for the options and measurements). Cost if wrong: files already written
   stay gzip, so the replay keeps a gzip reader beside the new one.
2. **Full recordings are compressed by default, summaries are not.** A full recording is large (86 to
   173 MB a day) and is read by tools; the replay reads it as it is. A summary is under 2 MB a day
   (estimated), 1 GB holds more than a year of it, and a skipper opens it in a spreadsheet, which
   does not open `.gz`. Alternative: compress everything by default. Cost if wrong: one default.
3. **Only closed files are compressed.** Alternative: write gzip from the start. That needs no second
   write, but the newest data would sit in a stream that other tools report as cut short, and each
   flush for the 5 s promise of SPEC-0095 makes the file larger. Trade-off: the card is written about a
   fifth more (the plain file, then the compressed one), and up to one segment stays plain. Cost if
   wrong: the writer changes; readers do not.
4. **The level is gzip 6, the usual default.** Level 1 is about four times faster and leaves files
   about twice as large; level 9 gains under 4%.
5. **One compression runs at a time, on its own thread.** At the default limit a file is at most 125 MB,
   a few seconds of one core at the measured speeds (a Pi 5 is estimated at half of them). At a limit of
   1 TB with segments of a day it is a day of data, under 200 MB at the rate above. While it runs, the
   recording can pass its limit by the size of one compressed file.

## Design

No UI. The writer in `engine::recording` hands closed files to the compressor; `transport::file` wraps
its reader in a gzip decoder when the file starts with the gzip bytes.

## Budgets

The store budgets of `goals/budgets.toml` apply unchanged while files are compressed.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine::recording::documents::tests` | unit |
| 2, 3, 4, 6, 8 | `engine::recording::writer::tests`, `engine::recording::compress::tests` | unit (temporary directory) |
| 5 | `engine::recording::compress::tests` (each state a kill can leave) | unit |
| 7 | `engine::recording::writer::tests` (a compressor that hangs) | unit |
| 9, 10 | `transport::file::tests`, `crates/engine/tests/recording.rs` | unit, replay |
| 11 | `crates/transport/fuzz` (`log_file`) | fuzz |

## Out of scope

- The native full recording, compressed while written: #122.
- Replay controls: #123.
