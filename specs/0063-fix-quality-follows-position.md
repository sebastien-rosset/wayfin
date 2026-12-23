# SPEC-0063: The quality of a fix comes from the receiver of the position

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper with two GPS receivers, I want the fix quality on the screen to be that of the receiver whose
position I am looking at, so that I never read one receiver's "no GPS" beside the other's good position, or
one receiver's good fix beside the other's position.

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

- **Device.** A source belongs to a device. For NMEA 0183 the device is the connection (`nmea0183:gps1:`), so the
  GGA, RMC and GSA on one connection are one device, whatever their talkers.
- **Following.** While the position has a selected source, a following path selects only among the sources of the
  same device, by its usual ranks. If that device has no usable value for it, the path has no value. A value of
  another device is never used in its place.
- **At once.** When the position moves to another device, the following paths move in the same tick, with no
  failback time, so no snapshot holds a position of one device and a quality of another. Within one device the
  timeouts and the failback time of each path apply as usual.
- **No position.** While the position has no selected source, a following path selects as any path does. The word
  shown is then usually the reason there is no position (`no GPS`).
- **The position itself** is selected as today: by sentence type first, then by the order of the connections
  (SPEC-0031). A preferred receiver is preferred only between sentences of the same type.

## Acceptance criteria

Two receivers, `gps1` (listed first) and `gps2`, on a store built by `store_config`, with a manual clock. Unless a
criterion says otherwise, each sends GGA, GNS, GSA and RMC once a second with a good fix and every field filled.

1. **Given** both have a fix, **then** the position and the nine following paths come from `gps1`.
2. **Given** `gps1` then sends a GGA of quality 0 and voids its other sentences, **when** the store ticks, **then** in that
   same tick the position is that of `gps2` and `methodQuality` is `GNSS Fix` from `gps2`, not `no GPS`.
3. **Given** `gps1` recovers, **then** the position returns after the failback time, and every following path for which
   `gps1` has a usable value returns in that same tick, whether that value was usable all along (`no GPS` became
   `GNSS Fix`) or came back with the fix.
4. **Given** the position is from `gps2`, which sends no HDOP, **then** `horizontalDilution` has no selected value,
   although `gps1` sends one, and the reading of `gps1` stays listed in `Snapshot::sources`.
5. **Given** only `gps1` sends, and its GGA and GNS stop while its RMC continues, **then** after 5 s the position and
   `methodQuality` come from the RMC, and after 10 s the satellites, the horizontal dilution, the altitude and the geoid
   separation, which an RMC does not have, have no value.
6. **Given** both send a GGA of quality 0 and void their other sentences, **then** the position has no value and
   `methodQuality` is `no GPS` with its source.
7. **Given** any sequence of reports and ticks, **then** no snapshot has a selected position of one device and a selected
   value of a following path of another (property test, and an assertion in the fuzz target of the store).
