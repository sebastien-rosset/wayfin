# SPEC-0098: True wind computed two ways

- **Charter job:** navigate, monitor
- **Owner:** maintainer
- **Decision records:** ADR-0013 (derived values)
- **Issue:** #331 (part of #128)
- **Builds on:** SPEC-0006 (store), SPEC-0031 and SPEC-0064 (what fills the inputs)

## User story

As a sailor whose instruments give only apparent wind, or only one kind of true wind, I want the true wind over
the water for my sails and the true wind over the ground to compare with the forecast, each named for what it
is, so that current never fools me.

## Behaviour

The engine computes two winds from the selected values of the own vessel. They differ by current and leeway,
so they have their own paths and neither is ever filled from the other's inputs.

| Wind | Inputs | Fills |
|---|---|---|
| Over the water | apparent angle and speed, speed through water | `environment.wind.angleTrueWater`, `speedTrue` |
| Over the ground | apparent angle and speed, true heading, COG true, SOG | `environment.wind.directionTrue`, `speedOverGround`, `angleTrueGround` |

With apparent speed `A` from angle `a` off the bow (positive to starboard):

- **Over the water.** The boat moves at `S` along its heading (leeway is not corrected). The wind comes from
  `(x, y) = (A cos a - S, A sin a)`; its speed is the length and its angle `atan2(y, x)`.
- **Over the ground.** With heading `h`, course `c` and speed over ground `G`, north and east:
  `(n, e) = (A cos(h + a) - G cos c, A sin(h + a) - G sin c)`. Speed over the ground is the length, the
  direction it comes from `atan2(e, n)` in [0, 2π), and the angle off the bow is that direction less `h`, in
  (-π, π].

The true heading is `navigation.headingTrue`, or else magnetic heading plus variation. When `G` is under
0.25 m/s and there is no COG, or only one heard before that `G`, the boat counts as not moving.

**Which value wins.** A computed value is one more source of its path, `derived:true-wind-water` or
`derived:true-wind-ground`, ranked after every instrument: what an instrument sends is shown when there is one.

**Freshness.** A value is computed at the next tick of the store after an input changes, when every input is fresh, of good quality and not
itself computed (but for the variation from the magnetic model, SPEC-0148). It carries the time of its oldest input and a timeout of 2 s, so it goes stale when an input
does. An input that is missing, stale, suspect or void gives no computed value: nothing stands in for it.

## Acceptance criteria

1. **Given** a boat making 5 m/s through the water with 5 m/s apparent from dead ahead, **then** the wind over
   the water has speed 0; with 5 m/s apparent on the starboard beam it has speed 7.07 m/s at +135°.
2. **Given** a current, so that COG and SOG differ from heading and water speed, **then** each wind matches its
   own vector sum and the two differ.
3. **Given** magnetic heading and variation and no true heading, **then** the wind over the ground is computed
   from their sum.
4. **Given** no speed through water, **then** there is no computed wind over the water, whatever SOG says.
5. **Given** an instrument's value on a path, **then** it is selected and the computed one is kept beside it;
   when the instrument goes stale, the computed one is selected.
6. **Given** an input that goes stale, void or suspect, **then** the computed value goes stale no later than
   that input would, and no new one is made from it.
7. A property test: for any finite inputs the results are finite and in range.
8. **Given** an input that moves to a source whose value is older than what the wind was last computed from, **then**
   there is no computed value until that source speaks again.
9. **Given** a boat that stops, so that SOG is under 0.25 m/s and the receiver sends no course, **then** the
   wind over the ground is computed with the boat not moving at once, not from the old course.

## Budgets

The computation is a few operations at each tick of the store; no new entry in `goals/budgets.toml`.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `navcore::wind::tests` | unit |
| 5, 6 | `navcore::wind::tests` with the store | unit |
| 7 | `navcore::wind::tests` | property |
| 8, 9 | `navcore::wind::tests` with the store | unit |
| 1 to 5, end to end | `engine::inputs::tests` | unit |

## Out of scope

Heel, mast rotation, upwash, leeway and sensor height (calibration, #15); other derived values (#128); sending
computed wind to the boat's networks (#74); how a head labels the two winds (with the head's own spec, #357). MWD and MDA speeds on the over-water path (#359) and computed values
in a recording of chosen connections (#360).

## Decisions

1. **No speed over ground in place of water speed.** Without a log there is no wind over the water. Garmin uses
   SOG then and marks it less accurate. Recommended: no substitute, as the two winds answer different
   questions. Cost: a boat with no working log gets no wind for sail choice unless its instruments send one.
2. **Instruments first.** Their value may be calibrated in the instrument. The alternative is to prefer the
   engine's, which is consistent across boats but has no calibration yet. Recommended: instruments first.
3. **Leeway ignored.** There is no leeway sensor on most boats. PGN 128000 could be added later. Cost: a few
   degrees of angle upwind.
4. **Where it lives.** A pure function in `navcore`, called by the engine after a report, beside the store. The
   alternative is inside `ingest`'s mappers, which see one connection only and cannot combine inputs.
