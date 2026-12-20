# ADR-0020: Multi-scale routing from dock to dock

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decider:** product owner
- **Amends:** ADR-0006, ADR-0017, ADR-0018 (all Proposed)

## Context

Isochrone routers ask the user for a time step and a heading increment. Small values are slow;
large values miss weather shifts, step over islands and obstructions, and cannot follow a channel.
A real passage needs one route from a berth, through a marina channel and narrow straits, across
an ocean, to another berth, using everything the charts say (depths, vertical clearances, marks,
lights, traffic schemes) and the user's margins for the conditions of each leg. Racing adds
marks that must be left on a given side and margins far tighter than cruising ones.

Separately, several charts of different scales and quality often cover the same water. The chart
on screen depends on zoom and quilting; the router must not depend on what happens to be
displayed.

## Options

1. **Isochrones only, with finer user-chosen steps.** Simple; still slow, still unsafe near land,
   still asks the user a question they cannot answer.
2. **Two routers glued at fixed points** (coastal router to the harbour mouth, weather router
   offshore). Better, but the hand-over point is guessed, so the combined route is not optimal
   and timing errors at the seam propagate.
3. **One time-dependent search with two move generators, adaptive resolution, and checks that do
   not depend on step size.** More design up front; the user sets an accuracy, not a step.

## Decision

Option 3.

### One search, two kinds of moves

- The router (`route`, a core crate) runs one time-dependent search from the start to the goal.
  Its moves come from two generators:
  - **Mesh moves** in constrained water (marinas, channels, straits, island passages): edges of
    the navigable mesh built when charts are compiled, with channel gates from paired lateral
    marks and preferred edges along fairways and recommended tracks.
  - **Isochrone moves** in open water: fans of headings from the performance model (ADR-0015).
