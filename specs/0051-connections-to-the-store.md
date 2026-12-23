# SPEC-0051: Connections: from a port to the data store

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0013, ADR-0014, ADR-0027, ADR-0028

## User story

As a skipper, I want to name the ports and network addresses my instruments are on and see their data, live and
with its source, so that the boat's instruments reach the app with no further setup.

## Scope

The transports (SPEC-0021, SPEC-0030), the parser and the mapping to the store (SPEC-0031) exist and are not
connected. This spec connects them, for NMEA 0183 and the own vessel (first part of #149).

| Part | Gives |
| --- | --- |
| `ingest::receive` (pure) | one received line and its connection name to the entries for the store, or why there are none; the sentences of an AIS message are joined for each connection |
| `engine::inputs` | the connection settings, their threads, and the loop that applies entries and ticks the store |
| `engine` binary | connections from the command line; prints the live values |

No dependency outside the workspace is added; `engine` depends on `transport`.

## Connections

One argument each: `name=kind:address`. After the kind may follow a gateway's format (SPEC-0065) and how late the connection is (SPEC-0074). Arguments that begin with `xdr:` say what transducers measure (SPEC-0075).

| Kind | Example |
| --- | --- |
| TCP client | `plotter=tcp:192.168.1.10:10110` |
| UDP listener | `wifi=udp:0.0.0.0:10110` |
| Serial, fixed speed or detected | `gps1=serial:/dev/ttyUSB0@4800`, `gps1=serial:/dev/ttyUSB0@auto` |
| Log file, replayed once at its recorded speed | `trip=log:/data/trip.log` |
| TCP server | `phone=listen:10110/192.168.1.0/24` (port, then the allowlist of SPEC-0030, comma separated, IPv4 and IPv6) |

A TCP server listens on every interface, since the allowlist says who may connect: over IPv4, and over IPv6
too when the allowlist has an IPv6 entry (so a system without IPv6 can still have a server). Its places are 4
(SPEC-0030's default).
A new peer takes the lowest free place.

A name is 1 to 32 ASCII letters, digits, `-` or `_`, and is used once. The order of the arguments is the order
of preference between connections (SPEC-0031, Rules). Each place of a TCP server is a connection of its own,
`name-1`, `name-2` and so on, so two devices are never one source.

## Acceptance criteria

1. **Given** a valid sentence, with or without a tag block, **then** `receive` gives the entries of
   `mapping::entries` for that connection. A bad tag block does not lose a good sentence (SPEC-0014).
2. **Given** bytes that are not UTF-8, a bad checksum, an unsupported or malformed sentence, or a sentence
   with no rows, **then** there are no entries, the reason is counted for the connection, and nothing panics
   (property test and fuzz target). An AIS sentence gives a target and no entries (SPEC-0066): it counts as used when it
   completes a message that decodes or waits for the rest of one, else as invalid. A sentence about a
   course (SPEC-0069) counts as used, also when it is void.
3. **Given** each form of the table above, **then** it parses to its settings; a repeated name, a bad name, an
   unknown kind, a missing address or speed, or a bad allowlist is refused with a message that names the
   argument, and nothing is started.
4. **Given** a TCP connection sending an RMC, **then** within 1 s the store's snapshot has the position, with
   source `nmea0183:<name>:GPRMC`, stamped with the time the line was read.
5. **Given** two connections with the same quantity, **then** the first named is selected; when it goes silent the
   second takes over, and the first returns after the failback time (tested with a manual clock).
6. **Given** a connection that cannot be opened or is lost, **then** the others keep working, it is retried
   (SPEC-0021), and its state and reason are readable from the engine.
7. **Given** a TCP server with two devices, over IPv4 or IPv6, **then** their sources are `name-1` and `name-2`, in the order they
   connected.
8. **Given** no lines at all, **then** the store is still ticked at least every 50 ms, so values age and fail over.
9. **Given** a source change, **then** the loop takes the store's events and counts them, so their queue does
   not grow.
10. **Given** lines dropped because the engine was slow, **then** the count is readable for each connection.
11. **Given** a stop, **then** every connection thread ends within 2 s.
12. **Given** the binary with a `log:` connection, **then** it prints each path with its value, unit, source and age,
    marks a stale value as stale and a fresh one that the store does not use as `not used` (SPEC-0063), and exits after the log ends.

## Design

No UI beyond the text output. The loop is one thread: it waits on the event channel for at most the tick
interval, applies what arrived, then ticks. Times come from one origin `Instant` shared with the transports. The
loop takes the time as an argument, so criteria 5, 8 and 9 are tested without sleeping.

## Budgets

The store budgets of `goals/budgets.toml` apply unchanged. No new budget; a line costs one parse and at most
eight reports.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **Settings come from the command line.** Alternative: a settings file, which needs a format and probably a
   dependency. Recommendation: the command line now; saved settings are #211. Cost if wrong: the argument
   form is replaced.
2. **Each TCP server place is its own connection.** Alternative: one name for all peers, which mixes two
   devices into one source. Cost: a source can move between `-1` and `-2` when a device reconnects.
3. **A lost connection does not void its values at once.** They go stale by their timeouts (2 to 60 s), and
   another source takes over then. Alternative: report "no valid data" for every source of the connection
   when it drops, which fails over at once but needs the engine to remember what each connection reported.
   Recommendation: timeouts. Cost if wrong: a temperature stays up to 60 s after a cable is pulled.
4. **Only NMEA 0183, only the own vessel.** NMEA 2000 lines need their mapping (#205) and AIS its own store
   entries (#212). Cost if wrong: none; both add to this loop.
5. **The ceiling on connections is what the arguments name.** No limit is set; each is one thread.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `ingest::receive::tests`, `crates/ingest/fuzz/fuzz_targets/receive.rs` | unit, property, fuzz |
| 3 | `engine::inputs::settings::tests` | table-driven |
| 4, 6, 7, 10, 11 | `crates/engine/tests/inputs.rs` | integration, loopback sockets |
| 5, 8, 9 | `engine::inputs::tests` | unit, manual clock |
| 12 | `crates/engine/tests/binary.rs` | integration |

## Out of scope

- Serial port discovery, UDP multicast, the sender's address, Android USB and Bluetooth: #210.
- Saved settings and changes while running: #211.
- NMEA 2000: #205 (SPEC-0065). AIS targets: #212 (SPEC-0066). Multi-sentence messages have no rows: GSV and TXT #255, RTE #257.
- Sending anything to a device: #150 and #206. Cautions from source changes: #127. Recording: #122.
