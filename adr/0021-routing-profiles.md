# ADR-0021: Named routing profiles

- **Date:** 2026-12-20; AI clients under the user's policy 2026-12-23 (ADR-0003)
- **Decider:** product owner
- **Amends:** ADR-0017, ADR-0018, ADR-0020. Replaces the "baseline sets" of
  ADR-0017 and ADR-0020.

## Context

Routing has many knobs: clearances per feature class, under-keel and overhead clearance, wind
and sea limits, comfort and risk weights, motoring rules, allowed sails, sail-change penalties,
waiting, daylight preferences, accuracy. Good defaults matter more than the knobs, and sailors
think in situations ("inshore race", "solo passage", "family cruise", "delivery"), not in a
binary race or cruise mode. The same situation recurs across many routing computations, so the
settings must be named, saved and reused.

## Options

1. **Fixed modes** (race, cruise) with a few overrides. Simple, but never fits a real boat and
   crew, and overrides get lost between computations.
2. **Settings on each routing request only.** Flexible, but every computation re-enters the same
   values and results are hard to compare.
3. **Named, versioned profiles** created and saved by the user, with built-in templates as
   starting points, referenced by each routing computation.

## Decision

Option 3.

### What a profile holds

A routing profile is a named, user-owned set of routing settings, each with a default:

- **Clearances** per feature class (land and coastline, dangers, lit marks, unlit marks, course
  marks, structures, traffic-scheme boundaries), under-keel clearance and overhead clearance,
  measured from the hull (ADR-0020). There are two sets (ADR-0020): **passage**, where each
  clearance has a wanted value and a minimum, and **close quarters**, for leaving and arriving,
  with its own clearances, under-keel clearance, data-quality margin and length limit. Passage
  clearances may be set in nautical miles.
- **Condition overrides:** for each condition (night, reduced visibility, heavy weather,
  short-handed), the settings it changes in this profile, and the thresholds that trigger heavy
  weather. A race profile and a solo-cruise profile can have different night clearances. Each set
  has its own overrides: the night margins of passage do not close a marina.
- **Manoeuvres:** wider passage clearances around a tack or a gybe, which conditions may widen.
- **Hard limits:** maximum true wind and gust, maximum significant wave height, no-go upwind
  angle, and similar.
- **Preferences and costs:** weights for time, comfort and risk; avoid gybes at night; prefer
  daylight landfall; preference for or against ship channels, fairways and recommended tracks
  where the boat can safely go outside them; whether to avoid traffic separation schemes when a
  route around them exists, the margin to keep from schemes not used, and the tolerance for
  crossing lanes at right angles (COLREGs Rules 9 and 10 apply unless the profile switches them off; ADR-0020, ADR-0042);
  the wave-height to depth fraction treated as breaking seas on shoals.
- **Boat use:** allowed sail configurations, reefing policy, multipliers on sail-change and
  manoeuvre costs (higher when short-handed), motoring rules (when to motor, engine speed, fuel
  limit), whether holding position or anchoring to wait is allowed.
- **Computation:** accuracy target, solve-time limit, and compute tier (ADR-0009). A race profile
  can favour a fast answer; a passage-planning profile can allow minutes for a precise one.

### Templates, versions and use

- The app ships **templates** with good defaults (for example *Standard*, *Inshore race*,
  *Offshore race*, *Cruise*, *Solo cruise*, *Delivery*). The user creates profiles from a
  template or from another profile, and edits and saves them. Templates are not edited in place.
- A profile has **immutable versions**; saving creates a new version. A routing problem
  (ADR-0018) names a profile version, plus any per-computation overrides the user made, which are
  listed in the result. Results show the profile name and version.
- **One default profile** (initially *Standard*) applies wherever no other profile is chosen.
- **Underway**, the route check and look-ahead use the profile version of the active route. When
  no route is active, or the active route ends or is deactivated, they use the default profile,
  so race clearances never linger after a race. The profile in use is always shown.
- Profiles sync with other user data (routes, settings) between devices on the boat.

### Safety rules

- **Floors** are engine constants per setting, in its safe direction (ADR-0017). Every value in
  a profile, template or override stays within the floors; a profile outside a floor is rejected
  when saved.
- A profile with any safety setting less safe than the shipped *Standard* template is marked as
  such wherever it is shown or in use.
- **The skipper decides.** A close-quarters value less safe than the passage one is the ordinary
  case and is not by itself marked. Warnings say where a route came nearer than wanted.
- **Conditions only add safety.** Within a set of a profile, the effective value of a setting is the safest
  among the profile's own value and the condition overrides that are active and list it.
- **The user** creates, edits, selects or activates profiles, or a client the user's policy grants
  it (ADR-0003), an AI one included. Without that grant a model proposes a profile or a change, shown
  to the user to accept. Plugins propose and never apply one. Plugins may
  ship templates, which the user must save as a profile before use. Values from AI, plugin or CEL
  sources in a routing problem only tighten (ADR-0020).
- Alarm settings (CPA, TCPA, guard zones, anchor watch, alarm delays) are not part of routing
  profiles; they follow ADR-0017.

## Consequences

- ADR-0017 keeps safe directions, floors, conditions and the fail-safes, and applies them to
  alarm settings and, through profiles, to routing settings.
- ADR-0018's routing problem names a profile version instead of carrying loose settings.
- Batches (ADR-0018) can vary the profile, so the same passage can be compared under *Cruise*
  and *Delivery*.
- Property tests: any profile within floors saves and any outside fails; for any profile and any
  combination of active conditions, effective values are at least as safe as the profile's own;
  a profile change by a non-user source is never applied; deactivating a route returns the route
  check to the default profile.

## Open

- The template list and their defaults, set with sailors before beta 1.
- Whether alarm settings should get named profiles of their own (for example a close-quarters
  race start).

## Revisit when

Passage and close quarters are not enough: users routinely need other settings for particular
legs or areas, such as margins saved for a home berth or a known anchorage.
