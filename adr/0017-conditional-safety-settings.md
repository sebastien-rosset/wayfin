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
   values; a small set of conditions picks the active one.

## Decision

Option 3.

- Safety settings (safety depth and contours used for checks, route-check clearance, CPA and
  TCPA limits, guard zones, anchor drag radius, routing hard limits) are grouped in **sets**:
  for example *standard*, *night*, *reduced visibility*, *short-handed*.
- **Conditions** select the active set: darkness (computed from sun position and time, with
  twilight choice), visibility (manual or from sensors), crew mode (manual). When several apply,
  each value takes the **most conservative** of the active sets. Sets can only widen margins
  relative to *standard*; a set that would narrow one is rejected when saved.
- Every consumer reads values through one interface that returns the value and the set it came
  from. Consumers never cache values across a change of conditions.
- The active set and the reason for it are always visible, and a change raises a caution.
- CEL rules (ADR-0008) may select a set as a condition; they do not compute thresholds.

## Consequences

- Alarms, route check, portrayal and routing take the active settings as an input, which is
  also how they are tested (one test per set and per transition).
- The night display mode (palette) and the night safety set are separate: one is how the chart
  looks, the other what the engine checks.

## Revisit when

Users need a margin that depends continuously on a measurement (for example clearance as a
function of sea state), which would add a bounded function type rather than free expressions.
