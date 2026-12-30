# SPEC-0114: Man overboard and distress beacons raise an emergency

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may raise and end), ADR-0027
- **Issue:** #371
- **Builds on:** SPEC-0049 (PGN 127233), SPEC-0066 (targets and beacon state), SPEC-0099 to 0101, SPEC-0104

## User story

As a skipper, I want the alarm to go off at once when someone is overboard or a distress beacon is heard,
and to keep the place, so that we can turn back to it.

## Behaviour

All are priority **emergency**, raised by the engine (origin `beacons`).

| Kind | Subject | Raised by |
| --- | --- | --- |
| `mob` | own vessel | the crew's button (`raise_mob`) |
| `mob` | the emitter | PGN 127233 with status *emitter activated* or *manual button* |
| `mob` | target (MMSI) | an AIS beacon of the 972 range |
| `ais.sart` | target (MMSI) | an AIS beacon of the 970 range |
| `ais.epirb` | target (MMSI) | an AIS beacon of the 974 range |

**Which beacons.** A beacon whose state is *active* or *unknown* raises. One that says *test* raises
nothing, and one already raised by it ends. One that says *off* or *cancelled* ends the condition; the
alert stays until acknowledged. PGN
127233 *test mode* raises nothing, and *not active* ends.

**The way back.** `engine-api` gives the way from the boat to the place of any alert that has one: the
place, the distance and the bearing to it on a rhumb line, true, and magnetic too when the variation is
fresh. It is worked out when asked, from a position that may be shown as live, and there is none without
one. A client steers there with *go to* (SPEC-0143), which the autopilot output then follows.

**The place.** For a beacon or an emitter, the alert has its latest position, updated as it is heard. For
the button, it has the fresh own position at the press and is never updated; with no fresh position the
alert is raised all the same, without one. The values are the MMSI or emitter number, where there is one.

**Ending.** Losing the signal does not end it: after 10 minutes without one the condition is *unknown*.
Heard again after that, it is a new alarm to be acknowledged, and the place of the earlier one is not
shown for it.
A person ends it with `end_alert`. Heard again, an ended alert returns, except after a person ended it:
then the same beacon raises nothing until it has been silent for 10 minutes or has said *off* or
*cancelled*.

**Operations in `engine-api`.** `Safety`, the safety group of ADR-0003, gains `raise_mob()` and
`end_alert(id)`. The alert keeps which client pressed or ended. `end_alert` is allowed
for the kinds of this table and is refused for others: an alert whose producer knows when it is over is not
ended by hand. A second press while a button alert is live changes nothing and says so.

**Command-line tool.** With `--interactive` (SPEC-0106), also `mob` and `end N`.

## Acceptance criteria

1. **Given** an AIS beacon of each range that is active, **then** one emergency alert of its kind with the
   MMSI and position; more messages update the position and raise nothing more.
2. **Given** a beacon that says test, **then** nothing is raised, and one raised before it said so ends.
3. **Given** a beacon alert, **when** it says off or cancelled, **then** the condition ends and it stays until
   acknowledged.
4. **Given** a beacon alert, **when** nothing is heard for 10 minutes, **then** the condition is unknown, also
   if acknowledged, and it is not removed. Heard again, it is unacknowledged.
5. **Given** PGN 127233 with each status, **then** it raises, ignores (test) or ends as above; a message
   with no status raises; one too short to hold a status does not.
6. **Given** `raise_mob`, **then** an emergency with the fresh own position, or without one; a second press
   changes nothing.
7. **Given** `end_alert` on one of these, **then** its condition ends; on another kind it is refused.
8. **Given** a beacon a person ended that goes on sending, **then** nothing is raised; silent for 10 minutes
   and heard again, it is.
9. **Given** a replayed log with a button notification, an active beacon and a test beacon, **then** the
   alerts above.
10. **Given** more beacons than the manager holds, **then** its limit applies and nothing panics.
11. **Given** `--interactive`, **then** `mob` raises and `end N` ends.
12. **Given** an alert with a place and a fresh position, **then** the way to it has the place, the distance
    and the bearing from the boat. With no fresh position, no place or no such alert, there is none.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5, 7, 8, 10 | `navcore::beacons::tests` | unit, manual clock |
| 5, 6, 9 | `engine` pipeline tests | unit, replay |
| 12 | `engine` `inputs::tests::way_back` | unit |
| 6, 7, 11 | `crates/engine/tests/api.rs`, `crates/cli/tests/binary.rs` | integration |

The decoders that feed this have their fuzz targets (SPEC-0049, SPEC-0066).

## Out of scope

- DSC distress calls: #287 (SPEC-0109).
- Screens for the way back: #947.
- Sending the alarm to other devices: #368. Keeping it over a restart: #403.
- A man overboard raised by a wearable that is not on AIS or NMEA 2000: #443.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A new operation, `end_alert`, for alerts only a person can close.** Alternative: acknowledging removes
   them; then quietening the noise also loses the place of the person. Cost if wrong: an API change, free
   before release.
2. **A beacon with an unknown state raises.** A SART says no state. Alternative: only *active*; it would miss
   real beacons. Cost if wrong: a false emergency from a beacon that sends odd text.
3. **After a person ends it, a beacon stays quiet until 10 minutes of silence.** Alternative: raise again at
   the next message, which re-alarms every minute while the recovered beacon is still on. Cost if wrong: a
   second fall of the same beacon within 10 minutes of the first being ended, with no gap, raises nothing.
4. **Kinds `ais.epirb` and `mob` for the 974 and 972 ranges.** The issue names `mob` and `ais.sart`; an EPIRB
   called a SART would be worded wrongly. Cost if wrong: a rename.
