# SPEC-0025: NMEA 2000: gateway lines from a TCP or UDP stream

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0025, ADR-0026, ADR-0028

## User story

As the navigation state, I want the lines a Wi-Fi or Ethernet NMEA 2000 gateway streams over TCP or UDP
to reach the PGN decoders as whole messages, on the same connections, retries and bounds as the NMEA
0183 ones, so that a boat whose only instrument feed is such a gateway works without a second kind of
transport.

## Coverage goal

Part of #82. SPEC-0024 turned one line into a frame or a message; this spec connects it to a byte stream:

1. **Framing.** Today the line framer starts a line only at `$`, `!` or `\`, so a Yacht Devices line
   (`17:33:21.108 R 19F51323 01 02`) or an Actisense line (`A173321.107 23FF7 1F513 01`) is dropped as
   garbage before it is read. A text framing starts a line at any byte.
2. **Transport.** A connection says which framing it uses; nothing else about a connection changes
   (reconnection, silence, back-pressure, counters).
3. **Reader.** One reader per connection turns lines into messages: it picks the parser of the gateway's
   format, reassembles fast packets for the formats that send frames, and counts what it did not use.

The engine does not use `transport` yet (#149), so nothing here reaches the store; the reader is what the
engine will call.

## Acceptance criteria

### Framing (`ingest::stream::frame`)

1. `Framing` is `Nmea0183` (the default: today's behaviour, unchanged) or `Text`. `LineFramer::new()` is
   `Nmea0183`; `LineFramer::with_framing(framing)` chooses.
2. **Text framing.** A line is the bytes between line ends (a carriage return or a line feed, in any
   mix); an empty line is not a line. Any byte, `$` and `!` and `\` included, is part of a line: none
   starts, ends or cuts one. Whatever the chunking, the same lines come out.
3. A line of fewer than 512 bytes (`MAX_LINE_LEN`) is delivered; one of 512 or more is dropped whole,
   counted once in `overflowed`, and the framer takes up again after the next line end, as for NMEA 0183
   (SPEC-0020, criterion 7). No more than 512 bytes are ever held.
4. `finish` hands over a line that has no end yet (a datagram without one), as for `Nmea0183`.
5. In `Text` framing `garbage_bytes` and `cut` stay 0.

### Transport (`transport`)

6. `Config` has a `framing` field, `Nmea0183` in `tcp()`, `udp()`, `serial(..)` and `log()`, and
   `Config::with_framing(framing)` returns the config with another one.
7. A connection uses its config's framing, after a reconnection and after a speed lock too.
8. Over TCP, a gateway's lines in `Text` framing arrive whole and in order whatever the pieces; with the
   default framing the same bytes yield no line. Over UDP each datagram is its own line set and an
   unterminated last line is delivered (as for NMEA 0183).

### Reader (`ingest::n2k::stream`)

9. `GatewayFormat` is `YachtDevicesRaw`, `ActisenseAscii` or `Ikonvert`. `GatewayReader::new(format,
   limits, is_fast)` and `line(at, bytes) -> Option<Message>`, where `at` is when the transport read the
   line. The reader holds one `FastPacketAssembler`, and only `YachtDevicesRaw` uses it.
10. **Yacht Devices RAW.** A received (`R`) frame of a PGN that is not fast is a message at once; the
    frames of a fast PGN give a message when the last one comes, as SPEC-0024 criteria 5 to 12 say.
    The assembler's clock is `at`, the arrival time, never the gateway's time stamp. The message's
    `time` is the gateway's time stamp of the frame that completed it.
11. A transmitted (`T`) frame is not network data: it is counted and gives nothing (Decision 2).
12. **Actisense and iKonvert.** A valid line is a message; an iKonvert status line (`$PDGY`, `!PDGY`
    that is not a message) is counted as such.
13. **What is not used is counted, never an error.** Bytes that are not UTF-8, a line of another
    format, a line too long or not valid: `line` returns `None` and one counter rises
    (`not_text`, `not_this_format`, `too_long`, `invalid`). Every line given counts in `lines`, and
    `lines` equals the sum of what became a message, a status line, a transmitted frame, a frame held
    or rejected by the assembler, and the four counters above.
14. **Given** any bytes in any chunks through the text framer and a reader of each format, **then**
    nothing panics and the bounds hold (at most 64 open messages of 223 bytes each, 512 bytes held by
    the framer). The fuzz target checks it (ADR-0023).
15. **Mutation score** of the new code is at least 0.85 (ADR-0025).

### Speed of a serial gateway

16. **Given** a speed detector that is told a gateway's format, **then** it locks after `lock_after`
    lines or binary frames in a row that the reader of that format reads, and on nothing else: not on
    NMEA 0183 sentences that are not of the format, nor on a stream of another format.
17. **Given** a gateway's format, **then** the bytes are read as they are: the top bit is never cleared
    as a parity bit (the gateways send 8 data bits).
18. **Given** a serial connection with a format and no speed, **then** the speed is detected for that
    format, at the rates of SPEC-0020, criterion 11, and its lines are framed as the format says. A
    connection document with a serial `ydraw`, `actisense` or `actisense-binary` gateway and no speed
    is taken; one of `ikonvert` or `candump` is refused.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A framing option on the existing framer, not a second framer type.** Alternative: a separate
   `TextFramer`. Trade-off: one type keeps the transport's loop, its counters and its stats as they
   are (one change in two places), at the price of two modes in one state machine; a second type
   would copy the 512-byte bound and the discard-until-line-end logic, and every later change
   would have to be made twice. Recommendation: one type with a mode. Cost if wrong: a rename and a
   split.
2. **A transmitted (`T`) frame is not delivered.** The Yacht Devices manual calls `T` a frame the gateway
   sent for an application, so it was written by software on the network side of the gateway, not
   by an instrument. Alternative: deliver it. Trade-off: another application's own output (or ours,
   once output exists, #74) would come back as if a device had sent it, and a loop through the store
   is possible; against that, a gateway shared with a second chartplotter hides what that one sends.
   Recommendation: do not deliver, count (`transmitted`). Cost if wrong: one match arm, and a
   missing message that a counter explains.
3. **The assembler's clock is the arrival time.** A gateway's time stamp may be UTC or time since
   start (SPEC-0024, Decision 7), may jump when the gateway gets the time, and wraps at midnight;
   a timeout measured on it could fire at once or never. Alternative: the gateway's stamp.
   Recommendation: arrival. Cost if wrong: a one-line change, and a timeout that follows the gateway.
4. **A serial gateway's speed is detected from its own format** (#456), at the rates of SPEC-0020.
   Alternative: require a fixed speed, which leaves a wrong or missing one as silence. A gateway that
   runs at a rate outside the list still needs `speed`. So does `ikonvert`, whose serial rate is not
   established here and may be outside the list, and `candump`, which is a recording's format. Cost if wrong: a rate added to the list.
5. **Line limit 512, the framer's, with its rule.** The framer drops a line of 512 bytes or more and the
   parsers refuse more than 512 (SPEC-0024, criterion 16): they differ by one byte, which no line
   can use, since the longest valid line is about 470 (an Actisense line of 223 bytes: 25 characters
   of header and 446 of payload). Alternative: a higher
   limit. Trade-off: a higher bound lets one noisy connection hold more memory for nothing.
   Recommendation: 512. What happens as the code grows: the limit is one constant used by all.

## Design

No UI. `Framing` and the text mode live in `ingest::stream::frame`; the reader in `ingest::n2k::stream`;
`transport::connection::Config` gains one field.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`stream/frame/tests.rs` (text framing), `n2k/stream/tests.rs` (reader), `transport/src/tcp/tests.rs` and
`udp/tests.rs` (the wiring, on loopback). The fast-packet example is two frames of PGN 129029 whose
identifier, `0DF80523`, is checked by hand: priority 3, PGN 0x1F805, source 0x23.

## Out of scope

Each item links to a deferred issue; none is dropped.

- The binary formats, SocketCAN, address claiming, the
  engine's use of the reader: #82.
- Which PGNs are fast packets (the reader takes a function): #81.
- Output: #74 and #150.

## Sources

Behaviour of the gateways' formats: SPEC-0024. The framing rules are this project's own (SPEC-0020).
