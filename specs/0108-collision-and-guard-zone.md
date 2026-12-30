# SPEC-0108: Collision, lost target and guard zone alerts

- **Charter job:** Navigate, Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0017 (alarm settings, safe direction, floors), ADR-0027
- **Issue:** #252
- **Builds on:** SPEC-0066 and 0072 (targets), SPEC-0076 (settings), SPEC-0099 to 0101

## User story

As a skipper, I want to be told when another vessel will pass too close, when one near me stops being
heard, or when anything enters a ring around my boat, so that I can act in time.

## Behaviour

**CPA and TCPA.** For every target with a fresh position, from its position, course and speed over ground
and those of the own vessel (straight lines at constant speed): the distance at the closest point of
approach and the time until it. A target or own vessel with no fresh course and speed counts as still if its
speed is known to be under 0.25 m/s; otherwise that target cannot be assessed. When the relative speed is
under 0.25 m/s there is no TCPA and no collision alert.

**Settings**, one set (ADR-0017), followed by the engine without a restart:

| Setting | Default | Safe | Floor |
| --- | --- | --- | --- |
| `alarm.cpa` (m) | 926 | larger | 50 |
| `alarm.tcpa` (s) | 900 | larger | 60 |
| `alarm.lost_range` (m) | 3704 | larger | 500 |
| `alarm.guard_radius` (m) | none: off | larger | 50 |

| Kind | Priority | Raised when | Ends when |
| --- | --- | --- | --- |
| `ais.cpa` | alarm | CPA under `alarm.cpa` and TCPA from 0 to `alarm.tcpa` | not so for 30 s |
| `ais.target-lost` | warning | a target last heard within `alarm.lost_range`, making 1 m/s or more, is silent for 6 minutes | it is heard again |
| `ais.guard-zone` | warning | a target's fresh position is within `alarm.guard_radius` | outside for 30 s |

One alert for each target and kind, subject the MMSI, origin `collision`. Values: distance, CPA, TCPA; the
position is the target's. **A silent target never ends its danger:** `ais.cpa` and `ais.guard-zone` of a
target with no fresh position, or any of them while the own position is not fresh, are *unknown*.

**The limits** go up to 18 520 m (CPA and guard radius), 3600 s (TCPA) and 100 000 m (lost range).

**How old a report is.** A fresh report's position is carried on along its course at its speed to the
time of the assessment. The values of a live alert are told anew every 10 s, also while it clears.

**A forgotten target.** When the store drops a silent target, an alert of it that a person has
acknowledged is removed; one that nobody has acknowledged stays.

**Own vessel unknown.** While there are targets and no fresh own position, speed and course (a speed
under 0.25 m/s needs no course) for 30 s, one `ais.not-watching`
caution says that collision is not being assessed.

**What a client reads.** `engine-api` gives, for every target assessed for CPA, the distance to it now,
the distance at the closest point of approach and the time until it (none when the two do not move
relative to each other; negative once it has passed), and when it was worked out. A target that cannot be
assessed has none: no last value is kept for one whose position, or the own vessel's, is no longer fresh.
The values are of the last assessment, at most a second old, and there are none once the engine has failed.

Own vessel, aids to navigation and base stations are not assessed for CPA or lost. Distress beacons are
SPEC-0114's, the ring included.

**A target marked as the own vessel** (SPEC-0066) may be another ship whose own-vessel report a feed
passed on. It is assessed as any other once it has gone on being heard, for 30 s and with no report near
us between, more than 500 m from the own position and from every place the own vessel has been in the
last 20 minutes. It stays so while it is marked, also when it comes near. The places are kept from the
fresh own position, one every 10 s. None is judged until 10 minutes of them have been kept without a
break of more than 60 s; a break does not forget the places. So a late echo of ourselves, which is where
we were, is not taken for a ship.

## Acceptance criteria

