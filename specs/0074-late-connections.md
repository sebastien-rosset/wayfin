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

- A connection argument may say `late=SECONDS`, a whole number from 1 to 3600, after the kind, as a gateway's
  format is said: `feed=tcp+late=300:host:port`, `sat=udp+ydraw+late=60:0.0.0.0:1457`. Each at most once.
- What such a connection gives is stamped **that much before it was read**. Its age, its freshness, the choice
  among sources and the 20 minutes of a target then follow from the rules there already are. A target that the
  boat's own receiver has heard since is not moved back (SPEC-0066, times).
- A line that would be stamped before the engine started is not taken: the store has no time before that.
- Joining the parts of a message (AIS sentences, fast packets) and SPEC-0073 use the time of reading.

## Acceptance criteria

1. **Given** each form above, **then** it parses; `late=0`, `late=3601`, a sign, a fraction, `late` alone, or one
   given twice is refused with the argument. Without it the connection is not late.
2. **Given** a connection that is 300 s late, **when** a class A position is read at 1000 s, **then** its target's
   motion was received at 700 s and is not fresh.
3. **Given** a position of the same ship from the boat's own receiver at 900 s, **then** a late one read at 1000 s
   does not replace it.
4. **Given** a connection that is 2 s late, **then** its position is live, 2 s old, and stale 3 s after it was read.
5. **Given** a connection that is 10 s late, **then** its position is never selected, and an RMB from it gives no
   received course.
6. **Given** a line read less than the delay after the engine started, **then** the store gets nothing from it,
   and the line is still counted.
7. **Given** a connection argument with `late`, **then** the running engine stamps its values that much early.

## Design

No UI. `settings::Connection` gets `late`; `Pipeline::set_late` takes it and stamps what it gives the store.

## Budgets

None.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **One figure for a connection, not the times of the sentences.** A tag block's time is the sender's UTC, and
   the engine has no trusted UTC to compare it with; most feeds send none. A figure too small shows an old
   position as newer than it is; one too large marks a current one stale. Measuring each line is #268.
2. **The time is moved, not the data marked.** Alternative: a flag that readers must honour, which every head and
   alarm would have to remember. Cost if wrong: one place in the pipeline.
3. **Nothing from before the engine started.** So a feed 300 s late gives nothing for the first 300 s.
   Alternative: start the engine's clock at an hour, which changes every time in the engine. Cost if wrong:
   one offset.
4. **1 to 3600 s.** A target is dropped after 20 minutes without news, so more than that already shows no
   ship; an hour leaves room for values with longer limits. Cost if wrong: one number.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine::inputs::settings::tests::late_*` | unit |
| 2 to 6 | `engine::inputs::tests::late_*` | unit, manual clock |
| 7 | `crates/engine/tests/inputs.rs::a_late_connection_is_stamped_early` | loopback |

## Out of scope

- The times of the sentences themselves: #268.
- Changing the setting while the engine runs, and saving it: #211.
