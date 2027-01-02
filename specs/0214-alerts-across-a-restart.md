# SPEC-0214: Alerts across a restart, and their history

- **Charter job:** Navigate, Anchor, Review, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may acknowledge), ADR-0027, ADR-0032 (the database crate)
- **Issue:** #403
- **Builds on:** SPEC-0099 (the alert manager), SPEC-0100 (silence and escalation)

## User story

As a skipper, I want the alerts to be there after the computer restarts, and to look up what alarmed
while I slept, so that a power dip does not lose a man overboard or what was done about it.

## Behaviour

**The live list stays in memory** and is the only one the engine acts on. Saving is done aside from it:
nothing about a full, slow or damaged disk delays or stops an alert.

**What is saved.** Every alert on the list with all its fields but the silence, and the next id. A change
is on disk within 1 s, on a disk that completes a synced write within that time. They are kept in
`alerts.db` in the data directory, which is made when the engine starts, so that the first change needs
no more than the later ones.

**Restoring.** The engine puts the saved alerts back before any producer speaks, each with its id,
priority, times and acknowledgement:

- One whose condition was active or unknown is **unknown** until its producer says it again or ends it.
  It is not shown as current before that. It is announced like any unacknowledged alert.
- One raised by hand, such as a man overboard, has no input to wait for and stays as it was.
- One that had ended stays ended.
- A silence is not restored: after a restart the alert sounds.
- The wait before a warning becomes an alarm starts again at the restart. An escalation that had
  happened holds.

**Producers take up their alerts.** A producer is told of the restored alerts that are its own. It ends
one once it has the inputs to judge and finds the condition gone, and says it again when it finds it
there, which is the same alert. Until it can judge, the alert stays unknown.

**History.** Every transition is kept with the alert as it then was, the wall clock time, and who did it
for an acknowledgement or a silence, except an `updated` that changes only values: one that leaves the
priority, condition, acknowledgement, keys, sender's text and DSC call as last kept. A value that moves every second
would otherwise push out the rest of the history. The last 100 000 are kept; older ones go. A client reads them
through `engine-api`, newest first, by time range, kind or alert id, at most 1000 in a page.

**When it cannot save.** A caution `alerts.not-saved` says so once, with why, and ends when saving works
again. A database that cannot be read, or of another schema version, is left as it is and reported the
same way; the engine starts with no alerts and saves nothing until it is moved away.

## Acceptance criteria

1. **Given** a live alert, acknowledged or not, **when** the engine restarts, **then** it is listed with
   the same id, priority, times and acknowledgement, and a new alert gets an id never used before.
2. **Given** an alert that was active, **then** after the restart it is unknown until its producer says it
   again, and then it is the same alert.
3. **Given** a man overboard raised by hand, **then** after the restart it is active as before.
4. **Given** a silenced alert, **then** after the restart it has no silence.
5. **Given** an unacknowledged warning, **then** it becomes an alarm the set time after the restart, and
   one already escalated is still an alarm.
6. **Given** a restored alert whose condition is gone, **when** its producer has the inputs to judge,
   **then** it ends.
7. **Given** a running engine whose file is made, **when** it is killed 1 s or more after a change,
   **then** the change is there after the restart.
8. **Given** a disk that refuses writes, **then** alerts are raised, acknowledged and ended as before, and
   `alerts.not-saved` is raised once.
9. **Given** a file that cannot be read, **then** it is left unchanged and `alerts.not-saved` says why.
10. **Given** transitions, **then** they can be read back newest first, filtered by time, kind and id, with
    who acknowledged or silenced.
11. **Given** more than 100 000 transitions, **then** the oldest are gone and the newest 100 000 are there.
12. **Given** a restored alert, **then** the engine's clock goes on from where it was, plus the time that
    the computer's clock says the engine was off and never less, so the alert's times are as long ago
    as they were.
13. **Given** an alert whose values alone change, **then** the history gains no entry.
14. **Given** a beacon or a distress that a person ended and also acknowledged, **when** the engine restarts
    and it is still heard, **then** it alarms again: such an ending is off the list and is not kept.
15. **Given** a restored alert of a device or a source of a connection that no document names any more,
    **when** the connections have been read, **then** it is ended. A connection that is switched off still
    counts as named, and nothing is ended when a connection document cannot be read.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `navcore::alerts::tests::restore` | unit, manual clock |
| 6 | `navcore::alerts::tests::producers`, `engine` `inputs/tests/restart.rs` | unit |
| 7 to 9 | `engine` `tests/alerts_restart.rs` | integration |
| 10, 11 | `database` `tests/alerts.rs`, `engine` `tests/alerts_restart.rs` | integration |
| 12 | `engine` `tests/alerts_restart.rs` | integration |
| 13 | `engine` `alert_log` tests | unit |
| 14 | `navcore::beacons::tests` | unit |
| 15 | `engine` `inputs/tests/restart.rs` | unit |


## Out of scope

Exporting the history and showing it with the track: Review, in #373. Sounds and telling other places
(#314).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **An acknowledgement is restored.** Alternative: ask again after every restart, which is safer when the
   condition ended and came back while the engine was off, but wakes the crew for what they have taken.
   Cost if wrong: a second occurrence of one condition is seen as already acknowledged until it ends.
2. **A restored condition is unknown, not active.** Alternative: restore it as it was, which shows old
   information as current. Cost if wrong: an alert reads "unknown" for some seconds.
3. **Its own database file.** Alternative: a table with routes and tracks; damage to one then reaches the
   other. Cost if wrong: a move, free before release.
4. **100 000 transitions, no age limit.** About 30 MB at 300 bytes each (an estimate, not measured), and
   the wall clock may be wrong after a start (SPEC-0153), so age would delete the wrong ones. Alternative:
   a year. Cost if wrong: one constant.
5. **Silences are dropped.** A silence is at most 120 s (SPEC-0100) and a restart takes a good part of it.

6. **An ending that was also acknowledged is not kept.** After a restart a beacon still transmitting alarms
   again. Alternative: save what the beacon and distress producers remember. A restart in the ten minutes
   after someone ends a distress is rare, and alarming again is the safe side. Cost if wrong: one more
   alarm to end.

## Sources

#403; `crates/navcore/CLAUDE.md`.
