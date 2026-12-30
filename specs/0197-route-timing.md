# SPEC-0197: The timing of a route check, and margins at night

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0017, ADR-0018, ADR-0020, ADR-0021
- **Issues:** #773. Builds on SPEC-0193 and SPEC-0194.

## User story

As a skipper or racer, I want to check a route either without saying when I will sail it, or for a
departure or an arrival time, so that the same profile serves both and a leg sailed in the dark keeps
the wider margins I gave for the night.

## What this is

The timing is an input of each calculation, beside the profile, and never part of a profile:

| Timing | Meaning |
| --- | --- |
| any | no time: whatever holds at every time the route might be sailed |
| departing | leaves the first point at a time, at a speed |
| arriving | reaches the last point at a time, at a speed |

A time is in UTC. The speed, 0.25 to 50 m/s as in SPEC-0173, is over the ground and the same on every
leg. A time is from 1970 to the end of 2099, and so is every time of a leg.

## Night margins of a profile

A profile document may hold a table of the settings that differ at night (ADR-0021):

```toml
schema = 1
name = "Cruise"
unlit_marks = 40

[night]
unlit_marks = 150
```

Any setting of SPEC-0194 may be in it, within the same limits. What it does not state takes the night
value of Standard, where Standard has one: **50 m from unlit marks**. A setting at night is the safer
of its value by day and its value at night (ADR-0017), so a night table never makes a margin less
safe than by day. A setting that is less safe than Standard's night value is named `night.<name>`, unless it is the
same by day and the day's name already says so.

## When night begins

A profile may say at which height of the sun its night begins and ends (ADR-0017):

| `night_begins` | The sun's centre is below |
| --- | --- |
| `sunset` (the default, and Standard) | -0.833° |
| `civil` | -6° |
| `nautical` | -12° |
| `astronomical` | -18° |

It holds at dusk and at dawn, for checks and for routes. It is one value for the profile, not a part of
the night table. Anything later than `sunset` shortens the night, so it is less safe than Standard and is
named `night_begins`.

## Each leg

- **Any:** every leg keeps the night margins, since a leg may be sailed in the dark (ADR-0017: the night
  set is on when darkness cannot be computed).
- **Departing or arriving:** each leg has the times at which it is begun and ended, from its length on
  its own path and the speed. It is a night leg when at some moment of it the sun is below the height
  at which the profile's night begins where the boat then is. A night leg keeps the night margins and
  any other the margins of the day.

**Water level.** There is no prediction yet (#757), so every timing takes the charted depths from chart
datum with no tide credit, and overhead clearances as charted, as SPEC-0193 says. When there are
predictions, **any** takes the lowest predicted level for depths and the highest for overhead
clearances, and a timed check takes the level at the time of each leg (ADR-0020).

## Through `engine-api`

A client gives the timing with the boat and the profile. The answer holds, besides SPEC-0194's, the
profile's settings at night and, for each leg, when it is begun and ended (absent for **any**) and
whether it kept the night margins.

## Acceptance criteria

1. **Given** a place and a time, **then** the height of the sun is within 0.1° of an independent
   almanac's.
2. **Given** a document with a night table, **then** each setting at night is the safer of day and
   night; **given** a value outside its limits or an unknown name in it, **then** the document is
   refused and the fault is named.
3. **Given** a route and a departure, **then** each leg has its times; **given** an arrival, **then**
   the last leg ends at it.
4. **Given** legs by day, by night, and across sunset or sunrise, **then** only those with a moment of
   darkness are night legs.
5. **Given** no timing, **then** every leg is a night leg and has no times.
6. **Given** a speed or a time that is not allowed, **then** the check is refused.
7. **Given** a mark farther than the day margin and nearer than the night margin, **when** a client
   checks by day, by night and with no timing through `engine-api`, **then** it is found in the last
   two only, on the legs that are night legs.
8. **Given** a document with `night_begins`, **then** the profile has it, and any value but `sunset` is
   named as less safe than Standard; **given** none, **then** it is `sunset`; **given** another word, or
   the setting in the night table, **then** the document is refused.
9. **Given** a leg sailed between sunset and the end of civil twilight, **then** it is a night leg with
   `sunset` and a day leg with `civil`, `nautical` or `astronomical`.

## Design

No UI. No new dependency. The sun is computed in `geodesy`, the times and night legs in `route`.

## Budgets

None of `goals/budgets.toml` changes.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **With no timing, the night margins apply.** Alternative: the margins of the day. A route checked
   with no time may well be sailed at night, and then day margins are too narrow without anyone
   knowing; night margins may close a passage that is fine by day, which giving a time opens.
   Recommended: night. Cost if wrong: routes reported as not clear that a day sail would pass.
2. **A leg is day or night as a whole** (ADR-0020), so a long leg that sails into the dusk keeps the
   night margins all along. Recommended as the ADR has it. Cost: a point added to the route near
   sunset narrows that.
3. **Night is sunset to sunrise unless the profile says a twilight, with no allowance for running
   late.** A leg that ends a minute before sunset keeps the day margins, although a slower boat or a
   wait would put it in the dark. Alternative: a buffer of time on each side. Recommended: sunset,
   since it is the earliest of the four, and a buffer as a setting of the profile if sailors want it.
   Cost if wrong: day margins on the end of a late passage.
4. **One speed for the route**, given with the time. Alternative: a speed for each leg. The router
   will take the boat's performance (ADR-0015, #711), so one speed is enough for checking a drawn
   route. Cost if wrong: legs timed as day that a slow leg would make night.
5. **Standard at night** keeps 50 m from unlit marks instead of 30: the same as from land and
   dangers, since an unlit mark in the dark is no better seen than a rock. Not tried with sailors.
   Cost if wrong: a number. With no timing this is what Standard applies.
6. **Times from 1970 to 2099.** The calendar of the store starts in 1970, and the formula of the
   sun's place is accurate for some decades around 2000. Cost if wrong: a constant.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `geodesy::sun::tests` | unit |
| 2 | `route::profile::tests` | unit |
| 3 to 6 | `route::timing::tests` | unit |
| 7 | `crates/engine/tests/charts/profiles.rs` | integration |
| 8 | `route::profile::tests` | unit |
| 9 | `route::timing::tests`, `route::router::tests` | unit |

## Out of scope

Reduced visibility, heavy weather and short-handed: #777. Water levels and tides: #757. A screen for the
timing: #779. A speed from the boat's performance, and waiting on the way: #711.
