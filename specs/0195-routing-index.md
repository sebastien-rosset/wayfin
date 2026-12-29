# SPEC-0195: The routing index of a passage area

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0020, ADR-0041
- **Issues:** #710 (tracker #715). Builds on SPEC-0187 and SPEC-0193.

## User story

As a skipper or racer, I want the router to know where the water goes between the hazards of my
passage, so that it can find a way through channels and between islands.

## What this is

Pure code in `chart` builds, from the features of an area, what the router (#711) searches and tests
against. Nothing is stored (ADR-0020). It has four parts.

**Hazards.** For a leg, the distance to the nearest hazard of a kind: land and coastline; water
shallower than a depth the caller gives, or of no known depth; unsurveyed water; structures; lit marks;
unlit marks. The kinds and what counts are those of the route check (SPEC-0193). The distance is
**never more than the true one**: it is measured on a flat map whose scales are the least of the area,
so it can be a little less. Water that a chart covers but gives no depth, land or unsurveyed area for
is of no known depth. Where a finer chart takes over inside a hazard of a coarser one, the finer
chart's boundary bounds what is left. Hazards more than 0.1° outside the area are left out, and there is
no distance to water that no chart covers: the mesh says where that is, and the route check refuses it.

**Mesh.** A triangulation whose edges follow the boundaries of land and depth areas of every cell, and
the outlines of rocks, wrecks, obstructions, marks and structures; such a thing that is a point is a
corner of the mesh, so that there is a place beside it to go round it by (SPEC-0203, criterion 15).
The boundaries are cut where they cross, and into pieces of at most 500 m. A piece that rounding to the
centimetre makes cross an edge is split where they cross, so that no piece is left out. The mesh
guides the search. The distances to hazards do not depend on it, except the distance to water of
unknown depth, which is taken from the triangles of that kind. It is therefore only as accurate as the
mesh (positions rounded to the centimetre, one label for each triangle), and the promise above that a
distance is never more than the true one holds for it only as far as the mesh does.
Each triangle says what is at its middle, from the cells that decide there (SPEC-0191): land, water of
a depth, water of unknown depth, unsurveyed, or no chart. It knows its neighbours. It depends on no
boat.
Triangles that no boundary parts are alike, so one middle answers for them: that of the largest. A
sliver thinner than the rounding to the centimetre says what the triangles it joins say.

**Gates.** Two lateral marks of opposite sides that are each other's nearest such mark, within 300 m.

**Portals.** The edges between a triangle whose middle is within 500 m of land or drying ground and one
whose middle is not: where constrained water opens.

An area of more than 3° of latitude or longitude, or with more than 6,000,000 positions of boundary, or
with more than 5,000 boundaries in one square of 200 m, is refused. A boundary given more than once,
as the edge that two areas share is, is one boundary.

## Acceptance criteria

1. **Given** land, shoals, dangers, structures and marks near a leg, **then** each kind gives its
   distance, 0 where the leg crosses it, and nothing farther than asked.
2. **Given** shoals and soundings of several depths, **then** only those shallower than the caller's
   depth count; one of no known depth, and covered water with none charted, always does.
3. **Given** any leg and point in an area, also across 180°, **then** the distance given is not more
   than the geodesic one and no less than 97 % of it in an area of half a degree within 60° of the equator.
4. **Given** cells of different usage, **then** hazards and triangles follow the deciding cells, and
   dangers come from all. A hazard of a coarser cell reaches up to where the finer chart starts.
5. **Given** an island in a sea, **then** triangles inside it are land, those outside are water of the
   depth, outside every chart they say so, and neighbours share an edge.
6. **Given** boundaries that cross or lie on each other, **then** the mesh is built.
7. **Given** pairs of lateral marks across a channel and a lone one, **then** the gates are the pairs.
8. **Given** a harbour opening onto open water, **then** there are portals at its mouth and none in the
   open sea.
9. **Given** an area too large, with too many positions or with boundaries too long to compare,
   **then** it is refused.
10. **Given** boundaries that rounding to the centimetre makes cross, **then** edges of the mesh still
    follow every piece of them.
11. **Given** a boundary given more than once, in either direction, **then** the mesh is as with it
    given once, and it counts once towards the limit of criterion 9.

## Design

No UI. `spade` (ADR-0041). A fuzz target builds an index from arbitrary features.

## Budgets

None in `goals/budgets.toml` for this part. The implementation records, on the NOAA cells, the time
and size of an index of a 20 NM passage area.

## Decisions

1. **Gates are pairs of marks only**, without the direction of buoyage. A route passes between them;
   which side is which is the chart's to say. Alternative: infer the direction from the buoyage system
   areas. Cost if wrong: a route through a gate the wrong way round, which the router (#711) does not
   judge.
2. **Numbers:** 300 m for a gate (wider channels are not constrained by their marks), 500 m for a portal
   (as SPEC-0193's near hazards), 3° and 6,000,000 positions. The densest waters we have, 1° by 0.8°
   of the San Juans and Puget Sound, are 5.2 million positions and need about 1 GB and 20 s on a
   four-core cloud machine; a 20 NM area needs about 120 MB and 1 s. 5,000 boundaries in 200 m are far
   beyond any chart and keep a hostile one from running without end. A lower limit would refuse that
   passage. Cost if wrong: a small board runs out of memory before the limit refuses, and the router
   (#711) would have to build smaller areas and join them.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 11 | `chart::index::tests` | unit and property, on features built in the test |

## Out of scope

The search itself: #711. Traffic scheme boundaries and overhead clearances as hazards of the search:
the route check refuses them after it.
