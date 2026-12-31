# SPEC-0251: Sending NMEA 2000 through a CAN interface

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (rules 1 to 6), ADR-0023, ADR-0028, ADR-0034
- **Issue:** part of #74
- **Builds on:** SPEC-0117 (reading a CAN interface), SPEC-0190 (the engine as a device on the bus),
  SPEC-0147 and SPEC-0160 (switching an output on)

## User story

As a sailor whose boat computer is wired to the NMEA 2000 bus through a CAN adapter or HAT, I want the
app to put its course and my instruments' values on the bus itself, so that no gateway is needed between
the computer and the autopilot.

## Behaviour

A `socketcan` connection takes `course_output` (`xte`, `navigation`, `route`) and `relay`, with the
meanings they have for a `ydraw` connection:

```toml
kind = "socketcan"
interface = "can0"
course_output = ["xte", "navigation"]
```

The engine is a device on that bus exactly as SPEC-0190 describes for a RAW gateway: the same NAME, the
same address claim and answers, the same cautions. Nothing is written until something is switched on.

**What shows that a frame was sent.** The kernel gives every frame that one socket sends to the other
sockets of the same interface: once it is on the bus where the driver reports that, and otherwise when it is
queued (`vcan` is of this kind). The engine reads and writes with a socket each, so it sees its own frames
come back. A frame read with the identifier and data of one that was written and
is waited for is that frame: it counts as sent, and is not input, also when the engine has since left the bus.
While a frame has not come back for 0.5 s, nothing more of the course or relay is queued behind it. A frame
that does not come back within 2 s
stops the output and raises `output.stopped`, as a missing `T` line does.

**A full queue.** A CAN interface has a short transmit queue. A frame the kernel turns away for lack of
room is written again, in its place, until the connection's write time is over; then the write has failed.

**The interface itself** is set up by the system, as for reading: speed 250 kbit/s, up. Restarting after
bus-off (`restart-ms`) and the length of the transmit queue are its settings too.

## Acceptance criteria

1. **Given** a `socketcan` document with `course_output` or `relay`, **then** it parses; `alert_output`,
   and a sentence that NMEA 2000 does not carry, are refused with the field's name; a `log` connection with
   `format = "candump"` is still refused all three.
2. **Given** a `socketcan` connection with nothing switched on, **then** nothing is written to it.
3. **Given** something switched on, **then** the engine joins and then writes the output, as SPEC-0190
   criteria 2 to 8, and a client switches the outputs and reads their states as for a `ydraw` connection.
4. **Given** a frame the engine wrote, **when** the interface gives it back, **then** it counts as sent and
   nothing is taken from it; **given** none comes back within 2 s, **then** nothing more of the course or
   relay is written and the caution is raised.
5. **Given** a frame with the engine's address and other data than any that is waited for, **then** it is
   not taken as the engine's frame sent back.
6. **Given** the connection is lost and opened again, **then** the engine joins again before sending, and
   **given** a replayed log, **then** nothing is written.
7. **Given** the kernel turns a frame away for lack of room, **then** it is written again and the frames of a
   message go out whole and in order; **given** it is still turned away when the write time is over,
   **then** the write counts as failed.
8. **Given** a virtual interface (`vcan`), **then** what the engine writes is read by another socket, and by
   the connection's own reader (runs where the interface exists).
9. **Given** anything but the output guard's frames, handed to a `socketcan` connection, **then** nothing is
   written and it counts as failed.
10. **Given** a frame that has not come back for 0.5 s, **then** no further course or relayed value is
    written until it has.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A few frames can go out late.** A CAN controller with nobody to acknowledge it (the cable pulled, or
   every other device off) keeps what it has and sends it when the bus returns, however long that takes, and
   the engine cannot take it back. The engine adds nothing behind a frame that is 0.5 s old, so what can go
   out late is what was queued within that time, at most the interface's queue (10 frames by default) and
   the controller's buffers. Alternatives: one-shot mode, which gives up on a frame after one try and so
   also loses it to ordinary arbitration; or the engine taking the interface down, which needs network
   rights. Recommendation: accept it, since a device that could act on those frames was not on the bus when
   they were written and newer values follow within a second. Cost if wrong: an autopilot that reconnects
   acts on an old cross-track error for that second.
2. **The kernel's loopback is the proof of sending.** Alternative: ask the socket which frames are its own
   (`MSG_CONFIRM`), which needs `unsafe` code of our own or another crate. Trade-off: a second program on the
   computer that sent the same frame from the engine's address would be counted as the engine's, and a driver
   that does not report its transmissions makes the kernel give the frame back when it is queued, which
   proves less. Cost if wrong: an output through a dead bus on such a driver is noticed by the devices and not
   by the engine.
3. **The engine's rules are those of the RAW gateway** (SPEC-0190, Decisions 1, 2, 4 and 5): one identity,
   join only when something is switched on, 2 s to come back. Alternative: rules of its own for a direct
   interface. Cost if wrong: a number.
4. **No ADR.** ADR-0034 asked for a spec and a safety review before anything is sent, which is this document.
   No dependency is added.
5. **The system sets up the interface**, restart after bus-off included. Alternative: the engine configures
   it, which needs network rights and the crate's netlink part. Cost if wrong: a boat computer that was set
   up without `restart-ms` stays off the bus after a fault until someone restarts the interface; the caution
   says that output has stopped.

## Design

`transport`: `SocketCan` gives a writer, a second socket that receives nothing; frames are the only thing it
takes. `engine`: the document takes the two fields, and the joining of SPEC-0190 reads `candump` lines as
well as RAW lines. No UI.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 | `engine::inputs::documents::tests` |
| 2 to 6 and 10 | `engine::inputs::join::tests` |
| 7 and 9 | `transport::socketcan::tests`, with a sink made for the test |
| 8 | `transport::socketcan::tests` (ignored), `.github/workflows/socketcan.yml` |

## Out of scope

- A test with a real adapter and autopilot, and the other gateway formats: #74.
- Alerts (SPEC-0189) on a bus the engine joins: #368.

## Sources

The kernel's SocketCAN documentation (loopback) and the documentation of the `socketcan` crate.
