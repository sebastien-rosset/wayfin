# SPEC-0370: Implausible positions and speeds are marked suspect

- **Charter job:** Navigate
- **Owner:** maintainer
- **Decision records:** ADR-0013

## User story

As a skipper, I want a position that jumps across the chart or a speed no boat can reach to be
marked as doubtful, so that nothing acts on it as if it were true.

## Acceptance criteria

The check is per source and per key of the own vessel. "The limit" is 100 kn (51.444 m/s): faster
than the fastest sailing craft and ordinary powerboats, so a real movement never trips it. "The
margin" is 100 m: well above the scatter of a satellite receiver, so that two fixes a few
milliseconds apart are not doubted.

1. **Given** a source whose last good position is known, **when** its next position is farther from
   it than the margin plus the limit times the time between them, **then** the value is stored,
   returned, and marked suspect. It is never dropped.
2. A position within that distance is good, and so is the first position of a source.
3. A position that comes back within the distance of the last good one is good at once.
4. **Given** suspect positions that are consistent with each other (each within the distance of the
   one before), **when** the fifth of them arrives, **then** it is good and the source goes on from
   there: a real correction of a receiver is accepted.
5. A speed over ground or through water above the limit is suspect, however often it repeats.
6. A source that said it has no valid data keeps its last good position: silence does not make a
   jump plausible beyond what the elapsed time allows.
7. A store that was not asked to check marks nothing; the engine's store asks.
8. A value its source already calls suspect stays suspect and does not move the reference.

## Budgets

The check is one geodesic-free distance estimate per position report and stays within the store's
apply budget.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8 | `navcore::store::tests::plausibility` | unit |

## Out of scope

- A regression test from a recorded jump of a real log, limits from the boat's profile, a heading
  that flips, and preferring another source over a suspect one: see the follow-up issue.
