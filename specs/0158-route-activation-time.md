# SPEC-0158: When the active route was activated

- **Charter job:** Navigate, Review
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0030, ADR-0032
- **Issues:** #534
- **Builds on:** SPEC-0143 (the active course), SPEC-0153 (the engine's date), SPEC-0156 (re-dating)

## User story

As a skipper or a racer, I want to know when I started following a route, also after a restart, so that I
can tell how long the passage has taken.

## The activation time

An active route carries the time it was activated: the engine's date (SPEC-0153), in UTC, at the moment
`follow` succeeds. It is the time of the skipper's choice to follow the route, so everything that keeps the
route active keeps the time: arriving at a point, next and previous point, applying route changes, and a
restart. Following a route again, the same one included, is a new activation. A go to has none.

Activating is never refused for want of a date.

## When the date was not yet known

The computer's clock may be wrong until the satellites are heard. SPEC-0156 corrects recorded files then,
and the activation time is corrected the same way, within the run that activated the route:

| Date source at activation | Recorded | Later in the same run |
| --- | --- | --- |
| Computer, checked, or Satellites | the date | nothing changes |
| Computer, unchecked | the computer's clock | at the first satellite time, corrected if more than 2 s off |
| Unknown | nothing | at the first satellite time, filled in |

The corrected time is that satellite time less what the monotonic clock measured since the activation. It
is corrected once. After a restart nothing says how long ago the activation was, so the time stays as it
was saved, or absent.

## Acceptance criteria

1. **Given** a known date, **when** a route is followed, **then** the active route carries that time.
2. **Given** an active route, **when** the course advances on arrival, moves to the next or previous point,
   or applies route changes (also where the point the boat is going to has moved), **then** the time does
   not change.
3. **Given** an active route, **when** a route is followed, the same one included, **then** the time is that
   of the new activation. **Given** a go to, **then** there is none.
4. **Given** a restart, **then** the restored route has the same time, and one that had none has none.
5. **Given** an unknown date, **when** a route is followed, **then** it is followed with no time. **When**
   satellite time is then accepted, **then** the time is that of the activation, and it is saved.
6. **Given** an unchecked computer clock more than 2 s off, **when** a route is followed and satellite time
   is then accepted, **then** the time is corrected and saved. **Given** one within 2 s, **then** it is left.
7. **Given** a time already confirmed by satellite time, **when** a later satellite time differs, **then** the
   time does not change.
8. **Given** a restart before any satellite time, **when** satellite time is accepted, **then** the time does
   not change.
9. **Given** `engine-api`, **then** a client reads the time with the route. `cli` prints it in UTC on the
   course line, and says nothing where there is none.

## Design

`navcore::active_course` takes the date as a value, as it takes the position, and keeps with the course the
monotonic instant of an activation that is not yet confirmed. It reads no clock. `engine-api` gets
`activated: Option<i64>` (milliseconds since 1970) on the followed route and on the saved one. The library's
`active_course` table gets a column, and its schema goes to version 3. No dependency is added. No screen: a
head shows the time once it has a design.

## Budgets

No new entry.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3, 5 to 8 | `navcore::active_course::tests` | unit |
| 4 | `crates/database/tests/library.rs` | integration |
| 1, 5, 6 | `engine` `inputs::tests::course_date` | unit, injected clocks |
| 1, 4 | `crates/engine/tests/api.rs` | integration |
| 9 | `cli` `report::tests` | unit |

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The library's schema goes to version 3**, with no reader for version 2 (ADR-0030). A library made before
   is reported as unreadable and left as it is, saved routes and waypoints included: export them to GPX with
   the older build first. Alternative: a migration that adds the column, which keeps them but is code that
   the pre-alpha rule says not to write. Cost if wrong: anyone with a library who did not export goes back
   to the older build to do it.
2. **The time is kept, not dropped from ADR-0032.** The issue allows either. Dropping it is less code, and a
   recording shows where the boat went, but not when the route was chosen. The reason it was left out, that
   the engine had no date it trusted, is gone since SPEC-0153.
3. **No mark says that a time is unconfirmed.** One saved from an unchecked computer clock, with a restart
   before any satellite time, stays wrong and looks like any other, as recordings do (SPEC-0156).
   Alternative: save the date's source with it, for a head to show. Following needs a fresh position, and the
   receiver that gives it usually gives the time too, so the case is narrow. Cost if wrong: one more field.
4. **A go to has no activation time.** ADR-0032 lists it for the active route only. Alternative: give the
   go to one as well, the same field one level up. Cost if wrong: that move.
5. **Applying route changes is not a new activation.** The skipper is still on the passage they started.
   Alternative: the time of the newest copy. Cost if wrong: one line.
6. **2 s**, as SPEC-0153 and SPEC-0156.

## Out of scope

Elapsed time or average speed since activation, and showing the time in the display zone: a head decides
both with its design. A history of past activations: recordings and tracks are Review's record.
