# ADR-0017: Safety settings that change with conditions

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

Safety margins at night, in poor visibility or when short-handed should be wider: larger CPA and
TCPA limits, deeper safety depth, wider route-check clearance, earlier alarms (#20). If safety
settings are single numbers, this becomes a later patch in each consumer, with the risk that one
of them (alarms, route check, portrayal, routing limits) is missed.

## Options

1. **Single values**, with a manual "night margins" switch added later.
2. **Rules in CEL** (ADR-0008) computing each threshold. Flexible, but an expression per
   threshold is hard to review and easy to get wrong for safety-critical values.
3. **Named settings sets selected by conditions.** Each set is a complete, reviewable list of
   values; a small set of conditions picks the active ones.

## Decision

Option 3.

### Settings and their safe direction

- Each safety setting declares its **safe direction**: larger is safer (safety depth, safety
  contour, CPA, TCPA, route-check clearance, guard-zone radius) or smaller is safer (anchor drag
  radius, maximum wave height and maximum true wind for routing, alarm delays).
- Settings are grouped in **sets** of two kinds (ADR-0020):
  - **Baseline sets**, chosen only by the user: *standard*, or a named baseline such as
    *racing*. One baseline is active. A baseline may be less safe than *standard* only within
    the floor defined for each setting; an active non-standard baseline is always shown.
  - **Condition sets** such as *night*, *reduced visibility*, *heavy weather*, *short-handed*.
    Every value in a condition set must be at least as safe as the *standard* value in that
    setting's safe direction; a less safe condition set is rejected when saved.
- Settings include clearances per chart feature class (land, dangers, lit marks, unlit marks,
  course marks, structures, traffic-scheme boundaries) and under-keel and overhead clearance.
- Each setting's effective value is the **safest** among the active baseline and all active
  condition sets, in its safe direction.

### Conditions

- Conditions switch condition sets on: darkness (sun position from the fix and UTC time, with
  the twilight choice), visibility (manual, or from a sensor), crew mode (manual), heavy weather
  (measured or forecast wind and sea above user thresholds). Conditions never change the
  baseline.
- **Fail safe:** if darkness cannot be computed (no valid position or no valid clock), the night
  set is on. A condition whose input is stale counts as present, not absent.
- **Only the user or engine code may switch a set off.** Conditions from AI models, plugins or
  CEL rules may switch a set on, never off; while such a source says "on", only the user can
  override it, and the override is shown.
- CEL rules (ADR-0008) may switch sets on as a condition; they never compute thresholds.

### Use

- Every consumer (alarms, route check, look-ahead, portrayal of safety depth, routing hard limits)
  reads values through one interface that returns the value and the set it came from. Consumers
  never cache values across a change of conditions.
- The active sets and the reason for each are always visible, and any change raises a caution.
- The night display mode (palette) and the night safety set are separate: one is how the chart
  looks, the other what the engine checks.

## Consequences

- Property tests: for any combination of sets and any setting, the effective value is at least
  as safe as the active baseline and as each active condition set, and never less safe than the
  setting's floor; saving a less safe set fails; unknown darkness
  activates *night*; an AI or plugin source can never make an effective value less safe.
- Alarms, route check, portrayal and routing are tested once per set and per transition.

## Revisit when

Users need a margin that depends continuously on a measurement (for example clearance as a
function of sea state). That would add bounded functions with the same safe-direction rule, not
free expressions.
