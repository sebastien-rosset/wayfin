# ADR-0020: Multi-scale routing from dock to dock

- **Date:** 2026-12-20
- **Decider:** product owner
- **Amends:** ADR-0006, ADR-0017, ADR-0018. Settings come from routing profiles
  (ADR-0021). Replaces the raster mask and the fixed
  coastal seam described in `docs/plan.md`.

## Context

Isochrone routers ask the user for a time step and a heading increment. Small values are slow;
large values miss weather shifts, step over islands and obstructions, and cannot follow a channel.
A real passage needs one route from a berth, through a marina channel and narrow straits, across
an ocean, to another berth, using everything the charts say (depths, vertical clearances, marks,
lights, traffic schemes) and the user's margins for the conditions of each leg. Racing adds
marks that must be left on a given side and margins far tighter than cruising ones.

Several charts of different scales and quality often cover the same water. The chart on screen
depends on zoom and quilting; the router must not depend on what happens to be displayed.

## Options

1. **Isochrones only, with finer user-chosen steps.** Simple; still slow, still unsafe near land,
   still asks the user a question they cannot answer.
2. **Two routers glued at fixed points** (coastal router to the harbour mouth, weather router
   offshore). The hand-over point is guessed, so the combined route is not optimal and timing
   errors at the seam propagate.
3. **One time-dependent search with several kinds of moves, adaptive resolution, and hazard
   checks that do not depend on step size.** More design up front; the user sets an accuracy,
   not a step.

## Decision

Option 3. Safety rules come first in this record; the search design follows.

### Safety rules for every route

- **Every route is checked by the engine** before it is shown as valid, whatever produced it
  (this router, a plugin optimiser, an offloaded solve, a route the user drew): a vector route
  check of each leg against the chart features below, under the effective settings of that leg.
- **Validity names its assumptions:** the routing profile version and the condition sets used per
  leg, and the chart sources per leg. Activating a route re-checks it if its profile, the charts
  or the water-level data changed since it was checked.
- **Inputs from non-user sources only tighten.** Hard limits and settings in a routing problem
  that come from AI models, language models, plugins or CEL rules can only make the effective
  settings safer. The profile in a problem must come from a recorded user selection (ADR-0021).
- **Hard limits are never relaxed by the router** (ADR-0018). What it may do is choose between the
  margins the user set for passage and for close quarters, and warn, as the next section says.

### Two sets of margins: on passage and in close quarters

A skipper leaves a marina or an anchorage slowly, very close to things and with little water under
the keel, and takes responsibility for it. The same skipper may want a mile off the coast when
gybing at night in a strong wind. One set of margins cannot serve both: the wide one finds no way
out of a berth, and the narrow one is unsafe at sea. Both are the skipper's to choose, in the
routing profile (ADR-0021), and the route says plainly where it could not keep them.

- **On passage** each clearance has a **wanted** value and a **minimum**. The route keeps the
  wanted value wherever a way exists that does, and comes nearer, never past the minimum, where the
  way needs it (a strait narrower than twice the wanted value), with a warning that names the place
  and the distance kept. There it keeps as far from things on every side as the water allows, so
  in a narrow passage it runs near the middle and does not hug the side that shortens it.
- **The least bad way.** Where no way keeps the minimum (a pass narrower than twice it), the route
  is still given, with the warnings. It gives up as little as it can: first the way whose worst
  place is farthest from things, then the least length below the minimum, and near the middle of
  what it passes through. It may give up the clearances from land, structures, marks and dangers,
  the depth wanted under the keel and the data-quality margin, never a charted depth down to the
  draft, and nothing on the list of what is never given. A way that keeps the minimum is preferred
  however much longer it is; a skipper who wants the pass lowers the minimum for that computation.
  Activating a route below the minimum asks the user to accept it.
- **In close quarters** the profile's close-quarters values apply: clearances, depth under the
  keel and the data-quality margin, which there may be zero.
- **Where close quarters are** is not guessed from a chart symbol. The router first looks for a
  route that keeps the passage minimum everywhere. Only where none leaves the start, or reaches the
  goal, does the close-quarters set apply, from that end to the first water from which the passage
  set holds. A berth, a basin behind a narrow entrance and an anchorage are all found this way. It
  has a length limit set in the profile.
