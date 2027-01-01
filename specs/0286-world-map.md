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
   block over 32 MB or that does not unpack, or a position off the globe is refused.
3. **Given** an area, also across 180°, and a level, **then** the answer has the rings of the tiles
   that meet it, the names within it down to the level's rank, the most important first, the day and
   the credit. A level over 2 or an area that is not one is refused.
4. **Given** a downloaded and a bundled file, **then** the later built is read; a damaged one is
   passed over for the other. **Given** neither, **then** the answer is none.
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

1. **The map is published as a release asset of this repository**, as the magnetic model files are,
   tagged `world-map`. Merging starts a monthly workflow that publishes it under ODbL. Alternative:
   each user's engine downloads the 24 MB source and builds it, with no publishing.
2. **Three levels in one file of 8 MB.** Alternative: the finest alone, 5 MB, and clients simplify,
   which makes a whole-world view 1.7 million points.
3. **A downloaded map is used only when built the same day or later** than the bundled one, by its
   day of build, so that a new release of the program is not hidden by an old download.
4. **A sea's name is placed at the middle of its box**, which for a bent sound can be on land.
