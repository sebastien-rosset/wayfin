# SPEC-0151: The frame that asks a gateway to send a message

- **Charter job:** Navigate
- **Issue:** part of #150
- **Builds on:** SPEC-0096 (Actisense binary), SPEC-0150 (guarded messages)

## User story

As the crew, I want the app to put its course on NMEA 2000 through the USB gateway I already have.

## Design

Gateways that speak the Actisense binary format (NGT-1 and compatibles, and others in that mode) take a
whole message and put it on the bus under their own address. `actisense_send_frame` writes that request for
a message that the output guard allowed, and for nothing else.

## Acceptance criteria

1. The frame is `10 02`, command `94`, the length, priority, PGN (three bytes, least first), destination
   255, the payload's length, the payload, the checksum and `10 03`.
2. The checksum makes the bytes from the command to the checksum add up to zero.
3. A `10` anywhere between the marks is doubled.
4. Our reader takes the frame as a message that was sent.

## Decisions

1. **The gateway's address is used, not one of the engine's.** ADR-0013 rule 3 asks for the engine's own
   source address and identity, which a message-level gateway cannot give. Alternative: use only raw frames
   and claim an address. Recommendation: allow a gateway's own identity, in an ADR change of its own before
   anything is sent. Cost if wrong: other devices see the course as coming from the gateway.
2. **The short header** (no source or time stamp), as canboat and go-nmea-client send it (both Apache-2.0).
   Yacht Devices' manual shows a longer one with fields it ignores. Recommendation: the short one; check on
   each gateway before claiming support. Cost if wrong: a gateway drops the message.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `crates/ingest/tests/output_messages.rs` | unit |

## Out of scope

Opening the port, the engine's choice of what to send, the ADR change, and a test on hardware (#150).

## Sources

The frame as canboatjs 3.0.0 and go-nmea-client write it, and the Yacht Devices YDNU-02 manual, appendix F.
