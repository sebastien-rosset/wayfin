# SPEC-0106: Anchor watch and drag alarm

- **Charter job:** Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may set it), ADR-0017 (safe direction), ADR-0029 (documents)
- **Issue:** #369
- **Builds on:** SPEC-0099 to 0101 (alerts and actions), SPEC-0104 (alerts in `engine-api`)

## User story

As a skipper lying to an anchor, I want to be woken if the boat leaves the circle it should swing in, or
if the engine can no longer tell, so that I can sleep.

## Behaviour

**The watch** is the position of the anchor and a **radius**: how far from it the position of the boat
(its GNSS antenna) may be. There is at most one. The radius is from 10 m to 500 m; there is no default.

**Setting it.** With a position given, that is the anchor. Without one, the anchor is where the boat is
now, which needs a fresh position. The setting `vessel.gnss_from_bow` (metres from the bow to the
antenna, 0 to 100) then moves it that far ahead along the true heading, since the anchor went down at the
bow. With no setting or no fresh heading it is not moved, and the answer says so.

**Changing the radius** of a watch that is on keeps the anchor where it is: the boat has swung since it
was dropped, so setting the watch again would move it. The 10 s start again against the new radius.

**It is saved** as `anchor.toml` in the data directory (position, radius, who set it). The engine
follows the file as it follows the other documents, so a watch survives a restart and can be written
by hand. Stopping the watch removes the file.

**The pure part** is in `navcore`: given the watch, the position and the time, what is to be raised or
ended. `engine` feeds it and keeps the file.

| Kind | Priority | Raised when | Ends when |
| --- | --- | --- | --- |
| `anchor.drag` | alarm | every position for 10 s is farther from the anchor than the radius | every position for 10 s is within it, or the watch stops |
| `anchor.blind` | alarm | the watch is on and has had no fresh position for 30 s, or `anchor.toml` cannot be read | a fresh position is back, or the watch stops |

Both are about the own vessel and have the origin `anchor`. The drag alarm has the values distance and
radius, in metres, and the position.

**Never silently blind.** A stale position, one without valid data or one that the store marks
suspect is no position. Without one, a drag alarm that is live has the condition *unknown* and does
not end. A gap does not start the 10 s outside again, so that reports which are slow or come and go
still raise the alarm; only a position within the radius does. A gap of 30 s or more starts the 10 s
within again. An acknowledged `anchor.blind` that gets a second reason (the position lost while the
file cannot be read, or the other way round) is raised afresh.

**Still dragging.** An acknowledged drag alarm whose boat then gets 20 m farther from the anchor than
it was when acknowledged is raised afresh, unacknowledged.

**Operations in `engine-api`.** A read gives the watch, if there is one, with the distance now.
`Safety` (SPEC-0104) gains `set_anchor`, `set_anchor_radius` and `stop_anchor`: they change a safety setting (ADR-0003).
Refusals: radius out of range, position out of range, no fresh position to drop at, the file cannot
be written, the engine has stopped.

**Command-line tool.** `--take-alerts` is renamed `--interactive`, and also reads `anchor RADIUS`,
`anchor RADIUS LATITUDE LONGITUDE` (decimal degrees), `anchor radius METRES` and `anchor off`. While there is a watch, each
print has a line with the anchor, the radius and the distance now.

## Acceptance criteria

1. **Given** a watch and positions within the radius, also swinging all round it, **then** nothing is
   raised.
2. **Given** positions that leave the circle and stay out, **then** one `anchor.drag` alarm is raised
   10 s after the first outside; one position back inside before that starts the 10 s again, a gap
   with no position does not.
3. **Given** a drag alarm, **when** the positions are inside for 10 s, **then** its condition ends.
4. **Given** a watch, **when** there is no fresh position for 30 s, also from the start, **then**
   `anchor.blind` is raised; a live drag alarm becomes unknown; a fresh position ends `anchor.blind`.
5. **Given** an acknowledged drag alarm, **when** the boat gets 20 m farther, **then** a new
   unacknowledged one is raised; 19 m farther raises none. Acknowledged with no position, the 20 m
   count from the last one.
6. **Given** a watch stopped, **then** both alerts end.
7. **Given** a set without a position, a known antenna distance and a heading, **then** the anchor is
   that far ahead of the position; with either missing it is at the position and the answer says so.
8. **Given** a radius or position out of range, or no fresh position, **then** nothing changes and the
   caller is told why.
9. **Given** a watch, **when** the engine restarts, **then** the watch is on with the same anchor and
   radius.
10. **Given** an `anchor.toml` that cannot be read, **then** a notice names it, `anchor.blind` is raised
    and a watch that is running stays. If that alarm is acknowledged and the position is then lost, a
    new one is raised.
11. **Given** any bytes as `anchor.toml`, **then** reading does not panic (fuzz target).
12. **Given** a recorded log of a drag, one of swinging with the tide and one with a lost GNSS,
    replayed, **then** the alerts are those above.
13. **Given** a watch, **when** its radius is changed, **then** the anchor stays where it was, and with
    no watch the change is refused.
14. **Given** the tool started with `--interactive`, **then** `anchor 40` sets the watch and the print
    shows it, `anchor off` stops it, and a wrong line is answered.

## Budgets

No new entry. A tick does one distance calculation when there is a watch.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6 | `navcore::anchor::tests` | unit, manual clock |
| 7 to 10, 13 | `engine` tests | unit, integration |
| 11 | `crates/engine/fuzz` (`anchor_file`) | fuzz |
| 12 | `engine::anchor::tests` (the pipeline on a manual clock) | replay |
| 14 | `crates/cli/tests/binary.rs`, `cli::typed::tests` | integration, unit |

## Out of scope

- A radius suggested from rode, depth and tide: #412.
- Sectors and drawn areas: #413.
- Wind and depth alarms while anchored: #370.
- Watching from another device: #311.
- Alerts in recordings and after a restart: #346, #403. After a restart the watch is restored, but not
  an earlier acknowledgement.
- Another boat dragging towards this one: #252.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One document, `anchor.toml`.** Alternative: keep it in memory, or in the database (ADR-0032 keeps
   settings and documents in files). Memory loses the watch at a power cut, without a word.
   Cost if wrong: a format change, free before pre-release.
2. **An acknowledged drag alarm comes back after 20 m more.** Alternative: an acknowledgement holds as
   long as the boat is outside, as for other alerts; a skipper who dismisses it half asleep then hears
   nothing more while the boat goes. 20 m is above ordinary GNSS wander. Cost if wrong: one constant.
3. **10 s outside before the alarm.** Alternative: the first position outside, which wakes the crew for
   one bad fix. At 1 knot dragging, 10 s is 5 m. Cost if wrong: one constant.
4. **30 s without a position before `anchor.blind`, at alarm priority.** Alternative: a warning, which
   escalates to an alarm only after 5 minutes of an unwatched anchor. Cost if wrong: a wake-up for a
   GNSS that drops out for half a minute.
5. **The radius is from the antenna's point of view,** and the antenna offset only places the anchor.
   Alternative: the crew gives rode and boat length and the engine works out the circle (#412).
6. **`--interactive` replaces `--take-alerts`,** since what is typed is no longer only about alerts.
