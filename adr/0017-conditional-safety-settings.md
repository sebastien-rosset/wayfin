# ADR-0017: Safety settings that change with conditions

- **Date:** 2026-12-20; AI clients under the user's policy 2026-12-23 (ADR-0003)
- **Decider:** product owner
- **Amended by:** ADR-0020 (clearance classes, floors), ADR-0021 (routing profiles)

## Context

Safety margins at night, in poor visibility, in heavy weather or when short-handed should be
wider: larger CPA and TCPA limits, deeper safety depth, wider clearances, earlier alarms (#20).
Racing by day needs the opposite for course marks: rounding a mark at about a metre. If safety
settings are single numbers, each of these becomes a later patch in each consumer, with the risk
that one of them (alarms, route check, portrayal, routing limits) is missed.

## Options

1. **Single values**, with manual switches added later.
2. **Rules in CEL** (ADR-0008) computing each threshold. Flexible, but an expression per
   threshold is hard to review and easy to get wrong for safety-critical values.
3. **Named settings**: user-chosen settings (routing profiles, ADR-0021, for routing; one set of
   alarm settings), plus partial condition overrides switched on by conditions.

## Decision

Option 3.

### Settings, safe direction and floors

- Each safety setting declares its **safe direction**: larger is safer (safety depth, safety
  contour, CPA, TCPA, clearances per class, under-keel and overhead clearance, guard-zone
  radius) or smaller is safer (anchor drag radius, maximum wave height and maximum true wind for
  routing, alarm delays).
- Clearances are per chart feature class (land and coastline, dangers, lit marks, unlit marks,
  course marks, structures, traffic-scheme boundaries), measured from the hull (ADR-0020).
- Each setting has a **floor**: an engine constant in its safe direction (a minimum for
  larger-is-safer, a maximum for smaller-is-safer), greater than zero. No user, set, plugin or AI
  can change a floor.

### Where settings come from

- **Routing and route-check settings** come from the routing profile in use (ADR-0021): the
  profile of the route being planned, or underway the profile of the active route, else the
  default profile. Profiles are created, chosen and activated by the user, or a client the user's policy grants it
  (ADR-0003), and may be less
  safe than the shipped *Standard* template, never beyond a floor.
- **Alarm settings** (CPA, TCPA, guard zones, anchor watch, alarm delays) are one set edited by the user or a granted client,
  never changed by routing profiles.
- Conditions, plugins and CEL rules never select or change the profile in use. An AI client does so
  only when the user's policy grants it (ADR-0003).

### Condition sets

- Condition sets (*night*, *reduced visibility*, *heavy weather*, *short-handed*) are partial:
  each lists only the settings it changes. For routing settings they are part of each profile;
  alarm settings have their own.
- The **effective value** of a setting is the safest, in its safe direction, among its own value
  (from the profile or the alarm settings) and the active condition sets that list it. A
  condition set can only add safety.
- Conditions switch condition sets on: darkness (sun position from the fix and UTC time, with the
  twilight choice), visibility (manual, or from a sensor), crew mode (manual), heavy weather
  (measured or forecast wind and sea above user thresholds, with hysteresis).
- **Fail safe:** if darkness cannot be computed (no valid position or no valid clock), the night
  set is on. A condition whose input is stale, or a forecast past its horizon, counts as present.
- **Only the user or engine code may switch a condition set off.** Conditions from AI models,
  plugins or CEL rules may switch a set on, never off; while such a source says "on", only the
  user can override it, and the override is shown.
- CEL rules (ADR-0008) may switch condition sets on; they never compute thresholds.

### Use

- Every consumer (alarms, route check, look-ahead, portrayal of safety depth, routing) reads
  values through one interface that returns the effective value and the sets it came from.
  Consumers never cache values across a change of conditions or profile.
- The profile in use and the active condition sets, and the reason for each, are always visible,
  and any change raises a caution.
- The night display mode (palette) and the night condition set are separate: one is how the chart
  looks, the other what the engine checks.

## Consequences

- Property tests: for any profile or alarm settings, any combination of condition sets and any
  setting, the effective value is at least as safe as its own value and each active condition
  set's value, and never beyond the floor; settings beyond a floor fail to save; unknown darkness
  activates *night*; an AI, plugin or CEL source can never make an effective value less safe;
  alarm settings never depend on the routing profile.
- Alarms, route check, portrayal and routing are tested once per set and per transition.

## Revisit when

Racing needs relaxed alarm settings (for example CPA in close-quarters starts), or users need a
margin that depends continuously on a measurement (for example clearance as a function of sea
state). The latter would add bounded functions with the same safe-direction rule, not free
expressions.
