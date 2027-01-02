# SPEC-0190: Sending NMEA 2000 through a Yacht Devices gateway in RAW mode

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (rules 1 to 6), ADR-0023, ADR-0028
- **Issue:** part of #74 (and of #294)
- **Builds on:** SPEC-0081 (devices and their names), SPEC-0147 and SPEC-0152 (switching an output on),
  SPEC-0149 and SPEC-0150 (writing messages), SPEC-0160 and SPEC-0164 (relaying)

## User story

As a sailor with a Yacht Devices gateway, over Wi-Fi or USB, I want the app to put its course and my
instruments' values on NMEA 2000 as its own device, so that the plotter and autopilot see what it sends.

## Coverage goal

The "Join the bus" box of #74, for RAW lines. A CAN interface on the computer (SocketCAN) and the other
gateways stay in #74. What the engine does to claim an address is written so that a CAN interface can use
it unchanged.

## What a RAW gateway takes

A RAW line is one CAN frame: its 29-bit identifier, which holds the source address, and up to 8 data bytes
in hexadecimal, ending `CR LF`. The gateway sends a line back with direction `T` once it has put the frame
on the bus ([YDWG-02 manual](https://www.yachtd.com/downloads/ydwg02.pdf), Appendix E). The manual does not
say whether the gateway keeps the source address it is given. canboatjs (Apache-2.0) claims an address
through this format and sends with it.

So, unlike a gateway that takes whole messages, the engine must be a device on the bus.

## Behaviour

**Switching on.** A `tcp` or `serial` connection with `format = "ydraw"` takes `course_output` (`xte`,
`navigation`, `route`) and `relay`, with the meanings they have for `actisense-binary`.

**Joining.** The engine joins only when such a connection has something switched on. Until then it sends
nothing, as today. To join, it asks every device for its address claim (ISO request), waits 1 s, claims an
address with its own NAME, and waits 1 s more before anything else is sent.

**Keeping the address.** A claim of the same address is settled by NAME, the lower one winning. The engine
that loses claims another free address, or says it cannot claim one. It answers requests for its claim,
its product information (126996) and its lists of messages (126464), refuses other requests addressed to
it, and sends the heartbeat (126993) every 60 s.

**Identity.** The NAME has a unique number made once and kept in the data directory, the functions of a PC
gateway, and an address the engine may change. The product information names the app and claims no
certification. The address last held is tried first.

**What is sent** is what the output guard allows, split into frames, with the engine's address.

**When it is not working.** The engine sends no course or value, and raises `output.stopped`, while: no
address could be claimed; the gateway sends back no `T` line for what was written (within 2 s); or the `T`
line shows another source address than the one written.

**Its own frames.** A `T` line is never input. What any connection receives with the engine's NAME, or at
its address while it holds it, is not used or relayed.

## Acceptance criteria

1. **Given** a `ydraw` connection with nothing switched on, **then** nothing is written to it.
2. **Given** something switched on, **then** the request, the claim and then the output are written, with
   the waits above.
3. **Given** a device with a lower NAME claims the engine's address, **then** the engine claims another and
   sends from it; with a higher NAME, the engine claims its address again and keeps it.
4. **Given** no address is free, **then** the engine says it cannot claim, sends nothing else and raises the
   caution.
5. **Given** each request above, **then** it is answered as described, only to a request for the engine or
   for all.
6. **Given** a restart, **then** the NAME is the same and the last address is tried first.
7. **Given** a course that is on, **then** our own reader takes the frames written as the messages of
   SPEC-0150 with the values of the course.
8. **Given** `relay`, **then** SPEC-0160 and SPEC-0164 apply, and nothing goes from NMEA 2000 to NMEA 2000.
9. **Given** no `T` line within 2 s, or one with another source address, **then** nothing more of the course
   or relay is written and the caution is raised; it ends when a claim is sent back as written. A gateway that stays unconnected for 5 s raises the caution
   too.
10. **Given** the engine's frames on another connection, **then** nothing is taken from them.
11. **Given** the connection is lost and opened again, **then** the engine joins again before sending.
12. **Given** the output is switched off, or a log is replayed, **then** no course or value is written.
13. No sequence of frames panics the address claimer (fuzz target `n2k_claim`).
14. **Given** the engine has just taken its address, **then** it asks every device for its product
    information (an ISO request for PGN 126996), once; a device that claims for the first time after that is
    asked by itself, once (SPEC-0081).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Which manufacturer code is in the NAME.** A code is assigned by NMEA to members, and the project has
   none. Proposed: 2040, chosen as unlikely to be in use, kept in one constant (the codes from 2045 up say "reserved", "out of range" and "not available"). canboatjs uses 999.
   Alternative: join only when the user types a code, which no user can obtain. Trade-off: some display may
   hide or misname an unknown maker, and nothing sent here is certified. Cost if wrong: a number, and
   devices that remembered the old NAME see a new device.
2. **Join only when something is switched on.** Alternative: join whenever a `ydraw` connection is open,
   which also lets the engine learn every device's name (#294). Trade-off: listening changes nothing on the
   bus today. Cost if wrong: one condition.
3. **A gateway that changes the source address stops the output.** Alternative: accept the gateway's
   address, which ADR-0013 rule 3 allows. Then two devices might answer for one address, and the engine
   would claim what it does not hold. Cost if wrong: no output through such a gateway until this is changed.
4. **Stop without the `T` line.** It is the only sign that a frame reached the bus. A gateway whose server
   is set to "Transmit Only" (its factory setting) or whose filters drop the message then raises a caution,
   instead of failing silently. Cost if wrong: a false caution on a slow link; the 2 s is a number.
5. **Waits of 1 s.** The bus standard's claim time is shorter, but the frames cross Wi-Fi or USB and the
   gateway's queue. The cost is 2 s before the first output.
6. **TCP and serial only.** Over UDP nothing says that the gateway heard. Cost if wrong: one condition.
7. **No claim of support until it is tried on hardware** (#74's last box).

## Design

No UI. `ingest`: the claimer as a pure state machine with time as an argument, and RAW lines written from
a guarded message. `engine`: it joins for a connection, keeps the NAME and address in the data directory,
and writes the frames.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 2 to 6 | `ingest::n2k::claim::tests`, manual clock |
| 7 | `crates/ingest/tests/output_messages.rs` |
| 1, 2, 8 to 12 | `engine::inputs::join::tests`, `engine::inputs::documents::tests` |
| 13 | `crates/ingest/fuzz/fuzz_targets/n2k_claim.rs` |

## Out of scope

- SocketCAN, other gateway formats, UDP and server clients, and a hardware test: #74.
- Alerts (SPEC-0189) over RAW: #368.
- Keeping other devices' names across restarts: #294.

## Sources

canboatjs (Apache-2.0) for how software claims an address, and the Yacht Devices manual. No NMEA or ISO
standard was read or copied.
