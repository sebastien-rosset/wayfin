# SPEC-0021: NMEA 0183 transports: TCP, UDP, serial ports and log files

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0016, ADR-0023, ADR-0025, ADR-0028

## User story

As a sailor, I want the engine to read my boat's NMEA 0183 from a serial port, a Wi-Fi gateway or a
recorded log, to find the right serial speed itself, and to take the connection up again when a cable
is pulled or a router restarts, so that the chartplotter shows live data without a settings page, and
shows nothing as live when the data stopped.

## Coverage goal

The I/O half of #71, on top of the pure logic of SPEC-0020: a connection reads bytes, frames them, and
reports what it did as events. Four kinds of endpoint, one loop:

1. **TCP client** (a gateway, another plotter, `socat`).
2. **UDP listener** (broadcasts on the boat's network).
3. **Serial port**, at a given speed or with the speed detected.
4. **Log file**, replayed at a speed ratio, with its bad input.

Not part of it, tracked in #149 (Out of scope): feeding the events to the engine (decoding and the
store), a TCP server mode, port discovery, UDP multicast and sender addresses, endpoints for Android and
iOS, and writing to a connection (outputs, SPEC-0022).

## Scope

A new crate `transport` (ADR-0028), depending on `ingest` only. It owns threads, sockets and the serial
port; every decision about a stream is SPEC-0020's, and this crate calls it. One standard thread per
connection, blocking reads that time out every `poll` (100 ms), no async runtime.

Events go to a bounded channel the caller owns:

- `Event::Line { connection, at, bytes }`: one line, as `LineFramer` hands it over (SPEC-0020), stamped
  with the time it was read, counted from an origin the caller passes (`Instant`), so lines of several
  connections order. The caller splits a tag block off, validates and parses (SPEC-0002, SPEC-0005,
  SPEC-0014).
- `Event::State { connection, at, state }`: `Connecting`, `Connected`, `Locked(baud)`, `NoSignal`,
  `Disconnected(reason)` and `Ended`.

## Acceptance criteria

All with a loopback socket, a pseudo-terminal or a fake endpoint, never real hardware.

1. **Given** a TCP server that sends sentences in pieces, **then** whole lines arrive in order as
   `Line` events with the connection id and a time that never goes down, after `Connecting` and
   `Connected`.
2. **Given** the server closes the connection, **then** `Disconnected(Closed)` is reported, the connection is
   opened again after the back-off of the policy, and lines resume.
3. **Given** a server that refuses the connection, **then** each failure is `Disconnected(OpenFailed)`,
   the retries follow the back-off (the gaps grow), and nothing else is reported.
4. **Given** a server that accepts and sends nothing for the policy's `silence_timeout`, **then**
   `Disconnected(Silent)` is reported and the connection is opened again.
5. **Given** UDP datagrams, **then** each gives its lines; a last line with no end is delivered at the end of its
   datagram (and is not joined to the next datagram), two sentences in one datagram give two lines, an empty
   datagram gives nothing and noise gives nothing.
6. **Given** a serial port at a fixed speed (a pseudo-terminal pair on Unix), **then** lines arrive, and opening a
   port that does not exist is `Disconnected(OpenFailed)` and is retried.
7. **Given** a serial port with the speed detected (a fake port that gives noise at every speed but 38400),
   **then** the port is opened at 4800, set to 38400, `Locked(38400)` is reported, lines arrive only after it
   (the sentences the lock used are not among them), and after a loss the port is opened again at 38400.
8. **Given** a serial port that stays silent, **then** the speeds are tried in turn and `NoSignal` is reported once
   per cycle.
9. **Given** a log file, **then** at `Speed::Unpaced` every line of it is delivered in order and exactly (bad
   checksums, noise and overlong lines, as the framer treats them live), then `Ended`, and the thread ends; at a
   ratio, lines are not delivered before their time.
10. **Given** `stop` (or dropping the handle), **then** the thread ends within one second, also while it waits
    in a read, in a back-off or in a send to a full channel. The exception is a TCP connect in progress
    (at most 3 s) or a name being resolved, which the standard library cannot interrupt (Decision 5).
