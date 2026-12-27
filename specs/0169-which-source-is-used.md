# SPEC-0169: Which source of a value is used

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0013 (several sources with a priority order)
- **Builds on:** SPEC-0031, SPEC-0064 (the message tables), SPEC-0077 (connections and `priority`)

## User story

As a sailor with old instruments on NMEA 0183 and new ones on NMEA 2000, I want the `priority` I give a
connection to decide which instrument is used, so that no protocol wins over my choice.

## The order

For each path of the message tables, the sources are ordered by these, each deciding only when the ones
before it are equal:

1. **The connection's priority.** A connection that is not late before one that is (SPEC-0074), then the
   lower `priority` number.
2. **The message's rank** in the tables of SPEC-0031 and SPEC-0064, the same scale for both protocols. An
   assigned transducer (SPEC-0075) has the last rank there is.
3. **The protocol:** NMEA 2000 before NMEA 0183.
4. **The connection's id.**

Staleness, failback, the paths that follow the position (SPEC-0063) and computed sources are unchanged: a
source that is stale or has no valid data gives way to the next, computed true wind comes after every
instrument (SPEC-0098), and the magnetic model comes before or after them all as set (SPEC-0148).

What is ordered by connection alone stays so: AIS targets, another device's course and the own MMSI follow
`priority`, then id (SPEC-0085).

## Relaying

Because an NMEA 2000 source can now come before the NMEA 0183 one it was copied from, a value that the
engine relays to NMEA 2000 must not be taken back from NMEA 2000 on any connection: two gateways, or a
multiplexer that carries the bus in sentences (SPEC-0094), may be on one bus (SPEC-0160, criterion 5). So
for criterion 6 of SPEC-0160, what any NMEA 2000 source says of a path just written to a gateway is the
engine's own.

## Acceptance criteria

1. **Given** an NMEA 2000 connection and an NMEA 0183 one with the lower `priority` number, both filling a
   path, **then** the value of the lower number is selected, whatever the message types; and the same with
   the protocols swapped.
2. **Given** equal priorities and messages of different rank, **then** the better rank is selected, whatever
   the protocol and the ids.
3. **Given** equal priorities and messages of equal rank, **then** the NMEA 2000 value is selected, whatever
   the ids.
4. **Given** equal priority, rank and protocol, **then** the lower id is selected.
5. **Given** a late connection with a lower `priority` number and a better message rank than a live one,
   **then** the live one is selected.
6. **Given** the preferred source stops, **then** the next one takes over, and gives way again after the
   failback time.
7. **Given** a changed `priority`, **then** the selection follows without reopening a connection.
8. **Given** a path relayed to a gateway connection, **then** what an NMEA 2000 source of another
   connection says of it in the next 3 s is not taken.

## Budgets

No new entry. The order is built only when the connections change.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4, 6 | `ingest::mapping::tests` | unit, manual clock |
| 5, 7, 8 | `engine::inputs::tests` | unit |

## Out of scope

- A priority for each path or each device, set by a client: #275 is where connections become settable.
- Paths that only NMEA 2000 fills (engines, tanks, batteries) have no source order yet: #641.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Priority, then rank, then protocol.** The alternative is rank first, then priority, which keeps a GGA
   ahead of a GLL on a preferred connection, but lets a connection the skipper put last win. Cost if wrong:
   on a preferred connection a poorer message (a GLL) is used instead of a richer one (a GGA) elsewhere.
2. **With no priorities set, all connections have 100**, so rank and then NMEA 2000 decide, not the id. The
   alternative, the id before the rank, would make a file name decide the protocol. Cost if wrong: one key.
3. **Ranks of the two protocols are compared as one scale.** Each table numbers its own messages from 1, so
   a GGA (1) comes before a 129025 (2). The alternative is one hand-made table for both. Cost if wrong: some
   numbers in the tables.
4. **A converted copy can still win.** A box that converts NMEA 0183 to NMEA 2000 now gives a copy that comes
   before the original at equal priority, and one that converts the other way wins when its sentence has the
   better rank. The engine cannot tell a copy from a sensor. The remedy is `priority`.
5. **An assigned transducer on a preferred connection comes before the messages of a less preferred one.** It
   was after all of them (SPEC-0075). The alternative keeps that exception, against the rule that `priority`
   decides. Cost if wrong: one key.
6. **An NMEA 2000 value is ignored for 3 s after the same path was relayed to any gateway.** A second bus with
   its own sensor for that path is not read while the relay runs. The alternative is a setting that says which
   gateways share a bus. Cost if wrong: that sensor is not a fallback while relaying.
