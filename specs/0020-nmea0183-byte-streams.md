# SPEC-0020: NMEA 0183 byte streams: line framing, baud-rate detection, reconnection and replay

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0016, ADR-0023, ADR-0025, ADR-0026

## User story

As the engine reading a boat's NMEA 0183 ports, I want bytes from a serial port, a socket or a recorded
log turned into whole lines, a serial port's speed found without the user knowing it, a lost connection
retried sensibly, and a recording played back at any speed with its bad input intact, so that a noisy
or misconfigured port costs a few lines and never a wrong value, and so that every bug found on the
water can be replayed on a desk.

## Coverage goal

The pure half of #71 (transports): everything about a byte stream that is logic and not I/O. The I/O
itself (sockets, serial ports, threads) is SPEC-0021. Four independent pieces in `ingest::stream`:

1. **`frame`**: a bounded line framer with resynchronisation after garbage.
2. **`baud`**: a baud-rate detector driven by what it sees on the wire.
3. **`link`**: the reconnect, back-off and silence policy of one connection.
4. **`replay`**: a reader for plain-text logs and a scheduler that releases recorded lines at a speed
   ratio.

Not part of it (Out of scope): reading the ADR-0016 recording format, pause, seek and loop in replay, and
recording of live input.

## Scope

New module `ingest::stream` with the four submodules above. Nothing here reads a clock, a file, a
socket or a random number generator: time is an argument (a `Duration` since the start of the link or
the replay), and the random jitter of a back-off is an argument too. The same code is driven by a
test, by a replay at 8x and by a live port, which is what makes a replay mean something (ADR-0016).

`nmea0183::validate` and `parse` are unchanged. The framer hands over lines as bytes; the caller
splits a tag block off (SPEC-0014), validates and parses as for any line.

## Acceptance criteria

Line framing (`stream::frame::LineFramer`):

1. **Given** input with `<CR><LF>`, a lone `<LF>` or a lone `<CR>` between lines, **then** each
   ends a line; a `<CR><LF>` pair is one end, empty lines give no line, and a line is handed over
   without its end.
2. **Given** any input cut into chunks at any places, **then** the lines are the same as for the input
   in one chunk (property test).