- **When even that is not enough** (a basin charted shallower than the draft in which the boat is
  floating), the close-quarters leg may still be given, with a warning at each place: the clearances
  from land, structures, marks and dangers; the depth under the keel and the charted depth of an
  area, unknown depth and drying ground included; the minimum detail of chart; unsurveyed water; a
  lock or gate that opens. The deepest charted way is taken. Activating a route with such a warning
  asks the user to accept it.
- **Never given, in any set.** A route does not cross charted land, coastline or the charted line
  or area of a structure; does not pass over a rock, wreck, obstruction or pile shallower than the
  draft or of unknown depth; does not pass a bridge or cable without the overhead clearance; does
  not cross water that no chart covers; and does not enter a prohibited area, a user exclusion
  zone, a race keep-out area or a new danger of a navigational warning. If no way remains, there is
  no route, and the result says what closes it.
- **Position off the water.** A position that charts as land or on a structure, from the error of
  the position fix or of the chart, is joined to the nearest charted water by a straight piece,
  marked as such, with its own length limit.
- **Water levels.** Once they are predicted, close-quarters legs use them and may wait at the berth
  for them, as any leg does.
- **What the result says.** Each leg names the set it was searched under and each place where a
  wanted value or a set was not kept. These are kept with the route when it is saved, activated or
  exported. No course along a close-quarters leg,
  or along a leg below a passage minimum, is sent to the autopilot.

### Chart features used in routing and in the route check

The router reads chart features, never the rendered chart.

- **Depth.** A place is deep enough when
  `charted depth + predicted water level ≥ draft + under-keel clearance`. Charted depth comes
  from depth areas and contours, soundings, isolated dangers with their depth (rocks, wrecks,
  obstructions), and S-102 where available (ADR-0019). Water level may be negative. With no
  water-level prediction, or one that is stale or past its horizon, the predicted level is taken
  as zero above chart datum, or the lowest predicted level for the period if that is lower; no
  tide credit is ever assumed.
- **Dredged areas with no charted depth.** A dredged area that charts no depth is taken to be as
  deep as the shallowest depth area or dredged area that shares an edge with it in its cell: it was
  dredged to be at least as deep as the water it was cut through. The result says which depth was
  taken and that the chart does not state it. Where no area of known depth adjoins it, its depth
  is unknown.
- **Vertical clearance.** A structure can be passed under when `charted clearance − rise of water
  above the clearance datum ≥ air draft + overhead clearance`. Bridges use their closed clearance
  unless an opening is scheduled; opening schedules come from the user or a local-knowledge source,
  not from the ENC. Overhead cables and pipes use their safe clearance. A routing profile may opt
  in to passing a cable that charts no safe clearance on its charted vertical clearance, less a
  further margin that the profile states; it is off unless the user sets it, such a cable is named
  in the result as passed on a clearance that is not a safe one, and no input from a non-user
  source may set it. A cable with no clearance at all stays impassable. If the separation between
  the clearance datum and the water-level datum is unknown, the water is taken at the highest level
  of the period (no credit for low water). An unknown clearance is impassable unless the user
  overrides it for that feature.
- **Marks and lights.** Buoys and beacons with their category, and whether they are lit. A mark
  whose lit status is unknown uses the safer of the lit and unlit clearances. A navigational
  warning that a light is out of order (S-124) overrides the chart.
- **Regulation.** Restricted and prohibited areas, anchoring and fishing restrictions, cautions,
  and S-122 protected areas when available.
