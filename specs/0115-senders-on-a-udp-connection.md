# SPEC-0115: Two senders on one UDP connection stay two sources

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0028

## User story

As a skipper whose instruments broadcast to one UDP port, I want two devices that call themselves by the same
talker to be two sources, so that the position does not jump between two receivers and one of them cannot spoil
what the other says.

## The problem

A line carries no sender address (SPEC-0021, Decision 7). Two receivers that both send `GPRMC` to port 10110
become the source `nmea0183:wifi:GPRMC`: the last line wins, the parts of their multi-sentence messages
interleave, and a receiver that says it is not measuring withholds the other's sentences (SPEC-0073). Two
NMEA 2000 gateways on one port are worse: their device addresses and fast-packet frames are mixed.

## Rules

- A line received over UDP carries the sender's IP address. The port is not part of it. Lines from TCP,
  serial ports and logs carry none, and nothing changes for them.
- Each sender of a connection is read on its own, for both NMEA 0183 and gateway formats: the assembly of
  messages (multi-sentence and fast packet), what is withheld as not measured (SPEC-0073), device names
  (SPEC-0081) and what completes a course (SPEC-0085) are never shared between senders.
- The first sender has the **plain name**, the one used today (`nmea0183:wifi:GPRMC`). Each further sender's
  sources have its address before the last part (`nmea0183:wifi:10-0-0-7/GPRMC`,
  `nmea2000:wifi:10-0-0-7/35:129025`), with `.` and `:` in the address written as `-`.
- A sender keeps its name while it is remembered. A new address takes the plain name when the sender that had
  it has been silent for **60 s**, so one device whose address changed goes on under the same name.
- Each sender is a device of its own: the figures about a fix follow the position to the same sender
  (SPEC-0063). So are the engine and transmission warnings (SPEC-0112) and the alerts of other devices
  (SPEC-0111): what one sender says neither ends nor takes over what another raised.
- The order of sources does not change: by rank, then connection (SPEC-0031). Senders of one connection that
  tie are taken in order of first arrival, and the store fails over between them as between any two sources.
- A connection remembers at most **8** senders. A further one takes the place of the sender that has been
  silent longest, if that is 60 s or more; otherwise its lines are dropped and counted.
- A further sender whose place is taken, and every sender of a removed connection, have their values taken
  out as no longer live (SPEC-0077). The plain name is not taken out when it is handed on: its sender has been
  silent for 60 s, so its values are stale already, and the name goes on.

## Acceptance criteria

1. **Given** datagrams from two addresses on one UDP connection, **then** each line carries its sender's
   address; **given** TCP, serial or log input, **then** a line carries none.
2. **Given** one sender, **then** its sources are named as today.
3. **Given** two senders of `GPRMC`, **then** there are two sources, the first heard is selected, and when it
   is silent past the timeout the second is selected.
4. **Given** the parts of an AIS message or of a fast packet from two senders, interleaved, **then** both
   messages are read whole.
5. **Given** a GGA of quality 8 from one sender, **then** the other sender's RMC is used.
6. **Given** two NMEA 2000 gateways whose devices have the same bus address, **then** they are two sources, and
   an address claim from one does not rename the other's.
7. **Given** a position from one sender, **then** the satellites and dilution selected are from that sender.
8. **Given** a sender silent for 60 s, **when** a new address speaks, **then** it has the plain name; before
   60 s it has a tagged one.
9. **Given** 8 remembered senders, **when** a ninth speaks, **then** its line is dropped and counted if all 8
   spoke within 60 s, and otherwise it replaces the longest silent one, whose values are withdrawn.
10. **Given** a removed connection, **then** the values of all its senders are withdrawn.
11. **Given** two gateways on one port with an engine, or an alerting device, each at one bus address, **when** one
    says its warning or alert is over, or a device of one is renamed and the other speaks, **then** the other's warning is unchanged.
12. **Given** any addresses, lines and times, **then** nothing panics and no more than 8 senders are kept
    (property test).

## Design

No UI. `transport` gives the address with each line; `ingest::receive` holds one reader for each sender,
pure and bounded; `engine` passes the address through, and the lines dropped for want of room are a count of
the connection in `engine-api` (`crowded`). No new dependency.

## Budgets

None measured. The added work for a line is a search of at most 8 entries.

## Changes to merged specs

The pull request that implements this points SPEC-0021 (Decision 7) and SPEC-0090 (Decision 2) here.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only further senders are named by their address.** Alternative: every UDP source carries its address,
   which is the same after every restart. But then almost every boat, with one sender, sees its source names
   change when its router hands out a new address. With the rule here, which of two senders is plain depends
   on which is heard first after a start. Recommendation: as written. Cost if wrong: a choice of source saved
   by name, once there is one, could follow the other device; source names would have to change then.
2. **A sender is an IP address, without the port.** Alternative: address and port, which tells two programs on
   one computer apart, but a program or gateway that opens a new socket for each datagram or after a restart
   looks like a new sender. Cost if wrong: two programs on one computer stay one source, as today.
3. **8 senders and 60 s.** A boat has rarely more than three or four talking devices; 8 leaves room and bounds
   memory against a flood of forged addresses. 60 s is the longest timeout in the table of SPEC-0031, so the old
   sender's values have gone stale before its name is used again. A network with more than 8 senders on a port
   loses the later ones, visibly in the count; the limit is one constant.
4. **Always on, with no setting.** Alternative: a connection field that merges senders, for a device that
   sends from two addresses at once (IPv4 and IPv6, or two network cards). Such a device shows as two sources
   with the same data, which does no harm to what is shown. Recommendation: no setting until a real case.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `transport::udp::tests`, `transport::tcp::tests` | loopback sockets |
| 2, 3, 7 | `ingest::receive::senders::tests`, with the store | unit, integration |
| 4 to 6, 8, 9 | `ingest::receive::senders::tests` | unit |
| 10 | `engine::inputs::tests` | integration |
| 11 | `engine::inputs::tests` | integration |
| 12 | `ingest::receive::senders::tests` and the fuzz target `senders` | property, fuzz |

## Out of scope

- Android USB serial and Bluetooth endpoints: #421.
- Keeping the sender in a `candump` recording, and of a line that has a tag block of its own: #933.
- Showing a sender's address on a settings or diagnostics page: a head's spec.