1. CPA and TCPA for head-on, crossing, overtaking and parallel courses match values worked out by hand to 1 %.
2. **Given** a target on a collision course, **then** one `ais.cpa` alarm; its values follow; after it has
   passed for 30 s the condition ends.
3. **Given** a moored target in a marina and a moored own vessel, **then** nothing is raised.
4. **Given** the own vessel at anchor and a vessel drifting down on it, **then** `ais.cpa` is raised.
5. **Given** a target with a CPA alert that goes silent, **then** that alert is unknown, not ended.
6. **Given** a moving target within range silent for 6 minutes, **then** `ais.target-lost`; a moored one or one
   out of range raises none.
7. **Given** a guard radius, a target entering raises and leaving for 30 s ends; with no radius, nothing.
8. **Given** a setting under its floor, **then** it is refused with a notice and the value in force stays.
9. **Given** no own position and targets present, **then** `ais.not-watching` after 30 s, ended by a fix.
10. **Given** 2000 targets, **then** one assessment fits the budget below.
11. A property test: no target values make the calculation panic or give a NaN.
12. **Given** an own position and no own speed or course, **then** `ais.not-watching` as with no position.
13. **Given** an acknowledged alert of a target that the store drops, **then** it is removed.
14. **Given** an assessable target, dangerous or not, **then** a client of `engine-api` reads its distance,
    CPA and TCPA; **when** it or the own vessel can no longer be assessed, or it is no vessel, **then** it
    has none.
15. **Given** a target marked as the own vessel that goes on being heard for 30 s where the own vessel has
    not been, after 10 minutes of own positions, **then** it is assessed like any other, and stays assessed when it then comes near.
16. **Given** a marked target where the own vessel is, or was in the last 20 minutes, one stray report
    elsewhere, or before 10 minutes of own positions have been kept without a break, **then** it is not assessed.

## Budgets

Assessment runs once a second. Proposed limit, checked by a benchmark: under 5 ms for 2000 targets.
`goals/budgets.toml` is protected, so adding the entry is the maintainer's.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 11 | `geodesy` CPA tests | unit, property |
| 2 to 7, 9, 15, 16 | `navcore::collision::tests` | unit, manual clock |
| 8 | `engine` settings tests | unit |
| 2 end to end | `crates/engine/tests` | replay |
| 10 | `navcore` benchmark | benchmark |

## Out of scope

- Condition sets that widen the limits at night or in fog: #20.
- Drawn guard sectors and zones: #413. Screens and the target list: their specs.
- The COLREGs duty of each vessel, and advice on what to do.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The alarm is on by default, with 0.5 nautical miles and 15 minutes.** Alternative: off until set, which
   protects nobody who has not found the setting. Trade-off: in a busy channel the default will sound often.
   Cost if wrong: two constants.
2. **No collision alarm when neither moves relative to the other** (under 0.25 m/s). Alternative: alarm on
   distance alone; a marina then alarms all night. The guard zone covers distance.
3. **Straight lines, no turn rate.** Alternative: use the rate of turn, which is often absent or noisy. Cost if
   wrong: a late alarm for a vessel turning towards us, within one report.
4. **Lost target is a warning**, as the issue says; unacknowledged for 5 minutes it becomes an alarm
   (SPEC-0100). Alternative: caution. Cost if wrong: a wake-up for a ship that left AIS range.
5. **Settings live with the other settings** as `alarm.*`, followed live. Alternative: a new document. Cost if
   wrong: a move, free before release.
6. **A marked target is judged by where it is, with 500 m, 30 s, 20 and 10 minutes.** A live report of
   ourselves is within the antenna's offset and a late one is on our own trail. Alternative: assess every
   marked target beyond a distance from the position now; a feed a few minutes late would then alarm on
   ourselves at speed. The cost: for 10 minutes after the start or a break, and for a ship that stays
   within 500 m of where we have been, the mark is believed as before. An echo of ourselves from before
   the places we hold (more than 20 minutes late, or, soon after a start, more than 10) would be taken
   for a ship, and stays so while marked.