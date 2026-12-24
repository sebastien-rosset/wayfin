# ADR-0028: Serial ports and sockets: the `serialport` crate, standard threads, a `transport` crate

- **Date:** 2026-12-21
- **Decider:** product owner

## Context

NMEA 0183 reaches the engine over three kinds of byte stream: a serial port (a USB adapter or a
multiplexer), a TCP connection (a Wi-Fi gateway or another chartplotter) and UDP datagrams. SPEC-0020
holds the logic of such streams (framing, baud detection, reconnection, replay) as pure code in
`ingest`. Something still has to open the port and the socket, wait for bytes and call that code. Three
choices follow: which crate opens a serial port, whether I/O uses an async runtime or plain threads, and
which crate holds it.

The engine has few connections: a boat has between one and about ten NMEA 0183 inputs, each at most
a few hundred sentences a second (4800 baud is 7 sentences a second, 38400 about 60).

## Options

**Serial port**

1. **The `serialport` crate** (MPL-2.0, from the same project family as this one's licence, so no
   licence question). One API for Linux, macOS and Windows: open, baud rate, timeouts, `Read` and
   `Write`, a pseudo-terminal pair for tests. With `default-features = false` it needs no `libudev` (port
   paths only, without USB product names on Linux). Its own code uses `unsafe`; ours does not.
2. **Our own `termios` code through `libc`.** No new crate beyond `libc`, but per-platform `unsafe`
   code (Linux, macOS, Windows each different), which `tools/unsafe-allowlist.txt` would have to allow,
   to save one dependency.
3. **Leave serial to the user:** run `socat` or a gateway that turns the port into a TCP connection.
   No code, and one more step for every user, and no baud detection.

**Threads or an async runtime**

4. **Standard threads and blocking reads with a timeout**, one per connection. No dependency, simple
   to test, the pure logic of SPEC-0020 is driven from a loop.
5. **`tokio`** (or `mio`). The usual choice for many connections; here it adds a large dependency tree
   and an executor to a crate that has ten sockets.

**Where the I/O lives**

6. **A new crate, `transport`**, depending on `ingest` and nothing else internal. `ingest` stays pure
   and builds for any target, including the web build ADR-0014 keeps possible.
7. **A module in `ingest`**, as #71 says. One crate fewer, but `ingest` would own threads, sockets and a
   serial dependency.

## Decision

Options 1, 4 and 6.

- `serialport` with `default-features = false`, used only by `transport`. It is added to
  `tools/allowed-deps.txt`; `cargo deny` passes for it and everything it pulls in (checked on
  2026-12-21: licences, advisories, bans and sources).
- One standard thread per connection; reads time out every 100 ms so that a thread notices a stop
  request, a silent link and the end of a back-off wait without any other mechanism.
- `transport` holds the endpoints (TCP client, UDP listener, serial port, replay of a log) and the loop
  that drives `ingest::stream`. It is not a core crate (ADR-0014): it opens files and sockets.

## Consequences

- `crates/transport` is new; the crate map in `CLAUDE.md` lists it. `engine` is the only crate that
  may depend on it (`tools/check-deps.py`).
- The engine lists serial ports by path (SPEC-0090): without `libudev`, `serialport` 4 still reads the system's
  own list on Linux, macOS and Windows. Names of USB products on Linux would need `libudev`, which stays off.
- Reads on a socket or a port that never time out would stop the thread from stopping; every endpoint
  sets its timeout and a test checks that `stop` returns within a second.
- Android and iOS: `serialport` does not cover them (iOS has no serial port; Android USB serial goes
  through the platform's API). Those platforms get their own endpoint later, behind the same trait.

## Revisit when

- The number of connections passes a few dozen (a shore-side server relaying many boats): then a runtime
  is worth its weight.
- A target needs serial and `serialport` does not support it.
- `serialport` loses maintenance: option 2 is the way out, and the `Endpoint` trait keeps it inside one
  file.
