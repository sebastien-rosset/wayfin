# SPEC-0095: Voyage recording in a chosen format

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0016, ADR-0029, ADR-0028, ADR-0014, ADR-0023
- **Issues:** #318, part of #122
- **Builds on:** SPEC-0077 (documents), SPEC-0087 (candump), SPEC-0014 (tag blocks)

## User story

As a skipper or racer, I want to choose what my boat records and in which format, so that I can keep
everything for a debrief or a fault. The track and the values along it are kept apart from recordings
(SPEC-0166, SPEC-0167).

## A recording document

A new document type of the one configuration system (ADR-0029): `<data directory>/recordings/<id>.toml`.
Its fields are declared by the crate that uses them and collected in the registry, which generates
`docs/recording.schema.json`. It follows the rules connections have (SPEC-0077): the same ids, limits on
files, applying while the engine runs and reporting of wrong documents. A wrong file leaves a running
recording as last applied. Nothing is set on the command line.

```toml
schema = 1
name = "Season log"
format = "candump"          # candump | nmea0183
connections = ["masthead"]  # all when absent
segment = 3600              # seconds in one file
limit = 2_000_000_000       # bytes for this recording; the oldest file goes first
```

**Nothing is recorded** unless a document asks for it.

| Field | Values | When absent |
| --- | --- | --- |
| `name` | 1 to 64 characters | the id |
| `format` | as above | refused |
| `enabled` | yes or no | yes |
| `connections` | connection ids | all |
| `segment` | 60 to 86400 s | 3600 |
| `limit` | 10 MB to 1 TB, in bytes | 1 000 000 000 |

Recorded files are not configuration and are kept apart from it: `<data directory>/recorded/<id>/<UTC start>.<log|nmea>`.

## Acceptance criteria

1. **Given** each valid document, **then** it is read; a wrong value, an unknown field or a connection that does not exist is reported with the
   file and the field. **Given** the app's registry, **then** the committed schema is what it generates.
2. **Given** `candump`, **then** every NMEA 2000 frame of the chosen connections is written as
   `write_line` gives it, with the connection's id as interface name; other input is not written. A name
   longer than 15 bytes keeps its first 8 and last 6 around `~`, so that the places of a server stay
   apart. A frame marked transmitted is written with ` T`.
3. **Given** a gateway that gives whole messages (Actisense text or binary, iKonvert), **then** each is split into fast-packet
   frames, and reading the file back gives the same messages.
4. **Given** `nmea0183`, **then** every received line of the chosen connections is written byte for byte after
   a tag block with the receive time (`c:`) and the connection (`s:`), bad checksums included. A line that
   already has a tag block keeps it and gets no second one. Nothing of a gateway
   connection is written in this form, so a binary input never reaches a text file.
5. **Given** a recording made from a Yacht Devices connection and one from an Actisense connection, **when**
   each is replayed, **then** the store has the same values (#318).
6. Removed: the CSV track recording (SPEC-0167).
7. **Given** several recordings, **then** each is written by its own rules.
8. **Given** the segment time, or a file of an eighth of the limit, **then** a new file starts; **given**
   the limit, **then** the oldest file of that
   recording is deleted first. Files the recording did not make are never deleted.
9. **Given** a slow or full disk, **then** no input line is delayed or lost to the store; what is not recorded is
   counted and the crew is told once; recording resumes when the disk allows.
10. **Given** a kill at any moment, **then** every complete line already flushed reads back, and at most 5 s is lost.
11. **Given** any bytes as input or document, **then** nothing panics (fuzz targets).
12. **Given** no document, **then** nothing is recorded.
13. **Given** a clock that is earlier than the newest file of a recording (a computer with no clock battery),
    **then** a new file is named with that newest time and the next number, so it counts as newer and the
    older files are deleted first.
14. **Given** `nmea0183` and a connection with several senders (SPEC-0115), **then** the tag block of each line
    also holds the sender's address (`a:`), and **when** the recording is replayed as a log, **then** the
    senders are read apart as they were live. A live connection does not take a sender from a tag block.
    A line that came with a tag block of its own keeps it, with `a:` added and the checksum made again;
    a block that is not sound, names an address already or would pass 160 characters stays as it is.
    In a `candump` recording the frames of the first sender of a connection have its id as interface
    name, and those of each further IPv4 sender have its address, which a replayed log reads as the
    sender. An IPv6 address does not fit an interface name; NMEA 2000 gateways send by IPv4 broadcast.

## Decisions

Ordered by cost of changing later.

1. to 3. Removed with the track recording (SPEC-0167). Loss after a kill is at most 5 s, which keeps card
   writes rare.
4. **No compression yet.** It needs a dependency and its own ADR. Text logs usually shrink several times.
5. **Files are ordered by the time in their names, which never goes back.** When the clock is earlier than the
   newest file, the new file takes that file's time and the next number (criterion 13). Alternative: a sequence
   number in every name, which makes names harder to read. Trade-off: after a restart with no clock the name
   says when the last good clock was, not when the file was made; the data inside has the clock's time. A clock
   once set far in the future keeps the names there until the files are gone. Cost if wrong: a misleading name.
6. **The other numbers.** 4096 lines may wait for the disk, a few seconds of a busy bus and under 2 MB. An
   end waits 2 s for the disk. A file is at most an eighth of the limit, so deleting the oldest keeps
   seven eighths.

## Design

No UI.

## Budgets

The store budgets of `goals/budgets.toml` apply unchanged with recording on. Recording size budgets are a
maintainer's to add (ADR-0016).

## Tests

The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `config::document::tests`, `engine::recording::documents::tests` | unit |
| 2, 4 | `ingest::record::tests` | unit, property |
| 3 | `ingest::record::tests` (split and read back) | property |
| 5, 12 | `crates/cli/tests/recording.rs` | replay, integration |
| 7, 8, 9, 10, 12 | `engine::recording::writer::tests` | unit (temporary directory), integration |
| 11 | `crates/engine/fuzz` (`recording_file`), `crates/ingest/fuzz` (`record`) | fuzz |

## Out of scope

- The native full recording with connection events, clock anchor and user inputs: #122.
- Replay controls: #123.
- Compression: #343.
- Signal K input and formats: #345.
- Changing recordings through `engine-api`: #275.
