# SPEC-0233: Long passages solved in pieces

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0020

## User story

As a cruiser planning a long passage along a charted coast, I want one request to give me the whole
route, so that I do not have to cut the passage into legs myself.

## Words

- **Long passage:** one whose area holds more than the routing index takes, or is wider than the
  3° of one index.
- **Coarse pass:** a search over a grid of squares that says only where a boat might float, made
  from the same charts as the detailed search.
- **Via point:** a place that the coarse pass picks on the way.

## Acceptance criteria

1. **Given** a long passage, **when** a route is asked for, **then** one request answers with a
   route from start to goal that passes the route check of the whole line.
2. **Given** a passage that the index takes, **then** the result is what it was without this spec.
3. **Given** water narrower than a square of the coarse grid that is the only way through, **then**
   the coarse pass keeps it open.
4. **Given** squares that look joined in the coarse grid and are not (a spit between two waters),
   **when** a piece finds no way, **then** that join is closed, the coarse pass is made again, and
   another way is found where there is one.
5. **Given** no way on the coarse grid, **then** the answer is "no route".
6. **Given** a via point, **then** the route need not pass through it: each piece begins where the
   one before is still short of its via point.
7. **Given** the time limit, **then** the pieces and the coarse pass share it, and a passage that it
   ends is answered as out of time, never with part of a route.
8. **Given** a departure or an arrival time, **then** each piece is timed after the one before it.
9. **Given** the passage from south of the Tacoma Narrows to off Cape Flattery on the NOAA cells
   (148 NM, more than one index takes), **then** one request answers with a clear route.
10. **Given** a passage wider than 3° and at most 10° each way, **then** it is solved in pieces as
    any long passage; wider than 10° is "too far".
11. **Given** a piece whose way goes further round than the two ends alone would have the router
    look (round a peninsula or the end of a long wall), **then** the piece is looked for in an area
    that holds that way.

## Design

- The coarse grid has squares of about 200 m, larger where the area would need more than six
  million of them (about 450 m at 10° each way). It is read and drawn a tile of the chart store at a
  time, so memory does not grow with the features of the whole area. A square is open where any
  part of it is charted deep enough for the draft and the clearance under the keel: the grid errs
  to open, and the pieces find what is closed.
- The least-distance way over the open squares is cut into pieces of about 20 NM of way, each via
  point moved to a square with open squares about it. A piece is solved by the router as it is,
  with its own routing index, which is dropped before the next.
- A piece is solved towards its via point and kept up to 1 NM short of it; the next piece begins
  there. This takes out the bend that the coarse way would put into the route.
- A passage with a race course (SPEC-0231) is cut along its course in the same way.
- The whole line is checked and judged as one, as any route.

## Budgets

`resident_mb_max` of `goals/budgets.toml`. The passage of criterion 9 peaks at 448 MB on a
4-core x86-64 cloud machine, measured by hand; one index of a like passage takes 2.5 GB (#864).
It takes 604 s there, past Standard's solve time limit: #1047.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8, 10, 11 | `crates/route/src/router/tests/long.rs` | unit |
| 9, 10 | `crates/chart-compiler/tests/router.rs` | replay, nightly |

## Out of scope

- Olympia, whose South Sound cells the NOAA snapshot does not hold: #1046.
- The solve time of a long passage: #1047.
- Race course legs wider than 3°, and tuning and measuring wide passages: #1125.
- Moves under wind and waves, and passages wider than 10°: #803.
- Sharing chart data with display, and measuring with 2,000 cells: #1034.
