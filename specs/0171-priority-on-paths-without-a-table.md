# SPEC-0171: Connection priority on the paths only NMEA 2000 fills

- **Charter job:** Monitor
- **Owner:** maintainer
- **Issue:** #641
- **Decision records:** ADR-0013 (several sources with a priority order)
- **Builds on:** SPEC-0006 (the store), SPEC-0092 and SPEC-0159 (the paths), SPEC-0169 (the order)

## User story

As a sailor with two gateways that report the same tank, engine or battery, I want the `priority` of my
connections to decide which is used, as it does for depth or position.

## The problem

The paths that carry an instance a message names (`tanks.fuel.0.currentLevel`,
`propulsion.engine1.oilPressure`, `electrical.chargers.0.chargingMode`) are not in the message tables, so
the store has no list of sources for them and takes the first to speak.

## The order

For a key with no list of its own, a store with connections orders the sources by:

1. **The connection**, in the order of SPEC-0169: not late before late, then the lower `priority` number,
   then the connection's id.
2. **First arrival**, between sources of one connection. A source that belongs to no connection comes after
   those of every connection.

This is the whole order: there is no message rank and no protocol step, since only NMEA 2000 fills these
paths. A path that a sentence or an assigned transducer fills too has a list and keeps SPEC-0169.

Staleness and failback are as on every other key. A store with no connections takes sources in order of
first arrival, as before (SPEC-0006).

## Acceptance criteria

1. **Given** two connections that fill one such path, **then** the value of the lower `priority` number is
   selected, whichever spoke first and whatever the ids.
2. **Given** two connections of equal priority, **then** the lower id is selected, whichever spoke first.
3. **Given** two devices of one connection, **then** the first to speak is used until it stops.
4. **Given** the preferred connection stops, **then** the other takes over, and gives way again after the
   failback time.
5. **Given** a changed `priority`, **then** the selection follows without waiting for the failback time and
   without reopening a connection.
6. **Given** a late connection with a lower `priority` number than a live one, **then** the live one is
   selected.
7. **Given** a key with no list that holds as many sources as it can (SPEC-0082), all of a less preferred
   connection, **when** a source of a preferred one speaks, **then** it takes a place and is selected.
8. **Given** a source that belongs to no connection and one that does, **then** the one of the connection is
   selected, whichever spoke first.

## Budgets

The existing entries of the store apply (`apply`, publish). The place of a source's connection is found once,
when the source is new or the settings change.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `ingest::mapping::n2k::tests::order` | unit, manual clock |
| 6 | `engine::inputs::tests::priority` | unit |
| 7, 8 | `navcore::store::tests` | unit, manual clock |

## Out of scope

- A priority for each path or each device, set by a client: #275 is where connections become settable.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The store orders by connection when a key has no list.** The alternative is to list every possible
   path in the settings, several hundred entries built for each change of connections, which SPEC-0092
   rejected (decision 3). Recommendation: in the store, one rule for every such path, so a path added later
   needs nothing. Cost if wrong: a few lines in `navcore`.
2. **Equal priorities go by the id, no longer by who spoke first.** This is the order of the other paths
   (SPEC-0169, rule 4), so two gateways left at 100 give the same choice after every start. The alternative
   keeps first arrival between connections of equal priority. Cost if wrong: one key.
3. **Devices of one connection stay in order of arrival.** `priority` is a setting of a connection, so it
   says nothing between two devices on one bus. The alternative, the lower address first, is stable across
   starts, but an address can change when a device claims it again. Recommendation: arrival. Cost if wrong:
   of two devices on one bus reporting one tank, which is used can differ from one start to the next, until
   #275 makes it settable.
