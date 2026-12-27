# SPEC-0161: recent history and predicted positions

- **Charter job:** Navigate (and Review)
- **Decisions:** ADR-0035 (the store and time), ADR-0016 (history)
- **Issue:** #505

## Problem

The store keeps the latest value of each path and the latest report of each target. Nothing can say
where a boat was ten minutes ago, how the wind has been, or where a ship will be in six minutes.

## What is kept

In memory, on the engine's monotonic clock, for one hour.

| What | A point is kept | Limit |
| --- | --- | --- |
| Track of a target | when a report with a position arrives, at least 10 s after the last kept one | 360 a target, 100 000 in all |
| Own track | from the selected position while it is fresh, at most one a second, with the fresh speed and course over ground | 3600 |
| Own values | from the selected value of each path while it is fresh, at most one a second | 3600 a path, 200 000 in all |

- Over the limit for all targets, the track of the target heard longest ago goes first.
- Over the limit for all values, the path with the most samples loses its oldest.
- The target that is the own transponder has no track of its own.
- A gap stays a gap: nothing is kept for a time when there was no fresh value.

## What a client can ask

- `track(subject, from, to)`: the recorded points of the own vessel or of a target, oldest first.
- `values(path, from, to)`: the recorded samples of an own path, oldest first.
- `known(subject, at)`:
  - `at` in the past or now: the latest report at or before `at` (the last one heard, or a recorded
    point), if it was still fresh at `at`; otherwise nothing.
  - `at` in the future: a predicted position, worked out when asked from the last motion: the geodesic
    from the position, along the course over ground, at the speed over ground, turning at the reported rate
    of turn for the first minute and holding the course it then has. Only while the report is
    fresh, and at most one hour after it. A motion with no speed gives nothing; one with no course gives
    a prediction only if its speed is below 0.1 m/s, at the same place.

A target's point also says where the station says its position comes from (by hand, dead reckoning).
A report that no longer gives a position ends the prediction.

A predicted position is a type of its own that names the report it came from. It is never kept.

## Acceptance criteria

1. Position reports of a target give a track in order, with speed, course, source, quality and basis.
2. Reports closer than 10 s add no point.
3. A point older than one hour is gone, and a target with no point left has no track.
4. Each limit holds, and what goes first is as said above.
5. Own values and the own track are recorded from fresh selected values only; a silent source leaves a
   gap, and a value that arrived once is kept once.
6. `known` in the past gives the point that was still fresh then, and nothing in a gap.
7. `known` in the future gives a position along the course at the speed, marked predicted; nothing from
   a stale report or beyond one hour.
8. Asking for a prediction changes no track and no value of the store.
9. A client of a running engine can ask all three.
10. A reported rate of turn bends the prediction for one minute, after which it runs straight. A rate
    that is not reported, or only said to be faster than the sensor can say, leaves the line straight.
    Track points keep the rate.

## Decisions

1. **A turn is taken to go on for one minute.** A rate of turn holds for the manoeuvre in progress, not for
   the hour the prediction may reach: at 20 degrees a minute, 18 minutes would close a circle. Longer
   bends predictions further than ships turn; shorter misses a large ship's course change. Cost if wrong:
   one number.
2. **Collision assessment stays on the straight line.** SPEC-0066's closest approach does not use the
   rate. Changing alarms wants its own spec.

## Out of scope

- History over a restart, coarser steps for older data, UTC placement, late reports and lengths as
  settings: #592.
- Showing tracks and predictions in a head: with the designed screens.
- Forecasts (ADR-0007) and plans (ADR-0032), which have their own stores.