11. **Given** a consumer that does not read and a channel that is full, **then** the reader keeps reading, lines
    are dropped and counted in `Stats::dropped`, `State` events are not dropped (they wait for room), and
    `stop` still works. While a state event waits for room the thread reads nothing (a change of state is
    rare, and the bytes wait in the kernel's buffer); lines already queued stay in order.
12. **Given** a receiver that is gone, **then** the thread ends at its next event, a line or a state, and at
    the latest when `stop` is called or the handle is dropped (Decision 9).
13. **Given** `Stats`, **then** it counts the bytes read, the lines delivered and dropped, and carries the
    framer's counters (SPEC-0020).
14. **Given** `Config::tcp()`, `udp()`, `serial(mode)` and `log()`, **then** they carry the numbers of Decision 5.
15. **Mutation score** of the new code is at least 0.85 (ADR-0025).
16. **Given** a log file of any size, **then** it is read as it is replayed, never whole: opening it takes no
    time or memory in proportion to its size (a 2 GiB file whose first lines are good gives them at once),
    the memory held is the read buffer (8 KiB) and the start of the line being placed (1 024 bytes), and
    the bytes delivered are those of the file, each non-empty line (ended by `CR`, `LF` or the end of the
    file) followed by `CR LF`, however long the line (a line longer than 1 024 bytes is passed on in pieces,
    so the framer sees what it would have seen from a port). Lines are placed by `Timeline` (SPEC-0020,
    criterion 32), the first 1 024 bytes of a line deciding its time. A directory is refused with
    `InvalidInput`; a read error ends the connection as `ReadFailed` (Decision 10).
17. **Given** an open serial port whose speed is changed, **then** what had arrived at the old speed is
    dropped, so that it does not count against the new one. A driver that cannot drop it is no error.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The I/O is a new crate, `transport`, and serial ports use `serialport`** (ADR-0028; read it for the
   options, which include keeping it in `ingest` as #71 says). Cost if wrong: moving files and one
   dependency.
2. **A slow consumer loses lines; it never stalls the reader, and it never loses a state.** The channel is
   bounded and the caller sets the bound (the engine will use 1024, about 17 s of a 60-line-a-second port, or
   one second of ten of them); a full channel drops the line and counts it. Alternatives: block the reader
   (the kernel then drops bytes of a serial port or TCP window with no count, and a UDP socket loses
   datagrams; the data is lost anyway but silently, and the thread cannot stop), or an unbounded channel
   (memory grows without limit when the consumer hangs, on a Raspberry Pi). A `State` event waits for room,
   checking `stop`, because a missing `Disconnected` would let the engine show old data as live. Cost if wrong:
   the counter is the only evidence of loss; a later change to blocking is one line.
3. **Only whole, locked lines are delivered.** On a detected port the lines are held back until `Locked`, and the
   sentences the lock used are not delivered (SPEC-0020, Decision 4). Cost: about three sentences once per
   connection.
4. **A UDP datagram is a unit of framing.** The framer is flushed at the end of each datagram, so a sender's
   missing line end never glues two datagrams together. The read buffer is 4096 bytes; a larger datagram is
   cut and its tail is lost (the largest UDP payload on Ethernet is 1472 bytes, so none is, short of
   jumbo frames). One framer serves all senders; lines of different senders do not mix because of the flush.
5. **The numbers.** `poll` is 100 ms: a thread wakes ten times a second when idle (ten connections, a hundred
   wake-ups a second, negligible on a Raspberry Pi and small on a tablet), stop takes at most about a tenth of a
   second and silence is judged to a tenth of a second; 500 ms would cut the wake-ups by five and make a stop
   wait half a second. `Config::tcp()` has a silence timeout of 10 s (SPEC-0020, Decision 6), TCP connects time out
   after 3 s (long enough for a Wi-Fi gateway that is waking up, short enough that a dead address is retried at
   the pace of the back-off), `udp()` and a fixed-speed `serial` have none (a quiet bus is normal), and a
   detected-speed `serial` has 30 s, so a device whose speed was changed is found again: the port is reopened
   and detection starts with the last speed. A replay's `log()` has none. Reads time out after 100 ms on every endpoint, which is also the
   step of the loop's own waits. 30 s is long enough for the quietest
   AIS-only talker to send one message and short enough that a user who changed a setting waits half a minute at
   most.
6. **TCP is client only.** A device that connects to the engine needs a listener, a decision about who may
   connect (a boat's network is not trusted, ADR-0013) and a port to open; that is its own spec (#149).
7. **Sender addresses are not recorded.** `Line` has the connection id and no address. Alternative: add
   `from: Option<SocketAddr>` for UDP. Trade-off: one more field everywhere against telling two talkers on one
   broadcast port apart; nothing needs it yet. Cost if wrong: one field.
8. **Thread per connection, not a pool.** At ten connections the cost is a few megabytes of stack
   (ten threads of 2 MiB virtual, a few kilobytes resident); the simplicity is the point (ADR-0028).
9. **A gone receiver is noticed at the next event, not before.** The standard library's channel has no way
   to ask whether the receiver is alive: only a send fails. A connection that is quiet (a fixed-speed port with
   nothing on the bus, a UDP socket) therefore lives on until it has something to send, or until `stop`.
   Alternatives: a heartbeat event (every consumer would have to ignore it, and it would hide the silence
   that `Silent` reports), or a channel crate with an `is_disconnected` check (a dependency, ADR-0028, for a
   case in which the owner of the receiver also owns the `Handle` and drops both). Cost if wrong: an
   idle thread and its socket or port stay open until the handle is dropped.
10. **A log is streamed.** `LogFile` reads the file through a buffer and places each line with `Timeline`
    when it reaches it; nothing is kept of the lines already delivered. A first version read the file whole
    (limit 64 MiB, two to three times the file in memory) and refused what was larger, which would have
    refused a day of a busy boat's recording and a three-week one many times over; this replaces it. The
    numbers: a read buffer of 8 KiB (the standard buffer; a larger one saves system calls and gains nothing
    at a hundred lines a second), and 1 024 bytes of a line held to find its time, twice the framer's longest
    line (512) and six times the longest tag block (160, SPEC-0014): a line that long is noise,
    and what follows the first 1 024 bytes is passed on without being looked at. Alternatives:
    keep the whole-file read with a limit (rejected above); memory-map the file (a dependency, and `unsafe`,
    which the project denies). What it costs: a read error in the middle of a log ends the connection as
    `ReadFailed` and the connection is opened again from the start, as a reconnection of a serial port
    would be; a log on a disk that fails replays from the top until it is stopped. Recommendation: as written. The
    recording format of ADR-0016 may need a reader of its own (#148). Cost if wrong: a replay that restarts after a read error instead of ending.

## Design

No UI. Public types: `Endpoint`, `Kind`, `BaudMode`, `Config`, `Event`, `State`, `Reason`, `Stats`, `Handle`,
`spawn`, and the endpoints `Tcp`, `Udp`, `Serial` and `LogFile`.

## Budgets

None of `goals/budgets.toml` applies yet. Lines are stamped when read, so the delay a consumer adds shows in
the age of the data, not in `at`.

## Tests

See `crates/transport/src/*/tests.rs`. Network tests use `127.0.0.1` with port 0; the serial test uses a
pseudo-terminal pair and runs on Unix only; the speed-detection tests use a fake port. Waiting is done with
`recv_timeout` on the event channel, never with a fixed sleep.

| Criterion | Test module |
| --- | --- |
| 1 to 4 | `tcp::tests` |
| 5 | `udp::tests` |
| 6, 17 | `serial::tests` |
| 7, 8 | `connection::tests` (a fake endpoint) |
| 9, 16 | `file::tests` |
| 10 to 13 | `connection::tests` |
| 14 | `connection::tests` |

## Out of scope

Tracked together in #149 (and, for the serial flush and the other review follow-ups, #151):

- Feeding `Line` events to the engine (tag split, validate, parse, the store), and the configuration of
  connections in the headless engine.
- A TCP server mode, port discovery, UDP multicast and sender addresses.
- Endpoints for Android USB serial and for Bluetooth.
- Writing to a connection: SPEC-0022.

## Sources

Public references only (ADR-0026).

- The `serialport` crate's documentation (docs.rs): opening a port, setting the speed and timeout, the
  pseudo-terminal pair for tests.
- The Rust standard library's documentation of `TcpStream`, `UdpSocket` and `Read`: timeouts report
  `WouldBlock` on Unix and `TimedOut` on Windows, so both are treated as "nothing yet".
- The rest is this project's own design and is argued above.
