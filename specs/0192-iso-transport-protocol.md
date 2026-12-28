# SPEC-0192: Messages sent with the ISO 11783 transport protocol

- **Charter job:** Monitor, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0023, ADR-0026
- **Issue:** #454
- **Builds on:** SPEC-0024 (frames and fast packets), SPEC-0176 (J1939 messages)

## User story

As a skipper whose engine reports several faults at once, I want the engine to join the frames that carry
them, so that every fault is read and not only a message that fits one frame.

## Behaviour

A message longer than 8 bytes that is not a fast packet is sent as one announcement (PGN 60416, "request to
send" to one device, or "broadcast announce" to all) and numbered data frames (PGN 60160) of 7 bytes each.
The engine only listens: it sends no "clear to send", no acknowledgement and no abort. It joins what two
devices say to each other as well as what one says to all.

Every input that reads CAN frames joins them: Yacht Devices RAW, `candump`, Actisense raw frames and frames
carried in NMEA 0183. A gateway that hands over whole messages has already joined them.

## Acceptance criteria

1. **Given** a broadcast announce and all its data frames, **then** one message with the announced PGN, the
   payload cut to the announced size, the sender, the announcement's priority, and no destination (or 255
   where the PGN is an addressed one).
2. **Given** a request to send from A to B and the data frames from A to B, **then** one message with
   destination B (none for a PGN that is not an addressed one).
3. **Given** a transfer to one device with data frames repeated, or sent again after a later "clear to
   send", **then** the message is joined once all of them have been heard, in any order. A broadcast is
   never sent again: a skipped number drops it, so that a later one cannot fill the hole.
4. **Given** transfers of several senders, or of one sender to several devices, at once, **then** each is
   joined by itself. A new announcement for the same sender and destination drops the open one.
5. **Given** an abort from either end for that PGN, or the receiver's end of message acknowledgement while
   frames are still missing here, **then** the transfer is dropped and gives nothing.
6. An announcement is invalid, and opens nothing, when its size is under 9 or over 1785 bytes, its frame
   count is not the size divided by 7 rounded up, it is a broadcast announce to one device or a request to
   send to all, or its PGN is above `0x3FFFF`, is an addressed one with a low byte, or is 60416 or 60160.
   A data frame numbered 0 or past the count, or shorter than 8 bytes, drops its transfer. A data frame with
   no open transfer is counted and ignored.
7. **Bounds.** A transfer with no frame for 1.25 s is dropped. At most 64 are open, the one heard longest
   ago making room.
8. **Given** an engine's fault codes (PGN 65226) sent this way through a gateway connection, **then** every
   code is decoded.
9. **Never panics** on any sequence of frames (fuzz target `n2k_lines`).

SPEC-0024 criterion 7 (a frame of a PGN that is not a fast packet is a message) no longer holds for 60416
and 60160: they carry no boat data and give nothing by themselves.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Join transfers addressed to other devices.** Alternative: only broadcasts, the ones meant for us. The
   engine already reads single frames addressed to others, and an engine panel's request may be the only
   time the codes are on the bus. Recommendation: join them. Cost if wrong: one condition.
2. **Join inside the frame assembler,** so that every raw input has it at once. Alternative: each input
   calls a second assembler. Recommendation: inside. Cost if wrong: a move of one call.
3. **1.25 s without a frame ends a transfer.** It is the longest wait the protocol allows between frames of
   a transfer (T2, T3); 750 ms between data frames. Alternative: 750 ms, which drops a held transfer.
   Recommendation: 1.25 s. Cost if wrong: one constant.
4. **64 open transfers,** as for fast packets: at most 114 KiB per input, and more than the senders on a
   boat's bus.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `ingest::n2k::transport::tests` | unit |
| 8 | `crates/ingest/tests/j1939.rs` | unit |
| 9 | `crates/ingest/fuzz/fuzz_targets/n2k_lines.rs` | fuzz |

## Out of scope

- Whole messages over 223 bytes from gateways that join them themselves (Actisense `0xD0`): #759.
- The extended transport protocol (messages over 1785 bytes): no boat data is known to use it: #759.

## Sources

- canboat 10.1.0 (Apache-2.0): the fields of PGN 60416 and 60160.
- python-can-j1939 (MIT, https://github.com/juergenH87/python-can-j1939, `j1939/j1939_21.py`): the control
  codes, the timeouts and the order of frames. The ISO and SAE standards were not read or copied.