- The mesh exposes **portals** where constrained water opens up (harbour mouths, strait ends, a
  channel's last gate). The search chooses the portal and the time it is reached as part of the
  solve; there is no fixed seam.

### Resolution chosen by the router

- **Time step** at each front point is the smallest of: clearance to the nearest hazard divided by
  boat speed; the step allowed by how fast wind, waves and current change along the way; and the
  time step of the forecast in use. Seconds near rocks, hours mid-ocean.
- **Headings** always include the angles that matter for the boat (best upwind and downwind VMG,
  tack and gybe angles, sail crossovers), plus extra headings where the front curves sharply.
- **Pruning** keeps the best point per sector of the front; sectors are narrow near the start and
  near hazards, wide offshore.
- **Accuracy target.** The problem states an accuracy (for example arrival time within 0.5 % or
  10 minutes). The router compares one step with two half steps where results are uncertain and
  refines only where they disagree. There is no user setting for time step or heading increment.

### Checks that do not depend on step size

- A **hazard distance field** (signed distance to the nearest hazard, per hazard class) is built
  when charts are compiled. Every leg is tested as a whole segment against it, never only at its
  end point. A leg that comes within the margin of a hazard is split and retried, so a large step
  can cost accuracy but cannot cross land, a shoal or an obstruction.
- After the search, local optimisation in a corridor removes grid artefacts, then the full route
  check runs against the vector chart features and the safety configuration of each leg.

### Chart features used by the router

The router reads chart features directly, not the rendered chart. At least:

- **Depth:** depth areas and contours, soundings, isolated dangers with their depth (rocks,
  wrecks, obstructions), and S-102 bathymetry where available (ADR-0019), against draft plus
  under-keel clearance plus the predicted water level for the time of passage (ADR-0007).
- **Vertical clearance:** bridges (fixed, opening, with open and closed clearances), overhead
  cables and pipes (safe clearance), against air draft plus a margin, corrected for the predicted
  water level and the clearance's datum. Opening bridges carry schedules where known. Unknown
  clearance is impassable unless the user overrides it for that feature.
- **Marks and lights:** buoys and beacons with category (lateral, cardinal, isolated danger,
  safe water, special), and whether they are lit. Unknown lit status counts as unlit, and a
  navigational warning reporting a light as unlit (S-124) overrides the chart.
- **Regulation:** traffic separation schemes and their direction, restricted and prohibited
  areas, anchoring and fishing restrictions, cautions.

### Choosing chart sources, independent of display

- The compiled store keeps every cell, including overlaps (ADR-0006). For each place, the router
  builds its model from the **best available source**: largest compilation scale (navigational
  purpose band) whose coverage includes it, then better data quality (zone of confidence), then
  newer edition; S-102 is used where it is more detailed than the ENC. Display quilting is a
  separate decision and never changes routing.
- Where only coarse or low-quality data covers a place, **data-quality margins** are added to the
  user's margins: lateral margin from the stated position accuracy and depth margin from the
  stated depth accuracy. Unsurveyed or unknown areas are not navigable unless the user overrides.
- The result records, per leg, which sources were used, so the user can see that a leg relies on
  a 1:350,000 chart or on data of low quality.

### Race courses

- A routing problem may contain a **course**: an ordered list of elements, each one of
  - a **mark** to leave to port or to starboard (rounding or passing),
  - a **gate** of two marks to pass between, optionally in a given direction,
  - a **line** (start or finish) to cross in a given direction,
  - a **keep-out area**.
- Course marks are positions given by the race (race committee or sailing instructions),
  optionally linked to a charted mark; the given position wins when they differ.
- The side is a topological constraint. Each mark adds a virtual barrier on the forbidden side,
  and the search state carries the index of the next course element, so a route cannot satisfy
  the course by passing a mark on the wrong side or out of order.

### Margins per feature class (amends ADR-0017)

- Safety settings include a **clearance per feature class**: land and coastline, dangers, lit
  marks, unlit marks, course marks, structures, traffic-scheme boundaries; plus under-keel and
  overhead clearance. Example: racing by day may allow about 1 m to course marks; night in heavy
  weather may require 0.5 NM from unlit marks.
- ADR-0017 is amended to distinguish two kinds of sets:
  - **Baseline sets** are chosen by the user: *standard*, or a named baseline such as *racing*.
    A baseline may be less safe than *standard*, only within floors defined per setting (never
    zero, never below the data-quality margins), only by explicit user selection, never by a
    condition, AI, plugin or CEL rule. An active non-standard baseline is always shown.
  - **Condition sets** (*night*, *reduced visibility*, *heavy weather*, *short-handed*) are
    switched on by conditions as ADR-0017 describes and can only make values safer. They apply on
    top of the active baseline, safest value wins.
- *Heavy weather* is a condition from measured or forecast wind and sea state above user
  thresholds.

### Conditions per leg (amends ADR-0018)

- The routing problem carries the baseline set, all condition sets and the accuracy target.
- Conditions are evaluated per leg at the time the boat would be there: darkness from position
  and time, heavy weather from the forecast along the leg, visibility and crew mode from the
  user's assumptions. Each leg is checked against the margins that would be active on it.

## Consequences

- The chart compiler writes a routing index next to the display tiles: the navigable mesh with
  portals and gates, hazard distance fields per class and per usage band, a feature index with
  the attributes above, and coverage and quality polygons. Recompiling charts rebuilds it.
- Routes are deterministic for a given problem and data, and their accuracy is measured against
  reference solutions (SPEC-0003).
- The first coastal and weather routing milestones (beta 1) implement this design directly;
  there is no interim fixed-step router.

## Open

- Solve-time budgets per device profile and route class, for a maintainer to add to
  `goals/budgets.toml`.
- Floors for baseline sets (per setting), to be set with sailors before beta 1.
- Datum handling for vertical clearances per producer.

## Revisit when

Reference routes show the accuracy target cannot be met within the solve-time budgets on the
Standard device profile.