- **Traffic rules (COLREGs Rules 9 and 10)** are engine constraints that depend on the boat and
  on what it is doing on each leg, never on the chart alone. The boat's length, and whether it is
  sailing or motoring on the leg (a sailing boat under engine counts as power-driven), are inputs.
  They apply unless the profile switches them off (ADR-0042).
  - **Channels are not mandatory.** Dredged channels, fairways and recommended tracks are
    navigable water like any other; the router uses them when depth, clearances or the profile's
    preferences make them the best way, and goes outside them wherever the water is deep enough
    for this boat. A deep-draft boat is held to a channel by depth, not by a rule. A
    dredged channel is preferred only where the water beside it leaves little to spare: where the
    shallowest depth area that shares an edge with it charts less than 2 m more than the boat needs
    (draft and clearance under the keel). There the channel is what the boat is meant to use, as
    into a marina across mud. A channel with deeper water beside it, such as a ship channel across
    a bay, does not draw the route; Rule 9 says how it is kept clear of. Where the preference
    applies, the profile states how much longer a way may be to stay in the channel, and Standard
    states as long again. What counts against a way is leaving the channel over that shallow water,
    not open water past it. It is a preference only, and never gives up a margin or a depth.
  - **In a narrow channel or fairway (Rule 9)**, a leg along it keeps to the starboard side of the
    channel. Crossing it is allowed; the profile sets how strongly to avoid lingering in or
    crossing ship channels (Rule 9 requires sailing boats and boats under 20 m not to impede
    vessels that can navigate safely only within the channel; the route cannot know traffic, so
    this is a preference plus a caution on the leg).
  - **Traffic separation schemes (Rule 10).** Using a scheme is never required of the boat. When a
    route uses a lane, it follows the direction of traffic; it enters a separation zone only to
    cross; it crosses a lane on a heading as nearly as practicable at right angles to the
    direction of traffic. When a route does not use the scheme, it keeps clear of it by the
    profile's margin. Inshore traffic zones are available to sailing boats and boats under 20 m.
    The profile sets the crossing tolerance (within an engine floor) and whether to avoid schemes
    when a route around them exists.
  - Which chart areas count as narrow channels or fairways is taken from the chart (fairways,
    dredged channels, deep-water routes) and can be adjusted per area by the user, since the
    rules leave that judgement to the navigator. Results are advisory: the route shows which
    rules shaped each leg, and the navigator remains responsible for applying the rules to real
    traffic.
- **Breaking seas on shoals.** Where a forecast or measured significant wave height exceeds a
  profile fraction of the local depth (within an engine floor), the area is treated as a hazard
  for that time, even if it is deep enough for the boat's draft.
- **Dynamic hazards** (not in the compiled charts): race course marks and keep-out areas,
  user exclusion zones, S-124 warnings including new dangers, S-122 areas. They are held in a
  dynamic hazard index and checked during the search, not only in the final route check.

### Choosing chart sources, independent of display

- The compiled store keeps every cell, including overlaps (ADR-0006). Display quilting is a
  separate decision and never changes routing.
- **The most detailed source gives the depth and the land.** At each place, depth areas, dredged
  areas, depth contours, soundings, land, coastline and unsurveyed areas come from the sources of
  the highest usage band (S-57) or smallest display scale (S-101) whose coverage holds that place.
  Where several of that level cover it, the shallowest is used and land or unsurveyed water in any
  of them counts. A less detailed source is never used to fill a gap in a more detailed one: a
  covered place that it says nothing about is unknown. A small-scale chart generalises a whole
  coast into shallow water or land (the NOAA overview cell says 0 m over Puget Sound), so taking
  the shallowest of every scale would close water that the harbour charts show to be deep.
- **Dangers count from every source.** Rocks, wrecks and obstructions of every covering source
  apply, whatever its scale. S-102 (ADR-0019) takes part in the depth, and where it and the chart
  differ the shallower is used. Where sources disagree by more than their stated accuracy, the leg
  is flagged.
- **Other features** come from the most detailed source covering the place: smallest display
  scale (S-101) or highest usage band (S-57), then better data quality, then the most recent issue
  or update date.
- **Minimum detail for constrained water.** Mesh moves and any leg within a set distance of
  hazards need coverage at or above an approach or harbour scale band. Where only coarser data
  covers constrained water, generalisation may have left out small dangers, so the router does
  not route there automatically; the user may override per area, and the leg is flagged.
- **No coverage and unsurveyed areas** (an unsurveyed-area feature, or no chart at all) are not
  navigable unless the user overrides per area.
- **Data-quality margins** are added on top of the effective clearances: lateral margin from the
  stated position accuracy and depth margin from the stated depth accuracy (zone of confidence).
  Zones C, D and U ("unassessed") get the largest margins and the leg is flagged. A routing profile
  may state a smaller lateral margin for these three, never less than that of zone B; a cell that
  states no zone counts as U. The depth margin is not changed.
