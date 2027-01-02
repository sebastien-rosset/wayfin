# SPEC-0347: An anchor watch over a sector, and a suggested radius

- **Charter job:** Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0003, ADR-0017
- **Issues:** #413, #412 (tracker #373). Builds on SPEC-0106 and SPEC-0283.

## User story

As a skipper anchored near a shore or a channel, I want the watch to alarm when the boat swings to
a side it must not be on, and to be given a radius worked out from the chain out, so that I do not
have to guess it.

## Behaviour

**Sector.** A watch may have a sector: two true bearings from the anchor, and the boat may be from
the first clockwise to the second, within the radius. Within 10 m of the anchor every bearing is
allowed, since a GNSS wanders that much. Outside the sector the boat is outside, as beyond the
radius: the same `anchor.drag` alarm, delays and re-raising. How much farther it gets is counted
from the nearer of the circle and the sector's sides. A change of the sector keeps the anchor and
starts the delays again. Bearings are taken modulo 360. A sector is from 10 to 350 degrees wide. It is saved in `anchor.toml` as
`sector_from` and `sector_to`, in degrees; one without the other is refused.

**Suggested radius.** From the length of rode out in metres, and a depth: the one given, else the
water depth below the surface, else below the transducer. The depth must be above zero and the
rode longer than it. With a tide station within 10 NM, the
predicted fall of the water over the next 12 hours is taken from the depth. The radius is the
horizontal reach of a straight rode, `sqrt(rode² - depth²)`, plus the distance from the bow to the
antenna (`vessel.gnss_from_bow`) where that is set, plus 5 m for the wander of the position, held
to the range of a watch's radius. The answer names the depth, the fall and the distance used.
Nothing is changed: the crew sets the watch.

## Acceptance criteria

1. **Given** a sector, **then** positions within it and the radius raise nothing, positions outside
   it raise `anchor.drag` after the delay, and positions near the anchor raise nothing.
2. **Given** a sector that runs through north, **then** it is read clockwise.
3. **Given** a watch with a sector, **when** the engine restarts, **then** the sector is kept.
4. **Given** a sector narrower than 10 or wider than 350 degrees, or no watch, **then** it is
   refused and nothing changes.
5. **Given** a rode and a depth, **then** the suggested radius is as above, larger for a lower tide.
6. **Given** no depth from any source, or a rode not longer than the depth, **then** nothing is
   suggested and the caller is told why.

## Design

`engine-api`: `AnchorWatch::sector`, `Safety::set_anchor_sector`, `Safety::suggest_anchor_radius`.
The command-line tool reads `anchor sector FROM TO`, `anchor sector off` and
`anchor suggest RODE [DEPTH]`. No new dependency.

## Budgets

None in `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later.

1. **A sector, not a free-form area.** Alternative: a polygon, which also fits an odd shore and is
   much more to draw and to check. If wrong, a crew with an odd anchorage uses a smaller circle.
2. **A straight rode in the suggestion.** A chain hangs in a curve and reaches less far, so the
   radius is an upper bound. A larger radius warns later. If wrong, dragging is noticed later by
   the sag of the chain.
3. **The rode is given by the crew.** The windlass counter (SPEC-0059) is not read: it is not in
   the store as a length out.

## Out of scope

- Free-form areas.
