# SPEC-0340: Removing old forecast runs

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0038
- **Issues:** #1061 (tracker #988). Builds on SPEC-0220, SPEC-0221 and SPEC-0261.

## User story

As a skipper or racer, I want old forecast runs to go by themselves, so that a week of downloads does not
fill the computer's disk, and I never lose the only forecast I have.

## What this is

Two datasets are of one **series** when they are the same centre, model and member, or the same current or
water level product of the same area name. After a download or an email reply has added to the store, the
engine removes the datasets that the rule below marks. A file that the user imports removes nothing.

A dataset is removed when either holds:

- **Past:** its series has a later run, and its last valid time is more than 48 hours ago.
- **Replaced:** two later runs of its series each cover it. A later run covers it when it has all its
  quantities, its area holds all of that area and its last valid time is not earlier.

So the newest run of a series is never removed, and neither is the run before it while it is not past.

## Acceptance criteria

1. **Given** the newest run of a series, **then** it is never removed, however old.
2. **Given** a run with a later run of its series and a last valid time more than 48 hours ago, **then**
   it is removed. At exactly 48 hours it stays.
3. **Given** two later runs that each cover a run, **then** it is removed. With one such run it stays.
4. **Given** later runs that lack a quantity, part of the area or the last valid time of a run, **then**
   they do not count as covering it, also for an area across the 180° meridian.
5. **Given** runs of another series (another centre, model or member, product or area name), **then** they
   change nothing.
6. **Given** a download that added fields, **then** the marked datasets are gone when it returns.
   **Given** an import of the user's file, **then** nothing is removed.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `envstore/src/retention/tests.rs` | unit |
| 6 | `engine/src/forecast/tests.rs` | integration |

## Out of scope

- Keeping a run the user wants for review: a recording keeps what was used (ADR-0016).