- The result records the sources used per leg, so the user sees when a leg relies on a small-scale
  chart or on low-quality data.

### Clearances and conditions (amends ADR-0017)

- **Geometry.** Clearances are measured from the hull. The boat in the routing problem carries
  length, beam, draft and air draft (ADR-0018).
- **Clearance classes:** land and coastline, dangers, lit marks, unlit marks, course marks,
  structures, traffic-scheme boundaries; plus under-keel and overhead clearance. Their values come
  from the routing profile (ADR-0021). When a feature belongs to several classes, the safest
  applies, except that a mark that is an element of the active race course uses the course-mark
  clearance, because the course requires rounding it.
- **Conditions only add safety.** Each profile holds partial condition overrides (*night*,
  *reduced visibility*, *heavy weather*, *short-handed*); the effective value is the safest among
  the profile's value and the active overrides that list it. Example: an inshore race profile may
  round course marks at 1 m from the hull by day, while its night override keeps 0.5 NM from unlit
  marks that are not course marks and may set a larger course-mark clearance.
- **Floors** are engine constants per setting, in its safe direction: a minimum for
  larger-is-safer settings, a maximum for smaller-is-safer ones, greater than zero. No user,
  profile, plugin or AI can change them; a profile outside a floor is rejected when saved.
- **Course-mark clearance below position accuracy.** When the course-mark clearance is smaller
  than the combined uncertainty of the boat's position and the mark's position, the rounding is
  marked as visual: the route shapes the rounding, and the engine does not claim it is checked.
- **Heavy weather** is a condition from measured or forecast wind and sea state above the
  profile's thresholds, with hysteresis. A forecast past its horizon counts as heavy weather
  present.

### Conditions per leg (amends ADR-0018)

The routing problem carries the profile version (with its condition overrides) and the user's
assumptions (visibility, crew mode by time). Conditions are evaluated per leg at the time the boat would be
there: darkness from position and time, heavy weather from the forecast along the leg. Each leg
is searched and checked under its own effective settings.

### One search, several kinds of moves

The router (`route`, a core crate) runs one time-dependent search from start to goal with:

- **Mesh moves** in constrained water: edges of the navigable mesh (marinas, channels, straits,
  island passages). Fairways, recommended tracks and traffic lanes carry the profile's preference
  (positive or negative) and the traffic rules above. Channel
  gates are inferred from pairs of lateral marks facing each other across a channel, using the
  mark category and the direction of buoyage; unpaired marks remain hazards with their
  clearance. Upwind mesh edges are costed by tacking within the available width using the polars
  and tack costs (ADR-0015), or by motoring where the problem allows it.
- **Isochrone moves** in open water: fans of headings from the performance model.
- **Wait moves:** holding position (motoring or hove-to where the problem allows it) or anchoring
  where permitted, to wait for tide, current, a bridge opening or weather. Staying moored at the
  start until a later departure is always one of them, whatever the profile allows elsewhere.
- **Portals** where constrained water opens up (harbour mouths, strait ends, a channel's last
  gate). The search chooses the portal and when it is reached; there is no fixed seam.

### Resolution chosen by the router

- **Time step** at each front point is the largest step that respects all of:
  `(distance to nearest hazard − its clearance) / maximum speed over ground`, where speed over
  ground includes current; the step allowed by how fast wind, waves and current change along the
  way; the time step of the forecast in use; and a minimum step. Seconds near rocks, hours
  mid-ocean. Safety does not depend on this rule (see the leg check below); it controls accuracy
  and speed.
- **Headings** always include the angles that matter for the boat (best upwind and downwind VMG,
  tack and gybe angles, sail crossovers), plus extra headings where the front curves sharply.
- **Pruning:** a front point is discarded only if another point with the same next course element
  and the same sail configuration reaches the same sector earlier. Sectors are narrow near the
  start and near hazards, wide offshore.
- **Accuracy target.** The problem states a target for arrival time as an absolute and a relative
  bound; the larger of the two applies (for example 10 minutes or 0.5 %). The router compares one
  step with two half steps where results are uncertain and refines there. This controls time-step
  error; the overall accuracy is an estimate, reported with the result and verified on the
  reference cases (SPEC-0003). There is no user setting for time step or heading increment.
