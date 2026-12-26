# SPEC-0146: Bounding what TCP holds back

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (rule 4), ADR-0036

## User story

As a sailor whose autopilot listens behind a Wi-Fi gateway, I want a dropped or stuck link to lose the
sentences in it, so that my autopilot never gets an old course when the link comes back.

## Acceptance criteria

For a TCP client connection, with a loopback peer.

1. **Given** an open connection, **then** its send buffer is at most 8 KiB.
2. **Given** a connection that was written to, with bytes that have not left, **when** it is closed,
   **then** they are discarded and the peer sees a reset. One that was only read is closed in an orderly
   way.
3. **Given** Linux, **then** the system drops a connection whose sent data goes unacknowledged for 3 s.
4. **Given** Linux and a peer that stops reading, **then** within 10 s writing fails for good, so that the
   connection is closed and opened again.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **3 s unacknowledged.** Longer than a Wi-Fi retry, shorter than the 5 s after which the watchdog calls an
   autopilot output silent. A link that stalls longer is reconnected, and input pauses meanwhile.
   Alternative: 10 s, fewer reconnections and an older course. Cost if wrong: a number.
2. **The smallest send buffer the system gives.** 1 024 bytes are asked for and Linux gives about 4.5 KiB:
   seconds of sentences on a link that is still acknowledging. Cost if wrong: a number.
3. **Reset only once written to.** The send buffer and the 3 s are set on every TCP client connection,
   which an input never notices, as it sends nothing. Discarding on close is set at the first write, so
   that an input still closes in an orderly way. Cost if wrong: one line.
4. **macOS and Windows have only criteria 1 and 2.** There a stalled link can deliver what fits the send
   buffer late. Before a release for them with TCP output, they need their own limit (#541).

## What is not proven

A real link loss cannot be made on a loopback interface. Criterion 3 checks that the option is set and
relies on the system to honour it. A test with a real gateway, its Wi-Fi switched off, is needed before
release (#541).

## Design

`transport::tcp::Tcp::open` sets the send buffer and the time limit through `socket2`; its writer sets the
discard on close before the first byte.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test |
| --- | --- |
| 1 to 4 | `transport::tcp::tests` |

## Out of scope

- TCP server peers, which SPEC-0157 writes to with the same bounds.
- macOS and Windows limits, and a test with a real gateway: #541.
