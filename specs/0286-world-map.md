# SPEC-0286: a coarse world map before any chart

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0054, ADR-0051
- **Issues:** #1224

## User story

As someone who has just installed the program, I want to see the world and find my waters, so that I
can choose which charts to download.

## What this is

- `tools/build_world_map.py` (`mise run data:world-map`) makes one file from OpenStreetMap's
  simplified land polygons and Natural Earth's lakes, towns and seas.
- The engine reads the later built of the file downloaded into the data directory and the one beside
  the program.
- `engine-api` gives, for an area and a level, the rings of land and of lakes of the tiles that meet
  the area, the names within it, the day the map was built and the credit to give.
- A job `world-map` (SPEC-0263), of the category *reference* (SPEC-0264), fetches the published file.
- `cli`: `world-map SOUTH WEST NORTH EAST [--level 0|1|2]` and `job add [...] world-map`.

| Level | Tile | Coast within | Names of rank up to |
| --- | --- | --- | --- |
| 0 | 90° | 0.05° | 1 |
| 1 | 30° | 0.005° | 5 |
| 2 | 5° | as the source has it | all |

It is not a chart: no route check or router reads it. Rings are filled by the even-odd rule, lakes
over land. They are cut along the tiles, so an edge is not always a coast.

## Acceptance criteria

1. **Given** land, lake and name sources, **then** the file has each level with its tiles, cut along
   the grid, simplified to the level's tolerance with rings too small to see left out, the names and
   the credit.
2. **Given** any bytes, **then** reading them does not panic; a file over 64 MB, one cut short, a
   block over 32 MB or that does not unpack or holds more than its rings, a ring under three points,
   a tile listed twice, a day that is not one or a position off the globe is refused.
3. **Given** an area, also across 180°, and a level, **then** the answer has the rings of the tiles
   that meet it, the names within it down to the level's rank, the most important first, the day and
   the credit. A point at 180° west stays west. A level over 2 or an area that is not one is
   refused.
4. **Given** a downloaded and a bundled file, **then** the later built is read; a damaged one is
   passed over for the other, also when only a block is damaged, and the job fetches it again. **Given** neither, **then** the answer is none.
5. **Given** the job, **when** run, **then** the published file replaces the held one only if it reads
   whole and is not built earlier; a file unchanged on the server is not fetched again.
6. **Given** the `cli` commands, **then** they say what the map has of an area and add the job.

## Design

No UI; drawing it is #1226. No new dependency.

## Budgets

None in `goals/budgets.toml`. The file built on 2027-01-01 had 7.7 MB, and reading the tiles around
Seattle at any level took under 30 ms on the build machine.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `tools/tests/test_build_world_map.py` | unit |
| 2, 3 | `chart/src/world/tests.rs`, fuzz target `world` | unit, property and fuzz |
| 4, 5 | `engine/src/jobs/world/tests.rs` | integration |
| 6 | `cli/tests/jobs.rs` | integration |

## Out of scope

- Drawing it: #1226.
- Smaller lakes, rivers, depths, roads and borders; a release package that puts the file beside the
  program: #1234.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Who builds the map.** It is published as a release asset of this repository, tagged
   `world-map`, by a monthly workflow, as the magnetic model files are. Alternative: each engine
   downloads the 24 MB source and builds it, which publishes nothing but needs the builder in the
   engine. Recommended: publish, for the smaller download. If wrong, the address in the engine and
   the workflow are removed; ODbL stays owed on copies already given out.
2. **Three levels in one file of 7.7 MB**, cut at 90°, 30° and 5° so that a view decodes a few
   thousand points, with coasts within 0.05° and 0.005° so that the coarse ones are under a pixel
   at world and region scale, and names by Natural Earth's rank. Alternative: the finest alone, about
   5 MB, and clients simplify 1.7 million points for a world view. Recommended: three. The numbers
   are in the file and the builder, so changing them costs one rebuild.
3. **A downloaded map is used only when built the same day or later** than the bundled one, so that
   a new release of the program is not hidden by an old download. Alternative: the download always
   wins. If wrong, a user sees the other coast data until the next publication.
4. **Lakes that Natural Earth lacks show as land** (#1234). Alternative: add OpenStreetMap's water
   polygons, over 700 MB to fetch at each build. Recommended: leave them until users miss them.
5. **A sea's name is at the middle of the box of its largest part**, which for a bent sound can be
   on land. Alternative: a computed point inside the polygon. Recommended: the middle; if names
   land badly, only the builder changes.