- **Time limit.** The profile also sets a solve-time limit. If the limit is reached before the
  accuracy target, the router returns the best route found, with its estimated accuracy and a
  flag that the target was not met. Safety never depends on the limit: the returned route has
  passed the same leg checks and the full engine route check. If no route that passes the checks
  has been found within the limit, the result says so; it never returns an unchecked route.
- The time limit is the user's choice per profile. The solve-time budgets in
  `goals/budgets.toml` are the engine's own performance targets on reference cases, checked in
  CI.

### Leg checks that do not depend on step size

- **Hazard distances are computed from the chart geometry** when they are needed: the distance
  from a whole leg to the nearest hazard, per clearance class, and for depth against the required
  depth itself. The hazard geometry of the passage area is loaded from the chart store into a spatial
  index in memory. No distance fields are built when charts are compiled.
- A precomputed structure may be added later to speed the search up, if it never over-states
  clearance and what it refuses is still tested against the geometry, so that it never closes water
  by its own resolution.
- Every leg is tested as a whole segment against the chart hazards and the dynamic hazard index,
  never only at its end point. A leg that comes within a clearance is split and retried, so a
  large step can cost accuracy but cannot cross land, a shoal or an obstruction.
- A passage that is wide and deep enough for the boat at the effective settings is found. Where the
  mesh or a sector of the pruning would miss it, that is a fault of the router, not of the water.
- After the search, local optimisation in a corridor removes grid artefacts, then the full engine
  route check runs.

### Race courses

- A routing problem may contain a **course**: an ordered list of elements, each one of
  - a **mark** to leave to port or to starboard,
  - a **gate** of two marks to pass between, optionally in a given direction,
  - a **line** (start or finish) to cross in a given direction,
  - a **keep-out area**.
- Course marks are positions given by the race, optionally linked to a charted mark; the given
  position wins when they differ. The same mark may appear several times in a course.
- **Rounding side** is a topological constraint. While an element is next, its mark carries a
  virtual barrier: a ray from the mark on the side the boat must not pass, pointing away from the
  course (bisecting the incoming and outgoing legs of the course at that mark). The search state
  carries the index of the next element, and pruning keeps that index separate, so a route cannot
  pass a mark on the wrong side or out of order.

### Where the code lives

- The routing index (mesh, portals, gates, coverage and quality) and the in-memory hazard index are
  defined and built by pure code in the `chart` core crate, **from the chart store's features, for
  the passage area, when a route is solved**. Tests call both directly on hand-built features.
  Nothing of them is compiled or stored: charts overlap, and an index built per cell would need to
  be stitched across cells and rebuilt whenever a rule for combining them changes. It may be kept in
  memory between solves of the same area, and dropped when a chart changes.
- The mesh is a constrained Delaunay triangulation (the `spade` crate, ADR-0041) of the boundaries
  of land and depth areas, taken from the cells that decide at each place. It does not depend on a
  boat: what a boat can use is chosen while searching.

## Consequences

- A solve spends part of its time budget building the index for its area. All 183 NOAA cells of
  the test set triangulate in 3.7 s on a 4-core Xeon VM, so one passage area is a fraction of that;
  it is not yet measured on a Pi.
- Routes are deterministic for a given problem and data.
- The first coastal and weather routing milestones (beta 1) implement this design directly;
  there is no interim fixed-step router.
- Budgets: `[routing]` in `goals/budgets.toml` already sets coastal (1.0 s on Pi 5) and weather
  (30 s on Pi 5, 5 s on a laptop) solve times. Dock-to-dock routes deliberately have no budget
  yet: it would be a guess before a solver exists. Until then the profile's own time limit
  governs, and the first measurements on R1 set the target.

## Open

- Budget for dock-to-dock routes: not set on purpose. Set it from the first R1 measurements on
  reference hardware, with a maintainer adding it to `goals/budgets.toml`.
- Floor values per setting, set with sailors before beta 1 (template defaults: ADR-0021).
- Datum separation sources per producer for vertical clearances.
- The scale band required for constrained water, and the distance that counts as "near hazards".

## Revisit when

Reference routes show the accuracy target cannot be met within the solve-time budgets on the
Standard device profile.
