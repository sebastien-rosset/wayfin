# SPEC-0087: NMEA 2000 logs in candump format

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0028
- **Issue:** #306
- **Builds on:** SPEC-0025 (gateway lines), SPEC-0065 (the engine reads gateways), SPEC-0067 (replay timing)

## User story

As a skipper or a developer with a `candump` recording of an NMEA 2000 bus, I want it read and replayed like a
gateway log, and I want frames written in the same form, so that recordings work with the standard Linux tools.

## Lines

`ingest::n2k::candump` (pure, never panics).

| Form | From | Example |
| --- | --- | --- |
| Log file | `candump -L`, `-l`, `canlogserver` | `(1676903040.575159) can0 15FD0817#010104857AFFFFFF` |
| Console | `candump`, with `-t a`, `-t A`, `-t z`, `-t d` or none | ` (000.019798)  can0  15FD0616   [8]  01 C1 70 FF FF FF FF FF` |
| Old console | early versions of `candump` | `<0x18eeff01> [8] 05 a0 be 1c 00 a0 a0 c0` |

The console forms may carry the `RX`/`TX` columns of `-x` and the quoted text of `-a`; the log form may end in
` R` or ` T`.

A line gives a **frame** (time if it has one, interface if it has one, direction, identifier, 0 to 8 bytes),
or **other**: a line that is not an NMEA 2000 frame but is no fault of the file.

## Acceptance criteria

1. **Given** a line of the log form, **then** its time, interface, identifier and data are read; hex in
   either case; no data bytes is a frame.
2. **Given** a line of a console form, with or without a time, **then** the same, with as many bytes as its
   `[n]` says.
3. **Given** `T` or `TX`, **then** the frame is marked transmitted.
4. **Given** a comment (`#`), an empty line, an `interface = ...` header, an 11-bit identifier, an identifier
   with a flag above 29 bits (error frames), a remote request or a CAN FD frame, **then** it is `Other`.
5. **Given** a line with the shape of a frame and a bad field (odd digits, more than 8 bytes, a count that
   does not match, a bad time), **then** it is invalid; a line with no such shape is not this format.
6. **Given** a `candump` connection, **then** its received frames are reassembled and give messages as Yacht
   Devices RAW lines do (SPEC-0025, criteria 10 to 13); transmitted frames are counted and not delivered;
   `Other` lines count as status lines.
7. **Given** a connection document with `format = "candump"`, **then** the engine reads it (SPEC-0065); a
   recording in the log form gives the same values in the store as the same frames as Yacht Devices lines.
8. **Given** a `candump` recording with times, **then** a replay keeps the differences of the times, by the
   rules of SPEC-0067: a step of more than 60 s is not waited for, a small step back is held and counted. Lines
   without a time follow by the default gap; an `Other` line with a time, such as an 11-bit frame, is
   placed by it.
9. **Given** records with the same time, interface and identifier and payloads A, B, B, **then** reading them
   gives A, B, B, and writing A, B, B gives three lines in that order.
10. **Given** a time, an interface name and a frame, **then** `write_line` gives one line of the log form,
    with seconds of at least ten digits, six decimals and an identifier of eight hex digits.
11. **Given** any frame and a time of at most eleven digits of seconds, **then** reading the written line gives the same frame, interface and time
    (to the microsecond). An interface name that is empty, longer than 15 bytes or holds white space is refused, and
    so is a later time.
12. **Given** any bytes, **then** reading never panics (the `candump`, `n2k_stream`, `receive_n2k` and
    `replay_log` fuzz targets).
13. **Given** the public recordings, **then** the recordings test reads their `candump` files with this reader.
14. **Given** a `candump` connection that names an `interface`, **then** only the frames of that interface
    are read; frames of another, and of a line that names none, count as status lines. Two buses that have a
    device at the same address are read as one network without it, and each by itself with a connection of
    its own. `interface` is refused for any other format.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A frame marked transmitted is not delivered,** as for a gateway (SPEC-0025, Decision 2). Alternative:
   deliver it. Trade-off: only `candump -x` marks direction. A frame this computer sent would come back as if
   a device had sent it; against that, a recording made on the computer that also sends replays without its own
   frames. Cost if wrong: one match arm.
2. **All interfaces in a log are one network unless the connection names one** (criterion 14). Alternative:
   keep each interface as its own network in one connection, which needs a name for each in every source.
   Trade-off: most logs have one; a log of two buses is read with two connections to the same file. Cost if
   wrong: the field goes and sources are named by interface.
3. **A `-t d` recording is replayed too fast.** Its times are steps between lines and look exactly like the
   times since the start of `-t z`, which is what they are read as: a step of 0.25 s followed by one of 0.01 s
   is a small step back and is held. Alternative: guess from the first lines. Recommendation: do not guess;
   `-l` and `-L` are the recording forms. Cost if wrong: an option on the connection.
4. **Times are read by the gateway rule, not as absolute.** A computer on a boat often has no clock battery,
   so its log can start in 1970 and jump to today; waiting for the jump would stall the replay. Cost: a real
   pause longer than 60 s is skipped.
5. **Writing covers frames, and nothing records yet.** The store receives messages, and the Actisense and
   iKonvert gateways never give frames; recording needs messages split into fast packets, a setting and a
   file policy (#318). Cost if wrong: none to this code.

## Design

No UI. A connection's `format` gains `candump`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5, 9 to 11 | `ingest::n2k::candump::tests` | unit, property |
| 6, 9 | `ingest::n2k::stream::tests` | unit |
| 7 | `engine::inputs::documents::tests`, `crates/engine/tests/binary.rs` | table, integration |
| 8 | `ingest::stream::replay::tests` | unit |
| 12 | `crates/ingest/fuzz` | fuzz |
| 13 | `crates/ingest/tests/n2k_recordings.rs` | integration |

## Out of scope

- A live SocketCAN socket: #82.
- Recording what is received to a file: #318.
- Choosing the interface of a log with two buses: #319.
- The canboat "plain" and analysed forms, and other tools' captures: #308, #82.

## Sources

The log, console and old console forms are taken from the recordings made with `candump` in
`third-party-data/nmea2000/` (their headers give the command), and the options from the `candump` manual
page. No source of `can-utils` was read. **Resting on no recording:** the `-x` columns, the `-a` text, the
` R` and ` T` endings, remote requests and CAN FD lines; the manual page does not show their layout.