3. **Given** bytes before the first `$`, `!` or `\` of a line, **then** they are dropped and counted
   in `garbage_bytes`, and a line with none of the three gives no line.
4. **Given** a `$` or `!` while a sentence is already collected, **then** the collected part is
   handed over as it is (counted in `cut`, and rejected later by `validate` if it is incomplete) and a
   new line starts at the new character. Inside a tag block (after the first backslash, before the
   second) neither character starts a line.
5. **Given** a line that reaches `MAX_LINE_LEN` bytes without an end, **then** it is dropped (counted
   in `overflowed`) and so is everything up to the next end or start character; framing then resumes.
   `MAX_LINE_LEN` is 512 and is at least a tag block, its two backslashes and a sentence of
   `MAX_SENTENCE_LEN`.
6. **Given** a tag block without its closing backslash, **then** after `MAX_TAG_BLOCK_LEN` + 2 bytes the line
   is an overflow, so a stray backslash cannot swallow the lines that follow.
7. **Given** `finish`, **then** it hands over what is collected and not yet ended (the end of a datagram,
   of a file), and the framer is empty after it.
8. **Given** NUL or bytes of 0x80 and above inside a line, **then** they are kept as they are (`validate` says
   `NonAscii`); a line is exactly the bytes received.
9. **Given** any input, **then** the framer never holds more than `MAX_LINE_LEN` bytes and never panics.
10. **Given** 4 KiB of binary noise followed by a valid sentence, **then** the sentence comes out whole and
    validates.

Baud-rate detection (`stream::baud::BaudDetector`):

11. **Given** a new detector, **then** it tries `STANDARD_BAUDS` (4800, 38400, 9600, 19200, 57600,
    115200) in that order; a hint (the rate that worked last time) is tried first and is not tried twice.
12. **Given** bytes that make `lock_after` (3) sentences in a row pass `validate`, **then** the verdict is
    `Locked` with the rate; a line that fails in between starts the count again. Noise with no start
    character makes no line (criterion 3) and so neither counts nor breaks a run. A rate change drops what
    the framer holds.
13. **Given** any amount of bytes that are not sentences, **then** the detector never locks (property
    test).
14. **Given** a candidate that did not lock within `window` (3 s), **then** the next one is tried; the
    first window starts at the first call, and each next one at the call that switched.
15. **Given** every candidate tried without a lock, **then** the verdict is `NoSignal` once, and the
    cycle begins again.
16. **Given** a port that delivers nothing, **then** `tick` alone moves through the candidates.
17. **Given** a stream at 38400 and a port that gives noise at every other rate, **then** the detector
    locks on 38400 after trying 4800 and no other.
18. **Given** `Locked`, **then** further input keeps the verdict, and `restart` begins again (with a hint).

Parity and stop bits (serial ports whose speed is detected; criteria 33 and 34):

33. **Given** a port that sends 7 data bits with even or odd parity, read with 8 data bits and no parity,
    **when** `lock_after` sentences in a row pass `validate` with the top bit of each byte cleared, **then**
    the detector locks and says that the top bit is parity (`BaudDetector::high_bit_is_parity`). A port
    whose sentences pass as they are locks without that, also when both would pass.
34. **Given** a connection that locked with the top bit as parity, **then** the lines it delivers have the
    top bit cleared. A new detection starts without it.

Connection policy (`stream::link::Link`):

19. **Given** a new link, **then** `poll` says `Open`; while the open is in progress it says `Idle`.
20. **Given** failures, **then** the delays are 1, 2, 4, 8, 16, 30, 30 s (initial, doubled, capped at
    `max_backoff`) and `poll` says `WaitUntil` the time, then `Open`.
21. **Given** a jitter value, **then** the delay is within the policy's percentage of the nominal delay
    and never above `max_backoff`.
22. **Given** a connection that was up for `stable_after` (10 s) or more when it is lost, **then** the next delay
    starts again at the initial one; a shorter one does not (a flapping link does not reset).
23. **Given** an open link with a `silence_timeout` and no data for that long, **then** `poll` says `Close`
    once (then `Idle`, until the caller has closed it and calls `lost`); `data` moves the deadline, and the
    deadline counts from the open when no data came; with no timeout it never says `Close`.

Replay (`stream::replay`):

24. **Given** a log, **then** `read_log` gives one `Record` per non-empty line with its exact bytes
    (garbage, bad checksums and overlong lines included), whatever the line ends.
25. **Given** lines with a tag block `c` time (SPEC-0014), **then** each record's offset is its time minus
    the first time; a line without one is `default_gap` (100 ms) after the one before (the first is at 0);
    a time that goes back is held at the previous offset and counted in `time_regressions`. NMEA 2000
    gateway lines carry their own times (SPEC-0067).
26. **Given** `Speed::Ratio(r)`, **then** a record is due when the wall time since the start reaches its offset
    divided by `r`; `Speed::Unpaced` makes everything due at the first poll.
27. **Given** a ratio that is zero, negative, not finite or above 1 000 000, **then** `Replay::new` is an
    error.
28. **Given** `poll`, **then** each record is delivered once, in order, `next_due` says how long to wait, and
    `finished` is true after the last. `take_due` does the same one record per call, for a reader that hands
    records on one at a time (added with SPEC-0021). A log file is not read through `read_log` by the
    transport: it is read line by line with `Timeline` (criterion 32; SPEC-0021, criterion 16).
29. **Given** a log of good lines, a bad checksum, binary noise and an overlong line, **then** replaying it
    through `LineFramer` and `validate` gives exactly the errors a live port with the same bytes gives
    (golden test).
30. **Given** any bytes, **then** `read_log` and the schedule never panic, and times near the end of the range
    saturate and do not overflow.

32. **Given** lines placed one at a time with `Timeline::place`, **then** the offsets and the `LogStats` are
    those of `read_log` over the same bytes, so a reader that never holds the whole log places lines
    exactly as one that does (SPEC-0021, criterion 16). A log paced by the times its sentences say is
    placed by `Pacer` instead, which holds at most 1000 lines (SPEC-0238, criterion 11). `due(speed, at)` is the wall
    time at which a record at offset `at` is due, as `Replay` computes it, and `Speed::check` is the test
    of the ratio that `Replay::new` applies.
31. **Mutation score** of the new code is at least 0.85 (ADR-0025). The fuzz targets `stream_frame` and
    `replay_log` run in CI (ADR-0023).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Pure logic here, I/O elsewhere.** The four pieces live in `ingest` (no I/O, builds for any target,
   including the web build ADR-0014 keeps possible); the sockets and the serial port are SPEC-0021's.
   Alternative: put everything in `ingest`, as #71 says. Trade-off: one crate fewer, but `ingest` would
   own threads and a serial dependency, and a browser build of the parsers would have to exclude them.
   Recommendation: split. Cost if wrong: moving modules; the public types stay as they are.
2. **A start character cuts a line.** `$` and `!` begin a new line even when the previous one has no end.
   Alternative: only line ends resynchronise. Trade-off: a sender that drops a `<CR><LF>` (seen on
   multiplexers under load) loses two sentences instead of one, and a stream of garbage with no line end
   stays swallowed until the next end. The cost of cutting is that a field containing `$` would be cut;
   gpsd's NMEA reference gives `$` and `!` as start delimiters and lists no sentence that carries them
   in a field. Recommendation: cut. Cost if wrong: one sentence kind with a `$` in a field is lost; the
   counter `cut` shows it.
3. **`MAX_LINE_LEN` is 512.** The longest legal line is a tag block of 160 characters (SPEC-0014), two
   backslashes and a sentence of 256 (SPEC-0002), 418 in all; 512 is the next power of two and leaves
   room for one more CR LF pair and noise. A test ties it to the two limits, so raising either raises a
   failing test and not a silent truncation. What it costs when the limits grow: a bigger buffer per
   connection (512 bytes now), nothing else.
4. **Baud detection locks on three sentences in a row, tries each rate for 3 s.** Three consecutive valid
   checksums from random bytes need a start character and a matching two-digit checksum three times in a
   row, about 1 in 10^7 per attempt, and a real talker gives three in under a second at 4800 baud.
   Alternative: lock on one valid sentence (faster, about 1 in 256 of random lines pass) or ten (safer, a
   quiet AIS receiver sending one message in ten seconds would need a minute). A window of 3 s covers a GNSS
   receiver that talks once a second in bursts; an AIS-only port with no traffic is `NoSignal` and the user
   sets the rate. The three sentences used to lock are not passed on (3 sentences lost once per
   connection, not worth a replay buffer). Recommendation: as written. Cost if wrong: two constants in
   `BaudConfig`.
5. **Candidate order: 4800, 38400, 9600, 19200, 57600, 115200.** 4800 is the standard rate and nearly all
   instruments; 38400 is the high-speed rate of AIS equipment; 9600 is common on consumer GNSS; the last
   three are what multiplexers offer (a multiplexer vendor documents 300 to 115200 with automatic
   detection). A wrong rate below the true one gives garbage; a wrong rate above it can look like silence,
   so the cheap common rates come first. Cost if wrong: a few seconds of connect time.
6. **Back-off 1 s doubling to 30 s, stable after 10 s, silence 10 s for sockets.** One second is the
   shortest wait that does not hammer a restarting multiplexer; 30 s is the longest a navigator should wait
   to see data return after a router reboot (a longer cap leaves the user with no data and no reason).
   The silence timeout exists for half-open TCP connections, which no read ever reports; it is off for
   serial ports and UDP, where a quiet bus is normal. All are `LinkPolicy` fields.
7. **Time is a `Duration` since the start, jitter is an argument.** Alternative: take `Instant` and a
   random source. Trade-off: the argument form keeps the code deterministic and replayable; the cost is that
   the I/O layer passes the numbers. Cost if wrong: a signature change in one crate.
8. **`default_gap` of 100 ms.** A 4800 baud port moves 480 characters a second, about 7 sentences, so a
   log with no times replays at about the pace it was recorded; it is a parameter of `read_log`.
9. **`Replay` takes records, `read_log` makes them from text.** The ADR-0016 recording is another
   source of the same `Record` (offset, bytes); this spec does not read it, so replay of both uses one
   scheduler. Recommendation: as written. Cost if wrong: none for the scheduler.

## Design

No UI. The types live in `ingest::stream`.

## Budgets

None of `goals/budgets.toml` applies yet. The framer does no allocation per line (it hands out a slice of
its own buffer).

## Tests

See `stream/frame/tests.rs`, `stream/baud/tests.rs`, `stream/link/tests.rs` and `stream/replay/tests.rs`.

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 10 | `stream::frame::tests::*` | unit, property, golden |
| 11 to 18 | `stream::baud::tests::*` | unit, property, simulation |
| 19 to 23 | `stream::link::tests::*` | unit, property |
| 24 to 30, 32 | `stream::replay::tests::*` | unit, property, golden |
| 33 | `stream::baud::tests::*parity*` | unit |
| 34 | `transport` `connection::tests::a_port_with_a_parity_bit_gives_its_text` | unit |
| 9, 30 | `fuzz_targets/stream_frame.rs`, `replay_log.rs` | fuzz |

## Out of scope

- Reading the ADR-0016 recording format and recording live input: #122 (the recording itself belongs to
  the history store, #69).
- Pause, seek and loop in replay: #123, with the review playback that would use them.
- Two stop bits need no detection: a receiver set to one reads them, since a second stop bit is only a
  longer idle line. 8 data bits with parity is not detected: its frames are a bit longer than the port
  reads, and no source read for this spec names a NMEA 0183 talker that sends it.
- The sockets, the serial port and the threads: SPEC-0021.

## Sources

Public references only (ADR-0026); the NMEA 0183 standard was not consulted.

- gpsd's NMEA page: the start delimiters `$` and `!`, `<CR><LF>` as the line end, 82 characters as the
  stated limit that many vendors exceed, 4800 as the standard rate.
- The NMEA 0183 article on Wikipedia and a multiplexer vendor's manual: 38400 for the high-speed variant used
  by AIS equipment, 8 data bits, no parity, one stop bit, rates of 300 to 115200 on multiplexers.
- Raymarine's and Actisense's public documentation: 4800 and 38400 on AIS equipment.
- The rest (the limits, the counts, the back-off) is this project's own design and is argued above.
