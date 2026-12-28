# SPEC-0182: Dual speeds and radar targets

- **Charter job:** Navigate
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0027
- **Issue:** #445
- **Builds on:** SPEC-0118 (decoding VBW, TTM, TLL, TLB), SPEC-0130 (PGN 128520), SPEC-0066 (AIS targets)

## User story

As a skipper with a two-axis log and a radar, I want the log's speeds and the radar's targets in the app, so
that a boat without a paddle wheel on VHW has a water speed and the targets without AIS are not invisible.

## Behaviour

### VBW

| Field | Path |
| --- | --- |
| speed along the hull through the water | `navigation.speedThroughWater`, ranked after VHW |
| speed across the hull through the water | `navigation.speedThroughWaterTransverse` (new), positive to starboard |
| speeds over the ground, both present | `navigation.speedOverGround` = their length, ranked after RMC and VTG |

One ground component alone fills nothing: it is not the speed over ground. The stern speeds are not kept.

### Radar targets

A list beside the AIS targets, never mixed with them. A target is identified by its sender and number.

| From | Gives |
| --- | --- |
| TTM | distance, bearing and whether true or from the bow, speed, course and its reference, CPA, TCPA, name, status |
| TLL | position, name, status |
| TLB | names for numbers already held |
| PGN 128520 | what TTM gives |

- Values are as sent. A relative bearing is not turned into a true one, and no position is derived from
  distance and bearing.
- CPA and TCPA are the radar's own, and labelled so: the engine computes none.
- A target whose status is *lost* is removed. One not heard for 30 s is shown as stale; after 90 s it is
  removed.
- At most 1000 targets and 8 senders. A full list drops the one heard longest ago.
- **No alarm is raised from a radar target** (#695).

## Acceptance criteria

1. **Given** a VBW alone, **then** water speed along and across, and speed over ground when both ground
   components are there.
2. **Given** a VHW and a VBW at equal connection priority, **then** the VHW's water speed is selected.
3. **Given** a VBW with one ground component or a void status, **then** no value from that part.
4. **Given** a TTM, **then** a target with exactly the values sent, with their references.
5. **Given** a TLL for the same number, **then** the target has that position; a TTM later keeps it for 30 s.
6. **Given** a TLB, **then** the held targets take the names, and no target is created.
7. **Given** a lost status, **then** the target is gone.
8. **Given** 30 s and 90 s of silence, **then** stale, then gone.
9. **Given** two radars with target 1, also two talkers on one connection, **then** two targets.
10. **Given** PGN 128520, **then** the same as the matching TTM.
11. **Given** 1001 targets, **then** 1000.
12. **Given** any input, **then** nothing panics.
13. **Given** a connection or device that is removed or withdrawn, **then** its targets are gone at once.

## Design

No UI.

- `ingest::mapping`: rows for VBW; the two-component speed is one row that needs both.
  `navigation.speedThroughWaterTransverse` gets a contract (finite).
- `Record::Radar(RadarReport)` from TTM, TLL, TLB and 128520; `navcore::radar` keeps the list with time as an
  argument.
- `engine-api`: `View::radar_targets()` gives `RadarTarget { source, number, name, status, distance,
  bearing: Option<Referenced>, speed, course: Option<Referenced>, cpa, tcpa, position, last_heard }`, each
  value with the time it was heard.

## Budgets

`[store]` in `goals/budgets.toml`: a report updates one target in place.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::mapping::tests` | unit |
| 4 to 9, 11 | `navcore::radar::tests` | unit, manual clock |
| 10 | `ingest::mapping::n2k::tests::radar` | unit |
| 12 | the `receive` and `n2k_map` fuzz targets | fuzz |

## Out of scope

- Radar targets in collision and guard-zone alarms: #695.
- Joining a radar target with the AIS target of the same ship: with #19.
- RSD (the radar's own cursor and range rings): it says nothing of a target.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Radar targets are their own list, not AIS targets.** An AIS target has an MMSI and a position it reports
   itself; a radar target has a number that the radar reuses. Alternative: one list with a source kind, so a
   client reads once. Cost if wrong: a client merges two lists.
2. **No derived position.** Turning a range and a bearing into a position needs own position and heading of the
   same instant. Alternative: derive it, marked as derived. Cost if wrong: a chart client must compute it,
   or wait for TLL.
3. **30 s and 90 s.** A radar sends each tracked target at least every few antenna turns. Cost if wrong: a
   target flickers to stale on a slow multiplexed link.
4. **Alarms wait.** They need the derived position and a rule for a target that is also an AIS ship, or a boat
   would get two alarms for one ship.

## Sources

SPEC-0118 and canboat (Apache-2.0) for PGN 128520.
