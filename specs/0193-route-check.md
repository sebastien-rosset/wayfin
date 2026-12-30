# SPEC-0193: Check a route against the chart

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0017, ADR-0020, ADR-0021, ADR-0030
- **Issues:** #708 (tracker #715). Builds on SPEC-0187 and SPEC-0191.

## User story

As a skipper or racer, I want a route I drew checked against the chart at my boat's limits, so that
I learn where it runs into land, shoals, dangers, things overhead or water I may not enter, before I
sail it.

## What this is

A client of `engine-api` asks the chart store of a data directory (SPEC-0191) to check a line of
points, each leg a rhumb line or a great circle, for its boat (draft, air draft, beam) with the
margins of a routing profile (SPEC-0194). The two make the limits below. It gets **findings**, each
with its leg, the place on the leg, how near the thing is, the cell and feature it came from, and
whether it **blocks**. A route is **clear** when no finding blocks. The check is in the `route`
crate, apart from any router, so that it verifies any route.

No water level is predicted yet (#757), so no tide credit is taken: charted depths are used as
they are, and water is assumed not to rise above the datum of a clearance.

## Limits

| Limit | Allowed |
| --- | --- |
| draft | above 0 to 30 m |
| clearance under the keel | 0.1 to 50 m |
| air draft | above 0 to 100 m |
| clearance overhead | 0.1 to 50 m |
| beam | above 0 to 40 m |
| clearances from land, dangers, lit marks, unlit marks and structures | each 1 to 3,704 m (2 NM, SPEC-0203) |
| zone margin (SPEC-0194) | 50 to 500 m |
| lane angle (SPEC-0194) | 5° to 45° |

A value outside is refused. The **required depth** is draft plus the clearance under the keel. A
clearance is measured from the hull: half the beam is added.

## What is found

**Within a clearance** of the leg:

| Thing | Clearance | Blocks when |
| --- | --- | --- |
| land, coastline | land | always |
| depth area, dredged area (its shallow end), depth contour, sounding | dangers | shallower than required |
| underwater rock, wreck, obstruction | dangers | shallower than required |
| any of the two rows above with no known depth | dangers | always |
| unsurveyed area | dangers | always |
| shoreline construction, pontoon, floating dock, hulk, pile, pylon, dam, dyke, causeway, gate, mooring facility, offshore platform, fishing facility, marine farm, oil barrier, log pond | structures | always |
| light float, light vessel, buoy or beacon with a light at its place, and a light with no mark | lit marks | always |
| buoy or beacon with no light at its place | the larger of lit and unlit marks | always |

A depth, sounding or contour exactly at the required depth is deep enough.

**Under the hull** (within half the beam):

| Thing | Finding |
| --- | --- |
| bridge: closed clearance, else vertical clearance; overhead cable or pipe: safe clearance; conveyor: vertical clearance | blocks when unknown or less than air draft plus clearance overhead; otherwise a note with the clearance and its datum |
| overhead cable with no safe clearance, where the profile opts in (`cable_margin`, SPEC-0194) | a note that names it as passed on a clearance that is not a safe one, when the charted vertical clearance less the margin is at least air draft plus clearance overhead; otherwise blocks |
| area where entry is prohibited (RESTRN 7) | blocks |
| area where entry is restricted or to be avoided (RESTRN 8, 14), military practice area, caution area, traffic separation zone or line, restriction that cannot be read | note |
| traffic lane, course within 30° of the reverse of its direction | blocks |
| traffic lane, course neither within the lane angle of its direction nor within it of square to it, or no direction known | note |

**Coverage**, within half the beam plus the largest clearance of the leg:

- water that no cell covers blocks;
- covered water that no depth area, dredged area, land or unsurveyed area holds is of unknown depth
  and blocks;
- land, a shoal or a danger within 500 m of the leg where the cells that decide (SPEC-0191) are of a
  usage below 4 (approach), or state none, blocks as **too coarse a chart** (ADR-0020).

Cells count as in SPEC-0191: depth and land from the most detailed that cover all of the piece of the
leg looked at, dangers from all.

## Quality of the data

The clearance from a thing is made wider by the accuracy of its place: the accuracy it states, else
that of the worst zone of confidence of its cell near the leg (A1 5 m, A2 20 m, B 50 m; C, D, U and
none the profile's zone margin, 500 m in Standard). The required depth is made deeper by that zone's accuracy of depth (A1 0.5 m + 1 %,
A2 and B 1 m + 2 %, C, D, U and none 2 m + 5 %). A stated accuracy counts up to 500 m. The zones of a cell near the leg are those within the
widest clearance of it, and, for one thing, those as near the leg as it is. A thing of a less
detailed cell beyond the widest clearance is left out only when the detailed coverage reaches it.
A finding that would not be there without these says so. A cell with a zone C, D, U or none near the leg is named in a note of low quality.

## Faults

A line of fewer than 2 or more than 10,000 points, or longer than 10,000 NM, and limits outside the
table are refused. A store that cannot be read is told as in SPEC-0191. At most 1,000 findings are
given, the blocking ones first; the answer says when there were more, and is then not clear if one of
those left out blocks.

## Acceptance criteria

1. **Given** limits or a line outside what is allowed, **then** the check is refused.
2. **Given** a leg across or within the clearance of land, a shoal depth area, a sounding, a contour, a
   rock, a wreck or an obstruction, **then** there is a blocking finding with its distance and cell;
   just beyond the clearance, or as deep as required, there is none.
3. **Given** a thing of unknown depth or an unsurveyed area within the clearance, **then** it blocks.
4. **Given** structures, and marks with and without a light, **then** they block within the clearances
   of the table.
5. **Given** a bridge and a cable above, below and of unknown clearance, **then** they are a note, a
   block and a block.
6. **Given** restricted areas and traffic lanes and zones, **then** the findings are as above.
7. **Given** a leg partly outside every coverage, or over covered water with no depth, **then** it
   blocks, also where only the margin of the leg is outside.
8. **Given** hazards near a leg covered only by cells of usage 3, **then** it blocks as too coarse.
9. **Given** a coarse chart shallow where a harbour chart is deep, **then** there is no finding; a
   rock of the coarse chart still blocks.
10. **Given** zones of confidence C and none, **then** clearances and depths are wider and deeper as
    above and the findings say they rest on it.
11. **Given** a long leg, a great circle and a leg across 180°, **then** what is on the path is found
    and what is only in the box around it is not.
12. **Given** more than 1,000 findings, **then** the answer says so, and is not clear when any blocks.
13. **Given** a compiled store, **when** a client checks a route through `engine-api`, **then** the
    findings are those above; a directory without a store blocks with no coverage.
14. **Given** a cable that charts a vertical clearance and no safe one, **then** it blocks, unless the
    limits state a cable margin and the charted clearance less it is high enough, which is a note that
    says the clearance is not a safe one. A safe clearance, where charted, is the one that counts; a
    cable with no clearance at all and a pipe are not passed this way.
15. **Given** a thing farther from the leg than its clearance and the widest margin of position
    (500 m) together, **then** no margin of position is worked out for it.

## Design

No UI. No new dependency. A leg is followed in pieces of at most 2 NM, each with its own box in the
store, and a piece is split, down to 100 m, where the detailed coverage ends.

## Budgets

None in `goals/budgets.toml`. The implementation records, on the NOAA cells, the time to check a
route of 20 NM and the machine.

Measured on 2026-12-28 on a 4-core 2.1 GHz Xeon VM, release build, on the Washington cells: a
route of 20 NM up Puget Sound took 0.09 s with clearances of 50 m and 0.2 s with 1,000 m.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Overhead cables need a safe clearance** (ADR-0020). On the NOAA Washington cells, 0 of 154 cables
   state one and 53 state a plain vertical clearance, so every cable there blocks. Alternative: use the
   vertical clearance less a margin and note it; that needs ADR-0020 changed, and arcing from a power
   cable is the risk. Recommendation: leave it until a margin is chosen with sailors.
   Since ADR-0020 was changed, a routing profile may opt in (criterion 14).
2. **Zone margins as ADR-0020 has them.** 500 m for C, D and U closes channels charted U: of the finest
   zones on the same cells, 40 % are C, D, U. Each such finding says it rests on data quality, so a
   client can tell it apart, and a profile may state less, down to 50 m (SPEC-0194).
3. **The check takes limits**, whatever chose them: `engine-api` makes them of the boat and a routing
   profile (SPEC-0194), and the check itself knows no profile.
4. **Numbers chosen here**, each a constant that is cheap to change. Floors of 1 m on clearances and
   0.1 m under keel and overhead: not zero, as ADR-0017 asks, and small enough to stop no real use.
   Clearances up to 1,000 m, since 2 NM (SPEC-0203): the work of the coverage test grows with the area looked at. 500 m as
   near hazards, about a quarter of a mile, and usage 4 (approach) as detailed enough: ADR-0020 leaves
   both open. 500 m as the most that a stated accuracy counts: the widest zone margin, and it bounds
   the box read; a thing stated to be worse than that can be missed. 30° either side of a lane's
   direction and of square to it in Standard (SPEC-0194), and always 30° of its reverse as against it. 10,000 points and NM, and 1,000 findings: more than a passage needs.
   Pieces of 2 NM keep each box tight.
5. **No water level** means no rise above a clearance's datum. A spring tide above mean high water can
   make a bridge lower than charted. Every pass under is a note with the datum.
6. **Rule 9 and crossing angles beyond the lane angle** are left to the router.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 12 | `route::check::tests` | unit, on features built in the test |
| 14 | `route::check::tests` | unit |
| 15 | `route::check::tests` | unit, on a count of the margins worked out |
| 13 | `crates/engine/tests/charts.rs` | integration, on a compiled store |

## Out of scope

Water levels, tide credit and bridge opening times: #757. S-102: #76. The cells of each leg,
charts that disagree, road tunnels and one view of the store for a whole check: #764. A route that
starts or ends in a berth is inside the clearances there and is not clear: #763.
Warnings and protected areas: #23, #24. Routing profiles: #397. Racing marks and course sides: #711.
