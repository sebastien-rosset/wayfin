# SPEC-0116: Replaying Actisense binary logs

- **Charter job:** review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023
- **Issue:** part of #82
- **Builds on:** SPEC-0107 (the binary frames), SPEC-0067 (replay timing), SPEC-0102 (compressed logs)

## User story

As a skipper or a developer with a file of an Actisense gateway's binary output, or an `.ebl` log of its
logger or its PC software, I want it replayed like any other log, so that what was recorded can be looked at
without converting it first.

## Behaviour

A `log` connection takes the format `actisense-binary`, plain or gzip. The file holds frames as SPEC-0107
reads them, records of the `.ebl` form, or both mixed:

`ESC SOH <record> ESC LF`

with `ESC` = `0x1B`, `SOH` = `0x01`, `LF` = `0x0A`, a `0x1B` in a record sent twice. A record whose first byte
is `0x07` holds a binary frame without marks and without checksum, and is read as that frame. Other records
(the time of day, the logger's version) give nothing. Records are read from files only; a live connection is
framed as before.

Each frame is replayed at the time it carries: milliseconds since the gateway started (`0x93`, `0xD0`, 4
bytes) or their low 16 bits (`0x95`). The rules of SPEC-0067 apply to them: a clock that wraps goes on, a
small step back is held, and a step of more than 60 s is not waited for. A frame without a time follows the
one before at once. A YDNU-02 recording in canboat is made of these frames, so it replays too.

## Acceptance criteria

1. **Given** `kind = "log"` with `format = "actisense-binary"`, **then** the connection document parses.
2. **Given** `.ebl` records, **then** each `0x07` record gives its frame with the doubled `ESC` undone,
   however the bytes are cut into chunks; other records give nothing; frames between records are read; a
   record that never ends or is too long is dropped and the next one is read.
3. **Given** a live connection, **then** `.ebl` marks are noise, as before.
4. **Given** a binary log, **then** a replay gives the bytes of the file unchanged, and each frame is held
   until it is due by the differences of the frames' times.
5. **Given** a `0x95` log whose 16 bit time wraps, **then** the offsets go on rising.
6. **Given** a frame without a time, **then** it is not waited for.
7. **Given** any bytes, **then** placing and framing never panic and hold a bounded amount (fuzz targets
   `replay_log`, `stream_frame`, `n2k_stream`).
8. **Given** the public `.ebl` and `.dle` recordings, **then** they give messages.

## Design

`Framing::ActisenseLog` is the binary framing with `.ebl` records. `ingest::stream::replay::BinaryLog` cuts
a file's bytes after each frame and says the time of the frame (pure). `transport`'s log file takes that
form. No new dependency.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The `.ebl` time of day records are not used.** They give the date of a recording, and a replay needs
   only the steps between frames, which every frame has. Alternative: place frames by them, which would keep
   pauses longer than 60 s. Cost: such a pause is skipped, as in any gateway log (SPEC-0067, Decision 1).
2. **A frame without a time is not waited for.** Alternative: the 100 ms of a text line without a time. The
   frames without one are the gateway's reports and what was sent, between frames that have one, so a gap
   would slow the replay down. Cost if wrong: one line.
3. **The format is named, not detected from the file,** as for every gateway (SPEC-0065, Decision 1).

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `engine::inputs::documents::tests`, `crates/cli/tests/binary.rs` | table, integration |
| 2, 3 | `ingest::stream::frame::tests` | unit |
| 4, 5, 6 | `ingest::stream::replay::tests`, `transport::file::tests` | unit, integration |
| 7 | `crates/ingest/fuzz` | fuzz |
| 8 | `crates/ingest/tests/n2k_actisense.rs` | integration |

## Out of scope

- The date in an `.ebl` log, seeking and speed: #122.
- Recording in these forms; recording is SPEC-0095.

## Sources

- go-nmea-client (Apache-2.0), `actisense/eblreader.go`: the record marks and the `0x07 0x95` record.
- The `.ebl` and `.dle` recordings in `third-party-data/nmea2000` (canboat and go-nmea-client, both
  Apache-2.0): frames between time records, the milliseconds in them, and the checksums.
- **Resting on one source:** the `0x07` record, seen in a 1 kB file and a one-record sample.
