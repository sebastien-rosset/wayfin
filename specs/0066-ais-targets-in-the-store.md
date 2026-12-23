# SPEC-0066: AIS targets in the store

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper, I want every vessel, beacon and aid that my AIS receiver hears to be known to the app, with what it
said, when it said it and whether that is still current, so that the chart, the target list and the collision alarm
all work from the same picture.

## Coverage goal

AIS messages are decoded (SPEC-0019, 0023, 0058, 0061) and then dropped. This spec keeps them: each station is a
**target** in the store, next to the values of the own vessel. Collision assessment and drawing targets come after
it and only read what is here.

## A target

A target is one record for one MMSI. It has the MMSI, the Signal K context (`urn:mrn:imo:mmsi:` and the MMSI, with nine
digits), the first and last time it was heard, its kind and these groups. Each group has the source, the receive time
and the quality (ADR-0013) of the message that filled it. Units are SI; the documentation of each field names its Signal
K path where there is one.

| Group | Type | Fields |
| --- | --- | --- |
| Motion | 1, 2, 3 | position, speed, course, heading, rate of turn, navigation status, accuracy, fix |
| | 18, 19 | position, speed, course, heading, accuracy, fix |
| | 9 | position, speed, course, altitude, accuracy, fix |
| | 27 | position, speed, course, navigation status, accuracy; marked coarse |
| | 4, 11 | position, accuracy |
| | 21 | position, accuracy, fix |
| | 28 | position, course, speed (where its extent has them), fix |
| Name | 5, 19, 21, 24 A | name |
| Static | 5 | ship type, call sign, IMO number, size |
| | 19 | ship type, size |
| | 24 B | ship type, call sign, size or mother ship |
| | 21 | size |
| Voyage | 5 | destination, ETA, draught |
| Aid | 21 | aid type, off position, virtual |
| | 28 | aid type, station, status |
| Beacon | 14 | active, test, off, cancelled or unknown |

**Fix** is what the time stamp field says: a working positioning system, entered by hand, dead reckoning, a system that does
not work, or nothing (types without the field).

**Kind** is what the station is: distress beacon (SART, man overboard, EPIRB) by the range of the MMSI, whatever it sends.
Otherwise the last of these types decides: 1, 2, 3 class A; 18, 19 class B; 4 base station; 9 aircraft; 21, 28 aid to
navigation. A type 5 says class A only for a target with no kind yet. Types 11, 14, 24 and 27 say nothing, because
several kinds of station send them. A target that only these named is unknown.

## Rules

**Groups**

- **A group is replaced as a whole.** A position report without a heading leaves no heading: the old one is never kept beside
  a new position. One exception: a type 19 keeps the call sign, which it has no field for.
- **Times.** A report from further ahead than the store's limit for values, or older than the group it would replace, is
  ignored and counted, so that a bad time cannot keep a target alive (SPEC-0006, criterion 17).
- **Several receivers.** The newest report wins, except that for 60 s after a motion from one connection, a connection
  listed after it does not replace that motion. A feed from the internet can be minutes late, and must not move a ship that the
  boat's own receiver hears.

**Position**

- **Current or last known.** A motion has a current position, or none. The target also keeps the last known position, apart,
  with its own time and with a mark if it is coarse. A reader can never take one for the other.
- **Not current:** a report with no position; one whose positioning system does not work; a type 27 that says its position
  is older than 5 s; a type 28 that says the aid is off station at an unknown position. A position in such a message
  becomes the last known one. If it is the same as the last known one, or within the tenth of a minute to which one of
  the two is rounded, that keeps its time and the finer of the two places: an old position that is sent
  again and again does not get younger. A person in the water whose beacon has lost its fix is shown
  where it last was, also when that is its first message. The speed and course of such a report come from the same system,
  so the motion is `Suspect`.
- **Entered by hand or by dead reckoning:** current, with quality `Suspect` and the fix that says why.
- **A type 27 is coarse**: a tenth of a minute, about 185 m. It replaces a motion only when that one is not fresh, has no
  current position, or is itself from a type 27.