8. **Given** the device of the position changed in a tick, to another or to none, **then** each following path whose
   selection changed in that tick has the reason `Followed` in its `SourceChanged` event, also when its own source
   failed at the same time, when it had no value before and when it has none after. In any other tick the reasons are
   those of SPEC-0006. An alert (#127) can then leave out the events that only repeat that the position moved.
9. **Given** a key that follows itself, a key that follows a follower, or a leader that is made to follow, in whichever
   order the calls are made, **then** the call returns an error and the configuration is not built. A second call for the
   same key replaces its leader.
10. **Given** a store with no following paths, **then** it behaves as before: the tests of SPEC-0006 pass unchanged.
11. **Given** the benchmark of the store with a second device on ten of its keys, nine of them following the tenth,
    **then** its figures stay within `[store]` of `goals/budgets.toml`. The implementation pull request reports them before
    and after, with the machine they were measured on.
12. **Given** the engine binary and a path whose newest reading is fresh but not selected, **then** the line ends with
    `not used`, not `stale`: `gps1`'s `no GPS` beside the position of `gps2` is never printed as if it described it.
13. **Given** the table of the mapping, **then** every path under `navigation.gnss` follows the position (a test over the
    table, so that a path added later, by NMEA 2000 for example, cannot be forgotten).
14. **Given** `store_config` with no connections, **then** nothing follows: without connections there are no devices, and
    sources are taken in order of arrival as in SPEC-0031. (Added while implementing.)

## Design

No UI. In `navcore::store`:

- `Config::with_devices(prefixes)` lists the devices, each as the start of the names of its sources. A source belongs to
  the longest prefix that its name starts with, and a source with none is a device of its own. The store works this out
  once, when it first sees the source. `SourceId` stays a name.
- `Config::with_following(key, leader)` returns a `Result`, with a new error `InvalidFollowing` (criterion 9).
- `Store::tick` selects for the keys that others follow first, then for the rest, each group in the order of the keys. Two
  runs still give the same events in the same order (SPEC-0006, criterion 5), but those of the position now come first.
- `ChangeReason` gains `Followed`.

In `ingest::mapping`, a list names the nine paths, once per path and not per row, and `store_config` sets them and the
devices. The list is a constant that criterion 13 checks, so `store_config` still returns a plain `Config`.

In `engine::report`, the mark `not used` (criterion 12).

## Budgets

`goals/budgets.toml`, `[store]`, unchanged (criterion 11).

## Changes to merged specs

The implementation pull request edits these with the code:

- SPEC-0006: following paths, and the reason `Followed`.
- SPEC-0031: a "follows" mark on the nine paths.
- SPEC-0051: the mark `not used` in criterion 12.
- SPEC-0053: #220 is no longer out of scope.

The benchmark compares its publish time with 500 µs, while the budget is 1000 µs. The same pull request corrects it.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The store enforces it, not each reader.** Alternative: a reader looks up the source of the position and searches
   the readings of the other paths for the same device. Trade-off: that needs no change in the store, but every head,
   plugin and alarm must remember to do it, and the one that forgets shows the wrong word. Recommendation: the store.
   ADR-0013 gives each path its own priority order; a following path keeps its order, and only the sources it may choose
   from are narrowed, so I read this as within the ADR. If you do not, the ADR needs a line first. Cost if wrong: one
   more rule in the selection, which every later change to it must respect.
2. **A device is a prefix of the source's name, listed in the configuration.** Alternative: a device field inside
   `SourceId`. Trade-off: the field is explicit, but an id rebuilt from its name (a recording, a replay) would lose it and
   silently stop following. Recommendation: the prefix. Cost if wrong: a change to the store's public API.
3. **For NMEA 0183 the device is the connection.** Two receivers behind one multiplexer are one device, and their values
   can still mix, as today. One receiver wired to two connections is two devices, so a figure sent on only one of them can
   go empty. Alternative: the connection and the talker, which would split a receiver that sends `GNRMC` with `GPGSA`, as
   multi-constellation receivers do. Recommendation: the connection. Cost if wrong: one prefix list.
4. **No value rather than another receiver's.** When the position's receiver does not send a figure, the path is empty.
   Alternative: show the other receiver's with its source. Trade-off: a boat whose preferred receiver sends few
   sentences sees fewer figures, against a dilution or a word that describes a fix nobody is looking at.
   Recommendation: no value. Cost if wrong: one condition.
5. **All nine paths follow, not only the two of #220.** Alternative: only `methodQuality` and `integrity`. Trade-off: with
   two, a boat keeps more figures, but the satellites, dilutions and altitude can still describe the other receiver's fix.
   Recommendation: all nine. Cost if wrong: entries removed from a list.
6. **With no position, the paths choose freely.** Alternatives: no value, or stay on the last device. Trade-off: free choice
   keeps `no GPS` on the screen when it matters most, but the nine paths may then describe different receivers, and a
   GGA of quality 3, whose position is not used (SPEC-0053), says `Precise GNSS` with no position. Recommendation: free
   choice. Cost if wrong: one condition.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `ingest::mapping::tests::following_*`, one per criterion | unit, manual clock |
| 7 | `navcore::store::tests::followers_never_mix_devices`, `store_apply` | property, fuzz |
| 8 | `navcore::store::tests::followed_reason_*`, one per case | unit |
| Design, order of the events | `navcore::store::tests::leaders_come_first_with_their_own_reasons` | unit |
| 9 | `navcore::store::tests::invalid_following_is_an_error` | unit |
| 10 | `navcore::store::tests` as they are | unit |
| 11 | `crates/navcore/benches/store.rs` | benchmark |
| 12 | `engine::report::tests::fresh_but_unselected_is_not_used` | unit |
| 13 | `ingest::mapping::tests::every_gnss_path_follows` | unit |
| 14 | `ingest::mapping::tests::without_origins_nothing_follows` | unit |

## Out of scope

- A receiver that contradicts itself (a GGA that says `no GPS` or `Simulator mode` beside a valid RMC): #174.
- The same paths from NMEA 2000, whose device is the sender on the bus: #205.
- Telling the crew about the failover: #127.

## Sources

None needed: this is the project's own selection rule. The paths are those of SPEC-0031 and SPEC-0053.
