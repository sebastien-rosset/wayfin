# SPEC-0063: The quality of a fix comes from the receiver of the position

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper with two GPS receivers, I want the fix quality on the screen to be that of the receiver whose
position I am looking at, so that I never read "no GPS" beside a good position, or a good fix beside a
position that comes from somewhere else.

## Coverage goal

The store selects a source for each path on its own (SPEC-0006). For most paths that is right: a heading and a
depth come from different devices. The values under `navigation.gnss` are different, because they say something
about one fix. Today the first receiver can lose its satellites, the position moves to the second, and
`methodQuality` still shows the first one's `no GPS` (#220). This spec lets a path follow another one.

## The paths that follow `navigation.position`

`navigation.gnss.` followed by: `methodQuality`, `integrity`, `satellites`, `horizontalDilution`,
`positionDilution`, `antennaAltitude`, `geoidalSeparation`, `differentialAge`, `differentialReference`.

Speed and course over the ground do not follow: they are quantities of their own, and a receiver that sends
only them is a good source of them.

## Rules

- **Device.** A source belongs to a device. For NMEA 0183 the device is the connection (`nmea0183:gps1`), so the
  GGA, RMC and GSA on one connection are one device, whatever their talkers.
- **Following.** While the position has a selected source, a following path selects only among the sources of the
  same device, by its usual ranks. If that device has no usable value for it, the path has no value. A value of
  another device is never used in its place.
- **At once.** When the position moves to another device, the following paths move in the same tick, with no
  failback time, so no snapshot holds a position of one device and a quality of another.
- **No position.** While the position has no selected source, a following path selects as any path does. The words
  then say why there is no position (`no GPS`), and there is nothing they could contradict.

## Acceptance criteria

Two receivers, `gps1` (preferred) and `gps2`, on a store built by `store_config`, with a manual clock.

1. **Given** both send a GGA with a good fix, **then** the position and every following path come from `gps1`.
2. **Given** `gps1` then sends quality 0, **when** the store ticks, **then** in that same snapshot the position is that
   of `gps2` and `methodQuality` is `GNSS Fix` from `gps2`, not `no GPS`.
3. **Given** `gps1` recovers, **then** the position returns after the failback time and the following paths return in
   that same tick, not before and not after.
4. **Given** the position is from `gps2`, which sends no HDOP, **then** `horizontalDilution` has no value, although
   `gps1` sends one; the reading of `gps1` stays listed in `Snapshot::sources`.
5. **Given** the position of a device comes from its RMC after its GGA goes silent, **then** the following paths take the
   values of that same device by rank.
6. **Given** neither receiver has a fix, **then** the position has no value and `methodQuality` is `no GPS` with its
   source.
7. **Given** any sequence of reports and ticks, **then** no snapshot has a selected position of one device and a selected
   value of a following path of another (property test).
8. **Given** a following path moves because the position moved, **then** its `SourceChanged` event has the reason
   `Followed`, so that the alert manager (#127) can raise one caution for the failover and not ten.
9. **Given** a path that follows a path that itself follows another, or itself, **then** building the configuration is an
   error.
10. **Given** a store with no following paths, **then** it behaves as before: the tests of SPEC-0006 pass unchanged.
11. **Given** the benchmark of SPEC-0006 with 9 of its keys following another, **then** its budgets still hold.

## Design

No UI. In `navcore::store`:

- `SourceId` keeps the device it belongs to: `SourceId::of_device(device, part)` names the source `device:part`.
  `SourceId::new(name)` is a device of its own, as today. Two ids are equal when their names are.
- `Config::with_following(key, leader)` records that a key follows another (criterion 9).
- `Store::tick` looks at the keys that others follow first, then at the rest, in the same order on every run
  (SPEC-0006, criterion 5).

In `ingest::mapping`, the nine paths are marked in the table of rows, and `store_config` sets them.

## Budgets

`goals/budgets.toml`, `[store]`, unchanged (criterion 11).

## Changes to merged specs

The implementation pull request edits these with the code:

- SPEC-0006: following paths, and the reason `Followed`.
- SPEC-0031: a "follows" mark on the nine paths.
- SPEC-0053: #220 is no longer out of scope.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The store enforces it, not each reader.** Alternative: a reader looks up the source of the position and searches
   the readings of the other paths for the same device. Trade-off: that needs no change in the store, but every head,
   plugin and alarm must remember to do it, and the one that forgets shows the wrong word. Recommendation: the store.
   Cost if wrong: one more rule in the selection, which every later change to it must respect.
2. **No value rather than another receiver's.** When the position's receiver does not send a figure, the path is empty.
   Alternative: show the other receiver's with its source. Trade-off: a boat whose preferred receiver sends few
   sentences sees fewer figures, against a dilution or a word that describes a fix nobody is looking at.
   Recommendation: no value. Cost if wrong: one condition.
3. **All nine paths follow, not only the two of #220.** The satellites, dilutions and altitude mislead in the same way.
   Alternative: only `methodQuality` and `integrity`. Cost if wrong: a mark removed from a row.
4. **A device is a connection.** Two receivers behind one multiplexer are one device, and their values can still mix.
   Alternative: the connection and the talker, which splits a receiver that sends `GNRMC` with `GPGSA` and `GLGSA`, as
   most do. Recommendation: the connection. Cost if wrong: such a boat sees what it sees today.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `ingest::mapping::tests` | unit, manual clock |
| 7 | `navcore::store::tests` | property |
| 8, 9, 10 | `navcore::store::tests` | unit |
| 11 | `crates/navcore/benches/store.rs` | benchmark |

## Out of scope

- A receiver that contradicts itself (a GGA that says `no GPS` or simulated beside a valid RMC): #174.
- The same paths from NMEA 2000, whose device is the sender on the bus: #205.
- Telling the crew about the failover: #127.

## Sources

None needed: this is the project's own selection rule. The paths are those of SPEC-0031 and SPEC-0053.
