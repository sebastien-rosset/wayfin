# SPEC-0144: Writing to a connection

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (outputs to the boat's networks), ADR-0014, ADR-0028

## User story

As a sailor, I want the app to talk to my autopilot over the serial cable or Wi-Fi gateway it already
reads from, so that steering to a waypoint needs no second device, and so that a cable or a gateway that
fails can never make an old sentence arrive late.

## Coverage goal

The write half of a connection, part of #150: TCP client and serial port. It decides **how** a sentence
reaches the wire. What is said, and whether anything may be said, stays with the output guard
(SPEC-0022). Nothing calls it yet: computing the values and switching outputs on are the next steps of
#150.

## Scope

`transport` writes the sentences it is given, on the thread that reads the connection. `ingest::output`
gives the sentence its own type, so that only the guard can make one.

## Acceptance criteria

With a loopback socket, a pseudo-terminal or a fake endpoint.

1. **Given** an open TCP connection, **when** a sentence is sent, **then** the other end receives it
   once, followed by `CR LF`, and lines keep arriving.
2. **Given** an open serial port at a given speed, **then** the same.
3. **Given** a connection that is not open (connecting, refused, lost, stopped), **then** `send` is
   `NotConnected` and the sentence is never written, also not after the connection comes back.
4. **Given** a serial port whose speed is detected and not yet found, **then** `send` is `NotConnected`;
   after the lock it is written.
5. **Given** an open connection with no way to write (UDP listener, log file, TCP server place),
   **then** `send` is `NoOutput`.
6. **Given** a sentence that could not be written within 500 ms of `send`, **then** it is dropped, never
   written, and counted in `Stats::expired`.
7. **Given** 8 sentences waiting, **then** the next `send` is `Busy` and nothing already waiting changes.
8. **Given** a write that fails or times out, **then** it is counted in `Stats::send_failed`, the other
   sentences waiting are dropped and counted the same way, nothing is retried, and reading goes on.
9. **Given** a sentence that was written, **then** `Stats::sent` counts it.
10. **Given** a peer that does not read, **then** a write gives up after the write timeout, so the
    connection keeps reading.
11. A `Sentence` can be made only by the output guard, cannot be copied, and `send` takes it by value:
    nothing outside the guard can write to the wire, and nothing can write the same sentence twice.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only the guard's sentences can be sent.** `Decision::Send` carries `ingest::output::Sentence`, a
   type with a private field and no `Clone`. Alternative: `send(&[u8])`. Trade-off: relaying (#206) and
   NMEA 2000 output will need their own guarded types, against a write path that any code in the engine
   could use to bypass ADR-0013. Cost if wrong: one signature.
2. **Late is never.** A sentence waits at most 500 ms and nothing survives a lost connection. A read
   times out every 100 ms, so a healthy connection writes within that. With the guard's 2 s limit on the
   inputs (SPEC-0022), a value on the wire is at most 2.5 s old. Alternative: keep the queue across a
   reconnect. Trade-off: an autopilot would get one sentence from before the gap. Cost if wrong: a number.
3. **A failed write does not close the connection.** The input is what the boat is navigating by; an
   output fault must not take it away. A connection that is really dead is found by reading. The engine
   raises the caution of ADR-0013 rule 4 from the counters, in the next step of #150. Alternative: treat
   it as a lost connection. Trade-off: a gateway that only refuses output would reconnect every second.
   A half-written sentence has a bad or missing checksum and is dropped by the receiver.
4. **One thread per connection still.** The reading thread writes between two reads. A write can hold the
   read back for the write timeout (100 ms). Alternative: a writer thread. Trade-off: twice the threads
   and shared closing logic for a delay nobody sees at one sentence a second.
5. **8 waiting.** One of each of the seven sentences (SPEC-0022) and one spare. Cost if wrong: a number.
6. **TCP client and serial only.** A UDP output needs a destination address, which is a setting of its
   own, and writing to TCP server peers changes SPEC-0030. Both are #535.

## Design

No UI. Public: `Handle::send(Sentence) -> Result<(), SendError>`, `SendError::{NotConnected, NoOutput,
Busy}`, `Endpoint::writer` (by default none), `Stats::{sent, expired, send_failed}`,
`ingest::output::Sentence::as_str`.

## Budgets

None of `goals/budgets.toml` applies: a few sentences a second.

## Tests

| Criterion | Test module |
| --- | --- |
| 1, 10 | `transport::tcp::tests` |
| 2 | `transport::serial::tests` |
| 3 to 9 | `transport::connection::output_tests` |
| 11 | the types; `ingest::output::tests` |

## Out of scope

- UDP and TCP server output: #535.
- Computing the active leg, the settings that enable an output and the caution: #150.