- **A type 11** is an answer to a question. It replaces a motion only when that one is not fresh.
- **A type 28 for a corner or a line of an area** replaces a motion only when that one is not fresh, has no current
  position or is at the same place, so that the target does not jump from corner to corner and yet stays fresh.

**Freshness** is worked out when the target is read, from the reader's `now`, as for values. The limit belongs to the
message that filled the motion. It is three reporting intervals of ITU-R M.1371-6 (tables 1 and 2), and at least 60 s:

| Message | Interval | Fresh for |
| --- | --- | --- |
| Class A | 2 to 10 s | 60 s |
| Class A at anchor or moored, not faster than 3 knots or no speed | 3 min | 9 min |
| Class B, slower than 2 knots or no speed | 3 min | 9 min |
| Class B, 2 to 14 knots, and carrier-sense units at any higher speed | 30 s | 90 s |
| Class B, self-organising units faster than 14 knots | 5 to 15 s | 60 s |
| Aircraft (9), base station (4), answer (11) | 10 s | 60 s |
| Aid to navigation | 3 min | 9 min |
| Mobile aid faster than 2 knots (28) | 30 s | 90 s |
| Position report of a distress beacon | 1 min | 3 min |
| Long range (27) | 3 min | 9 min |

**Beacons**

- A beacon is active when its type 14 says so, or when its position report has navigation status 14. A text that is not
  recognised never clears a known state: an EPIRB sends its identity in turn with `ACTIVE`.
- A type 14 changes the beacon group only for the MMSI of a distress beacon. From any other station it is a safety text.

**Which targets there are**

- **Dropped** when nothing has been heard for more than 20 minutes. A distress beacon that has been active, or whose state is
  not known, is dropped after 24 hours.
- **Limit.** The store holds at most 2000 targets. When it is full, a new one replaces the one heard longest ago, and
  a beacon of the 24 hours only when there is nothing else. Each replacement is counted.
