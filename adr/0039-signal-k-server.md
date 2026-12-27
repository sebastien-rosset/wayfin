# ADR-0039: Signal K is served by a small server crate, with `tungstenite`, `httparse` and `serde_json`

- **Date:** 2026-12-27
- **Decider:** product owner
- **Amends:** ADR-0003 (a program may embed a server crate), ADR-0035 (where Signal K is written)

## Context

ADR-0013 says the engine serves Signal K, so that chart apps and displays that already speak it can read
the boat. That is HTTP for discovery and resources and a WebSocket for the live stream, with JSON in both.
The project has no HTTP server, WebSocket or JSON crate of its own.

ADR-0003 puts a server in a client of the library, each client in its own crate or program, with nothing
depending on it. A server as a second program would have to repeat how the command-line tool starts an
engine, and two engines cannot share one boat's connections. ADR-0003 also says the network API is off by
default, with pairing and TLS. Signal K displays on a boat expect neither.

## Options

Libraries:

1. **`tungstenite`** (MIT or Apache-2.0) for WebSocket, **`httparse`** (MIT or Apache-2.0, already used
   by `ureq`) for request lines and headers, **`serde_json`** (MIT or Apache-2.0) for JSON. Blocking or
   non-blocking sockets, no async runtime.
2. **Write them by hand.** No new crate, but a parser of bytes from the network is where mistakes are
   costly, and reading Signal K (#70) needs a JSON parser anyway.
3. **An HTTP framework on `tokio`** (`axum`). Far more than a few clients on a boat need, and a second way
   of running threads beside ADR-0028.

What the server is:

- **A. A library crate that a program embeds.** The command-line tool starts it beside its engine.
- **B. A program of its own.** Keeps ADR-0003 as written, and repeats the tool.
- **C. Part of `engine`.** The engine would carry one client's formats.

## Decision

Option 1 and option A.

- A crate `signalk` holds the server. Of the workspace it depends on `engine-api` only. Client programs may
  depend on it; no core crate and not `engine` may.
- It writes Signal K from what `engine-api` gives it. Reading Signal K (#70) is a codec in `ingest`, as
  ADR-0035 says; what it writes does not pass through `ingest`.
- `tungstenite` with only its handshake feature, `httparse` and `serde_json` are added to
  `tools/allowed-deps.txt` with the code that uses them.
- A server that only gives data out is an **output** (ADR-0013), not the network API of ADR-0003: it has no
  operation that changes anything. It is off until the user starts it, says which addresses may connect
  when it listens beyond the computer itself, and has bounds on clients, requests and what waits for a slow
  one. A server that takes changes waits for the network API, with pairing and TLS.

## Consequences

- Whoever is allowed to connect reads the boat's position without a password, over a link that is not
  encrypted, as with the NMEA 0183 server of SPEC-0030.
- Three more crates and what they bring (`sha1`, `data-encoding`, `http`, `rand` and others).
- `tools/check-deps.py` learns the new crate.

## Revisit when

The server takes a change from a client, a boat needs TLS or a password to read, or many clients at once
cost more than one thread can carry.
