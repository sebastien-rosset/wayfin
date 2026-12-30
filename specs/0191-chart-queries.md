# SPEC-0191: Chart features and depth through `engine-api`

- **Charter job:** Plan, Navigate, Anchor
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0020, ADR-0030
- **Issues:** #707 (tracker #715). Builds on SPEC-0187.

## User story

As a skipper or racer, I want to ask what is charted in an area and how deep it is at a place, so
that a tool or a screen can answer without drawing a chart, and tells me when the chart cannot say.

## What this is

A client of `engine-api` reads the chart store of a data directory: `engine::charts(data)`, which
starts no connection and works beside a running engine, as `engine::library` does. A data directory
without a store has no charts.

The queries do not judge whether a place is safe for a boat: clearances, tide, restrictions and
whole legs are the route check (#708). Adding, removing and listing charts is #732.

## Cells in every answer

Each answer lists the cells it used: name, edition, update number, issue date, intended usage,
compilation scale, sounding datum and, when the cell is behind (SPEC-0186), why. A cell is used
when it gave a feature of the answer or its coverage holds the place or meets the area.

A cell **covers** a place where one of its coverage features of category 1 does.

## Features in an area

`features(area, classes)` gives every feature of those classes (or of any) with a piece whose box
meets the area, in the order of cell name and place. The area is that of SPEC-0163. Each has:

- its cell, place and class;
- its pieces that meet the area: points, soundings with depths, runs of lines, and parts of areas.
  The edges added by cutting lie inside the area and are not its boundary;
- its typed values in their three states, and every other attribute as written;
- for marks and lights, the values below, typed, in their three states.

A piece just outside the area may be given; one in it is never left out. An area that would give more
than 50,000 features is refused.

The answer says whether **any** used cell covers part of the area (none: there is no chart there),
whether an unsurveyed area meets it, and whether it is of low quality: a zone of confidence C, D or
unassessed meets it, or a covering cell states no zone in it. It
does not say that all of the area is covered; a client must not take an empty part of it for clear
water. The coverage features are in the answer when asked for.

## Marks and lights

Typed from the attributes as written, when a feature has them. A value that cannot be read is
unknown; one that is not written is absent. Codes are those of S-57 Appendix A.

| Attribute | Value |
| --- | --- |
| OBJNAM | name, text |
| COLOUR, COLPAT, CATLIT, LITVIS | list of codes |
| BOYSHP, BCNSHP, CATLAM, CATCAM, LITCHR | code |
| SIGGRP | text |
| SIGPER | period, seconds |
| HEIGHT | metres |
| VALNMR | nominal range, metres (written in nautical miles) |
| ORIENT | angle |
| SECTR1, SECTR2 | angle, of each sector (SPEC-0210) |

## Depth at a place

`depth(position, within)` answers for everything charted that holds the position or comes within
`within` metres of it, from every cell. `within` is 0 to 10,000 m; the client puts its position
uncertainty and margin in it. Distances are to a point, a line, or an area (0 inside it).

What counts, and the depth it gives:

| Feature | Depth |
| --- | --- |
| depth area, dredged area | the shallow end of its range |
| depth contour | its value |
| sounding | its depth |
| underwater rock, wreck, obstruction | its depth |
| land | land, not water |
| unsurveyed area | unsurveyed |

A negative depth dries. A depth that is absent or unknown is **unknown**: it is never left out and
never read as deep. A covered place that no depth area, dredged area, land or unsurveyed area holds,
in any cell that counts, is unknown too. Of the soundings of one feature, the shallowest that counts is given.

**Which cells count** (ADR-0020). The deciding usage is the highest for which the coverage of the
cells of that usage or higher holds all within `within` of the position. A cell of a lower usage
gives no depth area, dredged area, contour, sounding, land or unsurveyed area, and its zone of
confidence does not make the answer one of low quality. Its rocks, wrecks and obstructions count. A
cell that states no usage always counts, and no usage is decided by it. Gaps in the coverage
narrower than 2 m are not seen.

The answer is one of, the first that applies:

1. **Land**: land counts.
2. **Unsurveyed**: an unsurveyed area counts.
3. **No coverage**: no cell covers the position.
4. **Unknown**: something that counts has no known depth. The shallowest known depth is still given.
5. **Charted**: the shallowest depth of all that counts.

With it: each thing that counted, with its cell, place, class, depth or lack of it, distance,
position accuracy where stated, and sounding datum (that of the sounding datum area holding the
position, else the cell's); the zone of confidence at the position for each covering cell; and
whether the answer rests on **low quality**: a zone C, D or unassessed, or a covering cell that
states none.

Whatever the answer, a client is told of every cell used that is behind.

## Faults

A position, `within` or area that is not one is refused. A store of another version, one that cannot
be read, or a damaged value is reported as such, and no part of an answer is given.

## Acceptance criteria

1. **Given** a data directory without a store, **then** every depth answer is no coverage and every
   feature answer is empty and says there is no chart.
2. **Given** a compiled store, **when** features of classes in an area are asked, also one across
   180°, **then** the answer holds exactly those, in order, with geometry, values and attributes as
   compiled and the cells used.
3. **Given** more than 50,000 features in an area, **then** the request is refused.
4. **Given** marks and lights with each attribute of the table written, empty, unreadable and
   absent, **then** the typed values are as above.
5. **Given** overlapping cells, **then** depth and land come from those of the highest usage that
   cover all within the distance, the shallowest where several do, rocks, wrecks and obstructions
   come from all, and every covering cell is listed.
6. **Given** a sounding, rock or wreck within `within` and one just outside, **then** only the first
   counts; one with no known depth makes the answer unknown.
7. **Given** a position on land, in an unsurveyed area, outside every coverage, or covered with no
   depth under it, **then** the answer is as above.
8. **Given** a depth area that dries or has no shallow end, **then** the answer is its negative depth,
   or unknown.
9. **Given** zones of confidence A1 to U and none, **then** low quality is said as above.
10. **Given** a cell that is behind, **then** every answer that uses it says so.
11. **Given** positions and areas across 180°, **then** the answers are as anywhere else.
12. **Given** a bad request or a store that cannot be read, **then** the error says which, and nothing
    panics.

## Design

No UI. No new dependency. The types of a class, the three states of a value, the typed values and a
cell's header move from `chart` to `engine-api`, so that there is one of each. `chart` computes the
answers from features, with no file; `engine` reads the store.

## Budgets

None in `goals/budgets.toml`. The implementation records, on the NOAA cells and the machine it names,
the time of a depth query with `within` 100 m and of a feature query of a 1 NM box.

Measured on 2026-12-28 on a 4-core 2.1 GHz Xeon VM, release build, file in the page cache, over 1,000
places of wrecks and obstructions on the 183 cells: a depth query took 0.69 ms median and 1.22 ms at
the 99th percentile; a feature query of every class in a 1 NM box 3.2 and 8.2 ms (262 features,
median). Opening the store took 0.2 s.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The client gives the radius.** A sounding or a rock has no size, so "at a position" needs a
   distance. Alternative: the engine picks one from the chart's position accuracy. The client knows
   its own uncertainty and purpose; a picked number would hide it. The stated accuracy of each thing
   is given, not added. Cost if wrong: an API change, or a client that passes 0 and misses a rock.
2. **Coverage is judged at the position, not over the whole distance.** A rock within `within` is
   found, but water within it that no chart covers is not noticed: the answer can be a charted depth
   beside the edge of a chart. Alternative: judge the whole circle, which needs the union of the
   coverage polygons (as in 4), built with the route check (#708). Cost if wrong: a client reads the
   depth as holding everywhere within the distance.
3. **The most detailed chart gives depth and land** (ADR-0020, 2026-12-28). It replaces "the
   shallowest of every chart", under which the NOAA overview cell, with 0 m over Puget Sound, made
   83% of the places that a harbour chart shows as 2 m or more answer less than 2 m (a 60 by 60
   grid over the Washington cells). Cost if wrong: a shoal charted only as an area on a coarser
   chart is not seen.
4. **The area answer does not claim full coverage.** Saying whether all of a box is covered needs the
   union of coverage polygons; the route check needs that along a leg and is where it is built (#708).
   Cost if wrong: a client reads a gap as clear water, which the answer's wording warns against.
5. **Marks and lights are typed when read from the store, not at compile.** The store already holds
   the attributes as written, so a change to their typing needs no recompile. The cost is parsing at
   each query.
6. **50,000 features.** A 10 NM box on the NOAA cells gives about 3,800 in 62 ms (SPEC-0187), so
   50,000 is near a second and far more than a client can use at once. Cost if wrong: one number.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 4 to 9, 11 | `chart::query::tests` | unit, on features built in the test |
| 1 to 3, 10 to 12 | `crates/engine/tests/charts.rs`, `database::chart::tests` | integration, on stores built in the test |

## Out of scope

- Clearances, tide, restrictions, legs, coverage of a whole corridor, the flag for sources that
  disagree by more than their accuracy, and the chart scale needed in confined water: #708.
- Adding, removing and listing charts: #732. S-102 depth grids: #76.
- The routing index: #710. Display tiles: #712.