- **The own vessel is marked, not removed.** The transponder's own reports (VDO) make no target. The MMSI of the last VDO
  position report (types 1, 2, 3, 18, 19, not from a base station's `BS`) of each connection is taken as the own one for 20
  minutes, and a target with it is marked. The collision alarm and the chart leave out the marked one. An MMSI of 0 or of a
  distress beacon is never taken.
- **A message that says nothing about its sender** (types 6 to 8, 10, 12, 13, 15 to 17, 20, 22, 23, 25, 26, and 14 as a safety
  text) changes only the time an existing target was last heard, and makes none. So does a report that a rule above
  keeps from replacing a motion.
- **Several sentences** of one message are joined for each connection separately, within the limits of SPEC-0014.

## Acceptance criteria

1. **Given** a message of each type in the table, **then** the target has exactly the fields of its row, with the values of the
   message, its source, time and quality, and the kind that the type says, if any.
2. **Given** a type 1 and a type 5 of one MMSI in either order, **then** there is one target with both, each group with its
   own time. An aircraft that sends a type 5 or 24 stays an aircraft, and a ship that sends a type 11 stays class A.
3. **Given** a position report with a heading and then one without, **then** the target has no heading. **Given** a type 24 B and
   then a type 19, **then** the call sign is still there.
4. **Given** each case of "Not current", as the first message and after a good position, **then** there is no current position,
   and the last known one is as the rule says, with its time.
5. **Given** a fresh type 1 motion, **when** a type 27 or a type 11 arrives, **then** the motion is unchanged; **given** one that is
   not fresh, **then** it is replaced.
6. **Given** each row of the freshness table, **then** the motion is fresh at the limit and not just after it, for a reader
   that asks the same snapshot at both times.
7. **Given** a target last heard 20 minutes ago, **when** the store ticks, **then** it is there, and just after that it is gone. For
   an active beacon the limit is 24 hours; for one that only sent a test, 20 minutes.
8. **Given** 2000 targets, **when** a new one arrives, **then** the one heard longest ago is replaced and the count goes up by
   one; an active beacon is kept while there is any other.
9. **Given** a VDO position report, **then** no target is made, and a target with that MMSI is marked as the own vessel until 20
   minutes after the last one. A VDO of type 21, from a base station, with MMSI 0 or of a beacon marks nothing.
10. **Given** a type 5 in two sentences on one connection, with sentences of another connection between them, **then** both
    connections get their message. A message that lacks a sentence gives nothing and is counted.
11. **Given** a snapshot, **then** its targets never change, and a tick with no new report, no drop and no new value publishes
    nothing.
12. **Given** any bytes on any connection in any order, and any times, **then** nothing panics, there are never more than 2000
    targets, and no motion is fresh that was received longer ago than its limit or in the future (property test and fuzz
    target).
13. **Given** each AIS recording in `third-party-data/gpsd`, in a store of its own whose clock stands still, **then** the
    number of targets equals the number of different MMSIs that sent, in a VDM, a type that makes a target, counted from the
    decoded messages.
14. **Given** the engine binary and a log with AIS, **then** it prints one line for each target: MMSI, kind, name, position,
    speed, course, source and age. A motion that is not fresh has `stale`, one of quality `Suspect` has `suspect`, a last known position `last known`, and a target with
    neither `no position`. The counts (messages that lack a sentence, ignored reports, replaced targets) are readable from
    the engine.
15. **Given** the benchmark with 200 targets, and with 2000, each reporting every 5 s, beside its 1000 values, **then** `load`,
    `apply` (values and targets) and `publish` stay within `[store]` of `goals/budgets.toml`. The pull request reports the
    figures and the machine.
16. **Given** a motion from the first connection, **when** the second one reports within 60 s, **then** the motion is unchanged, and
    after that it is replaced. The other way round it is replaced at once.
17. **Given** a beacon that said `ACTIVE`, **when** a text that is not recognised follows, **then** it is still active. **Given** only a
    type 1 with status 14, **then** it is active.

## Design

No UI beyond the text output.

- `navcore::targets` has `Target`, its groups, `TargetReport` (what a source tells) and the rules above. It knows nothing of
  sentences or message types (ADR-0014).
- `Store::apply_target(at, source, report)` and `Store::apply_own_mmsi(at, source, mmsi)` write; `Snapshot::targets()` and
  `Snapshot::target(mmsi)` read. The order of the connections is that of `Config::with_devices` (SPEC-0063). A target is
  shared between snapshots until it changes, so a publish copies one pointer for each target.
- `ingest::mapping::ais` turns a decoded message into a `TargetReport`. `ingest::receive` has no state, so the joining of
  sentences is a type of its own there, and the engine's pipeline holds one for each connection.
- SPEC-0051 counts a line as used when it gives entries. An AIS sentence counts as used when it completes a message that decodes or
  waits for the rest of one; a payload that does not decode, and a sentence that no message was waiting for, count as
  invalid. SPEC-0051 says so too.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged (criterion 15). The memory budget's reference load has 200 targets.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **A target is one record, not some twenty keys of the store.** ADR-0013 says that targets fit the same model as the own
   vessel's values. The alternative is that literally: `Context::Other(mmsi)` with a key for each path, or for each group.
   Trade-off: with keys, a client reads a target as it reads the own boat. But in the benchmark of the store a publish costs
   about 0.35 µs (median) to 0.75 µs (99th percentile) for each key, so 200 targets of 15 values would add 1 to 2 ms to a budget
   of 1 ms, and 2000 targets 10 to 20 ms. Copying the pointers of 2000 shared records took 13 µs (median) on the same kind of
   machine. Keys also need text values, and could mix the heading of one report with the position of another. The record keeps
   the context, SI units, and the source, time, quality, staleness and order of sources of the ADR. It does not raise a
   caution when another receiver takes over a target, which would be noise. Recommendation: the record. ADR-0013 (Records) says so.
   Cost if wrong: every reader of targets changes.
2. **2000 targets, and the one heard longest ago makes room.** 2000 is ten times the reference load. Alternatives: refuse new
   targets, which could hide a ship that has just come near; or drop the farthest, which needs the own position and is
   better if a satellite feed ever fills the list. A sender of false MMSIs can push out real ones, which come back with
   their next report. Beacons are kept for 24 hours, so 2000 false ones would leave one place for all the ships;
   beacons could get a limit of their own if that is ever seen. Recommendation: as written. Cost if wrong: one function and one number.
3. **Fresh for three intervals, at least 60 s.** A shorter limit marks ships stale whenever a few messages are lost, as happens
   at long range; a longer one shows a fast ship as live where it no longer is: at 20 knots, 60 s is 0.3 nautical miles. The age
   is always there for the collision alarm to use a stricter rule. The factor and the minimum are my choice, not a
   standard's. Cost if wrong: one table.
4. **A connection listed earlier keeps a target for 60 s.** Alternative: the newest report always wins, which lets a late
   internet feed move a ship back to where it was. A longer time would let an old report of the own receiver hide that a ship
   has started to move. Neither helps once the own receiver no longer hears the ship: then a late position reads as fresh.
   Recommendation: as written. Cost if wrong: one number; a feed that is known to be late needs a setting (#253).
5. **The own MMSI is learnt from the transponder, and only marks a target.** Alternative: remove the target. A VDO can come from
   somewhere else: one of the recordings has a VDO of another ship, sent by a base station. A mark can be seen and undone; a
   ship that is not in the list cannot. If a feed passes on another ship's VDO, the alarm would leave out that ship for
   20 minutes, so the collision assessment (#252) should compare the marked target with the own position. A boat with the same wrongly
   programmed number as this one is marked too. Cost if wrong: one rule.
6. **Dropped after 20 minutes, an active beacon after 24 hours.** 20 minutes is about twice the longest limit above. The last
   position of a person in the water matters long after the signal stops. Alternative: never drop a beacon, which keeps last
   week's on the chart. Cost if wrong: two numbers.
7. **A position by hand or dead reckoning is shown, as suspect.** For the own vessel such a position is not used (SPEC-0064). For
   another ship it is the only one there is, and hiding the ship is worse. Cost if wrong: one condition.
8. **An MMSI is not checked.** Boats with a wrongly programmed number (0, 123456789) are real and must be seen. Two that share
   a number appear as one target that jumps. Alternative: split them by position. Cost if wrong: added later with no change for
   readers.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest::mapping::ais::tests::each_type_fills_its_fields` | table-driven |
| 2 to 9, 11, 16, 17 | `navcore::targets::tests`, one per criterion | unit, manual clock |
| 9, 10 | `ingest::mapping::ais::tests` | unit |
| 12 | `navcore::targets::tests::never_over_the_limit`, `crates/ingest/fuzz/fuzz_targets/ais_targets.rs` | property, fuzz |
| 13 | `crates/ingest/tests/recordings.rs` | recorded data |
| 14 | `crates/engine/tests/binary.rs` | integration |
| 15 | `crates/navcore/benches/store.rs` with `targets` | benchmark |

## Out of scope

- AIS from NMEA 2000: SPEC-0072.
- The text of safety messages, and the size and areas of a mobile aid (type 28): SPEC-0079.
- Closest point of approach, lost targets and guard zones: #252.
- The application data of types 6, 8, 25 and 26: decoded by SPEC-0070, not in the store (#260).
- The texts of beacons that the 2026 revision adds (`OFF`, `CANCEL`, the identity of an EPIRB): SPEC-0071.
- A setting for a connection that is known to be late: #253.
- Limits for the keys, sources and events of the store: SPEC-0082.
- Impossible jumps, false targets and two ships with one MMSI: #120.

## Sources

ITU-R M.1371-6 (02/2026), tables 1 and 2 (reporting intervals), Annex 3 (type 27), Annex 7 (the messages) and
Annex 8 (bursts of the distress beacons, once a minute). Signal K for the names of the paths.
