# ADR-0036: What TCP holds back is bounded through the `socket2` crate

- **Date:** 2026-12-26
- **Decider:** product owner

## Context

The engine writes autopilot sentences to a TCP connection (SPEC-0144). The app never writes one late, but
the operating system keeps what was written until the other end has acknowledged it. A Wi-Fi gateway that
drops off or stops reading leaves sentences in that buffer, and the system can deliver them when the link
returns, also after the app has closed the socket (#536). An autopilot then gets an old course, which
ADR-0013 rule 4 forbids in spirit: stale input stops output.

The standard library cannot set the size of the send buffer, close a connection by discarding what it
holds (`set_linger` is unstable), or limit how long data may go unacknowledged.

## Options

1. **`socket2` directly** (MIT or Apache-2.0, by the Rust project's networking maintainers). Safe calls for
   the three settings. Already in the build on Linux, through `socketcan` (ADR-0034); on macOS and Windows
   it is new and brings `libc` or `windows-sys`.
2. **`libc` and our own socket options.** `unsafe` blocks, and `transport` on the unsafe allowlist.
3. **No autopilot output over TCP,** only over a serial port, where the buffer is already bounded. No
   dependency, and no autopilot behind a Wi-Fi gateway, which is a common way to connect one.
4. **Accept the risk and say so in the app.** No code. The skipper cannot judge or see it.

## Decision

Option 1. `socket2` is used only by `transport`, for the sockets of TCP connections that can be written to:

- a small send buffer, so that little can wait;
- on closing, discard what is unsent (linger of zero) instead of delivering it later;
- on Linux, a limit on how long sent data may go unacknowledged, after which the system drops the
  connection (`TCP_USER_TIMEOUT`, which needs the crate's `all` feature).

The numbers, and the test that shows how late a sentence can still arrive, belong to the spec that
implements this (#536). It is added to `tools/allowed-deps.txt` with that code. No autopilot output can be
switched on for a TCP connection before it.

## Consequences

- One more direct dependency, with no `unsafe` of ours.
- On macOS and Windows there is no acknowledgement limit in the first version, so the bound there is
  weaker: what fits the send buffer. The spec states it, and the app is not released for those platforms
  with TCP output on the strength of the Linux test.
- A gateway that is slow to acknowledge is dropped and reconnected on Linux. Input pauses for the time the
  reconnection takes.

## Revisit when

The standard library gains these settings, or a test on real gateways shows that the limits drop good
connections.
