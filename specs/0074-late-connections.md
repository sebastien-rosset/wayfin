# SPEC-0074: A connection whose data is known to be late

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014

## User story

As a skipper with an AIS feed from the internet or a satellite, I want to say how late it is, so that an old
position is never shown as a live one, above all when my own receiver no longer hears the ship.

## Coverage goal

Today everything is stamped with the time it was read (SPEC-0066, Decision 4; #253). This applies to any
connection, NMEA 0183 or a gateway, and to everything it gives: values, AIS targets, the own MMSI and the
received course.

## Rules

- A connection document may say `late`, a whole number of seconds up to 600 (SPEC-0077); 0, or nothing, is
  not late.
- What such a connection gives is stamped **that much before it was read**. Its age, its freshness, the choice
  among sources and the 20 minutes of a target then follow from the rules there already are. A target that the
  boat's own receiver has heard since is not moved back (SPEC-0066, times).
- Late connections are preferred after all the others, whatever their priority says: a late feed preferred to
  a live receiver would keep it from moving a ship (SPEC-0066, several receivers).
- A line that would be stamped before the engine started is not taken: the store has no time before that.
- Joining the parts of a message (AIS sentences, fast packets) and SPEC-0073 use the time of reading.

## Acceptance criteria

1. **Given** `late` from 0 to 600, **then** it reads; 601, a negative number or a fraction is refused with the
   file and the field.
2. **Given** a connection that is 300 s late, **when** a class A position is read at 1000 s, **then** its target's
   motion was received at 700 s and is not fresh.
3. **Given** a position of the same ship from the boat's own receiver at 900 s, **then** a late one read at 1000 s
   does not replace it.
4. **Given** a connection that is 2 s late, **then** its position is live, 2 s old, and stale 3 s after it was read.
5. **Given** a connection that is 10 s late, **then** its position is never selected, and an RMB from it gives no
   received course.
6. **Given** a line read less than the delay after the engine started, **then** the store gets nothing from it,
   and the line is still counted.
7. **Given** a late connection beside a TCP server, **then** the running engine stamps its values that much
   early.
8. **Given** a late connection with a lower `priority` number than a live one, **then** the live one is
   preferred.

## Design

No UI. `documents::Connection` has `late`; `Pipeline::set_late` takes it and stamps what it gives the store.

## Budgets

None.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **How is lateness known?** Now: one figure for a connection. Alternative: the time in each line's tag block,
   which follows a delay that varies, but needs a UTC the engine trusts (it has none yet) and most feeds send
   none. Recommendation: the figure now, the times later (#268). Cost if wrong: a figure too small shows an
   old position as newer than it is; one too large marks a current one stale.
2. **Is the time moved, or the data marked late?** Now: moved. Alternative: a flag, which keeps the time of
   reading but must be honoured by every head and alarm. Recommendation: moved, because the freshness rules then
   work unchanged. Cost if wrong: the pipeline changes, and readers learn a flag.
3. **May a late connection be preferred?** No: it is ranked after the live ones (SPEC-0077, Decision 4).
   Debt: values are ranked by sentence before connection (SPEC-0031), so a late source a few seconds old can
   still be selected over a live one of a lower sentence rank. Its age is shown, and it never is when the delay is
   longer than the path's limit.
4. **What happens at the start?** Now: a line that would be from before the engine started is not taken, so a
   feed 300 s late gives nothing for 300 s. Alternative: start the engine's clock at an offset, which shows it at
   once but changes every time in the engine. Recommendation: not taken. Cost if wrong: one offset.
5. **What is the largest delay?** Now: 600 s. A target is dropped after 20 minutes without news, so 600 s leaves
   a late one at least 10 minutes between reports, and a late report is never so old that it takes a place in a
   full list and is dropped at once. Alternative: 1200 s, for slower satellite feeds. Recommendation: 600 s until
   a real feed needs more. Cost if wrong: one number.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 8 | `engine::inputs::documents::tests` | unit |
| 2 to 6 | `engine::inputs::tests::late_*` | unit, manual clock |
| 7 | `crates/engine/tests/inputs.rs::a_late_connection_is_stamped_early` | loopback |

## Out of scope

- The times of the sentences themselves: #268.
- Saving a setting that a head changes: #275.
