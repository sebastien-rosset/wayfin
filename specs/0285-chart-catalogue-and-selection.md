# SPEC-0285: choosing NOAA charts by area or by name

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051, ADR-0006
- **Issues:** #1223

## User story

As a skipper or racer, I want to take the charts of the waters I will sail, by saying where or by
picking them from what is published, so that I do not download a whole state for one passage.

## What this is

NOAA publishes a catalogue of its ENC cells with each cell's name, title, compilation scale,
coverage polygons, edition and download size, and each cell as a ZIP exchange set of its own.

- A file replaces the held catalogue only when it reads as one.
- The catalogue is downloaded by a job, `chart-catalogue`, and by the jobs below when what is held is
  more than a day old.
- `engine-api` reads it: all cells that are in force, or those whose coverage meets an area, each with
  whether it is installed, installed in an older edition, or not installed. A client draws the
  coverage polygons and picks from them. Drawing them is a UI issue (#1225).
- Two more kinds of job (SPEC-0263), of the category *charts* (SPEC-0264):
  - an **area**: every cell in force whose coverage meets it, at every scale;
  - **cells** by name: 1 to 500 of them.

  Each run downloads and compiles (SPEC-0198) only the cells that are not installed in the edition and
  update the catalogue gives, so a repeating job keeps them current and picks up new cells in the area.
- `cli`: `catalogue [SOUTH WEST NORTH EAST]`, `job add [...] chart-catalogue`,
  `job add [...] chart-area SOUTH WEST NORTH EAST` and `job add [...] charts NAME...`.

The address of a cell's file is made from its name. The addresses written in the catalogue are not
used, and a name is 1 to 8 capital letters and digits.

## Acceptance criteria

1. **Given** NOAA's catalogue, **then** each cell in force is read with its name, title, scale,
   coverage polygons, size, edition, update, issue date, districts and states, and cancelled cells are
   left out. **Given** any bytes, **then** reading them does not panic; a catalogue over 64 MB, with
   over 50,000 cells or 2,000,000 vertices, or that is not one, is refused.
2. **Given** an area, also one crossing 180°, **then** the cells are those whose coverage meets it: an
   area inside a polygon, a polygon inside an area, and crossing edges count, and a box that only the
   box around a polygon meets does not.
3. **Given** a held catalogue and installed charts, **when** it is read, **then** each cell says not
   installed, older or current. **Given** no catalogue yet, **then** the answer is none.
4. **Given** an area or cells job, **when** run, **then** only the cells of it that are not current are
   downloaded and compiled, and the job counts them as it goes.
5. **Given** a name that the catalogue does not have in force, **then** the other cells are downloaded
   and the job fails naming it.
6. **Given** a connection budget (SPEC-0280) that the cells still to fetch are over, **then** none is
   fetched and the job says their size. A job added to run regardless has no budget.
7. **Given** a job of these kinds, **then** it is kept, listed with the size still to fetch once the
   catalogue is held, and held as charts. Only one chart job runs at a time.
8. **Given** a cell that the compiler refuses or a server that does not answer, **then** the job says
   why and is tried again; cells done stay. **Given** a catalogue over a day old that cannot be
   refreshed, **then** it is kept and used, and the job is tried again rather than done.
9. **Given** the `cli` commands, **then** they list the catalogue and add these jobs. An empty area,
   no name, over 500 names or a malformed name is refused.
10. **Given** an installed cell of NOAA's that the held catalogue does not have in force, cancelled or
    replaced, **then** reading the catalogue names it, whatever area is asked, and `catalogue` lists
    it. It is not removed by itself.

## Design

No UI; the screen is #1225. No new dependency: `quick-xml` is used by `chart` already.

## Budgets

None in `goals/budgets.toml`. The catalogue was 10.5 MB and 7,114 cells in force on 2026-12-31, and
the cells 790 MB in all, the largest 1.8 MB.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `chart/src/catalogue/tests.rs`, fuzz target `catalogue` | unit and fuzz |
| 2 | `chart/src/catalogue/tests.rs` | unit |
| 3 to 8 | `engine/src/jobs/selection/tests.rs` | integration |
| 10 | `engine/src/jobs/selection/tests.rs::each_cell_says_whether_it_is_installed` | integration |
| 9 | `cli/tests/jobs.rs` | integration |

## Out of scope

- An area that is not a box (a polygon, or a corridor along a route), a limit on the scales taken, and
  other publishers: #1231.
- Removing cells by itself, cancelled ones or ones that a narrower selection no longer holds. A
  cancelled cell is reported (criterion 10); a client removes it by name.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **An area takes every scale.** Overview cells are small and are needed to see the passage.
   Alternative: let the client say which scales; deferred.
2. **A job of named cells that has one NOAA no longer publishes fails**, after fetching the others.
   A repeating job then stops until it is replaced. Alternative: skip it silently, and the crew would
   sail without knowing a chart they chose is gone. NOAA is replacing cells with new names, so a
   repeating job is better made of an area.
3. **The size is checked against the budget before the first cell**, not cell by cell, so that a
   passage is never left half charted by its budget.
4. **A cells or area job over the budget is tried again, not listed as held**, unlike a chart set:
   its size is known only from the catalogue, and the policy is asked too often to read 10 MB each
   time. After raising the budget, resume the job to run it at once. The catalogue itself counts
   as 11 MB.
5. **A job names at most 500 cells**, about 7 times those of Washington state, enough for a picked
   list; more is an area. The catalogue is refused over 50,000 cells or 2,000,000 vertices, 7 and 45
   times what NOAA's had, and over 64 MB, 6 times.
