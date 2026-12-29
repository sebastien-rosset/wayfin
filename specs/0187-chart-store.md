# SPEC-0187: The chart store

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0020, ADR-0023, ADR-0030, ADR-0032
- **Issues:** #706, #737, #748 (tracker #715). Builds on SPEC-0185 and SPEC-0186.

## User story

As a skipper or racer, I want my charts compiled once into a store that finds what is near a place at
once, so that queries and route checks do not slow down as I add charts.

## What this is

`chart-compiler` reads an exchange set and writes its cells into one SQLite file, the **chart store**.
The store finds the features whose geometry is near an area. It does not answer whether a place is
safe or how deep it is (#707), draw anything (#712) or check a route (#708).

## What was measured

A throwaway prototype on the 183 NOAA cells with their updates (143,671 features, 3.75 million
positions), on a 4-core 2.1 GHz Xeon VM with the file in the page cache. It holds geometry and class
only, so the real store is larger and slower.

| Areas cut at | Store | Write | Query at a point, p99 | 1 NM box | 10 NM box |
| --- | --- | --- | --- | --- | --- |
| not cut, 8-byte positions | 132 MB | 1.4 s | 2.5 ms | 2.7 ms | 11 ms |
| 256 positions, 8-byte positions | 148 MB | 2.3 s | 0.27 ms | 0.9 ms | 12 ms |
| 64 positions, 8-byte positions | 162 MB | 3.7 s | 0.24 ms | 1.2 ms | 18 ms |
| 256 positions, delta-encoded | 79 MB | 2.0 s | 0.36 ms | 1.1 ms | 15 ms |

Reading the cells takes 1.2 s. The times are of the box query, decoding and a point-in-area test, over
1,000 places at charted positions. A tenth of the areas have more than 417 positions, the largest
51,891; 1,593 areas have a box over half the size of their cell's.

## The store

- **Cell:** its name, everything in the header of SPEC-0185, and whether it is behind (SPEC-0186). The
  name is the key.
- **Feature:** its cell and place in it, identifier, class, source code, typed values with their three
  states, other attributes, links, and each distinct position quality (QUAPOS, POSACC) of the nodes
  and edges that make it.
- **Files:** the base file and the updates the cell holds, each compressed with gzip (ADR-0031), so
  that later updates can be applied to them.
- **Pieces:** a feature's geometry, in integers of 1e-7 degrees.
  - A point is one piece. Soundings are cut into pieces of at most 64, each with its depth.
  - A line is cut into pieces of at most 64 positions, each starting with the last position of the one
    before. A line also starts a new piece where the position quality changes, and the piece states it.
  - An area with more than 256 positions is cut along parallels and meridians into areas that hold at
    most 256 where that can be done. The pieces cover what the area covers, holes excepted, to within
    2 cm. The edges added by cutting lie inside the area, so they are not its boundary.
  - Each piece has its box in an R*-tree. An edge takes the shorter way round in longitude, and nothing
    stored crosses 180°: what does is cut there.

The source's shared nodes and edges, and their masked and data-limit marks, are not kept (#712 reads
the cells again).

## Operations

Writing and reading are in `database`; the cutting and the boxes are in `chart`, with no file.

| Operation | Does |
| --- | --- |
| `add(cell, files)` | adds the cell and the files it was read from, or replaces the one of its name; says which it did |
| `remove(name)` | removes a cell and all of it |
| `cells()` | the cells, each with its header |
| `sources(name)` | the files kept of a cell |
| `find(area, classes)` | each feature of those classes (or any) with a piece whose box meets the area, with the pieces that do |
| `feature(cell, place)` | one feature with all its pieces |

An area is south, north, west and east, as in SPEC-0163: the edges belong to it, and west greater than
east crosses 180°. `find` may give a piece that is just outside the area; it never leaves out one that
is in it. Its results are in the order of cell name and place.

**What `add` keeps.** A cell replaces the stored one unless it is older: a lower edition, or the same
edition with a lower update number. An older cell changes nothing, except that one of the same edition
which says an update the stored cell does not hold is missing or bad, or that there is a new edition,
marks the stored cell behind in the same way. A cell of the same name from another agency is refused.

The store remembers the highest update of the edition known to exist. A cell added without it is marked
behind, also when it says nothing is missing. News of a new edition stays until a later edition is
compiled.

**Compiling.** `chart-compiler compile <exchange set folder> <data directory>` reads the catalogue, then
each cell with its updates, and adds it to `charts.db` in the data directory. A listed update that is
not there is passed to the reader as absent. A file name that leads out of the folder is not read. Then:

- A **cancelled** cell is removed from the store, unless the stored edition is higher than that of the
  base cell beside the cancellation. Another agency cannot cancel it. The store keeps the day of the
  cancelling file: a cell of that agency issued on or before it is not added again, and one issued
  later is, which ends the cancellation. `remove` forgets the cancellation with the cell.
- A **refused** cell leaves the stored cell of that name, marked behind as damaged.
- Updates **without their base cell** in the set are applied to the files kept of the stored cell,
  as far as they follow one another from its last update, with the same checks as in a whole set
  (SPEC-0186); the cell is then replaced. Their headers say the rest: a cancellation removes the
  stored cell and is kept, a higher edition marks it behind with a new edition, and a later update
  of its edition that was not applied marks it behind, with the reason a whole set would give.
  Those of another agency, an earlier edition or a number the cell already holds do nothing. A cell
  whose kept files are damaged is marked behind as damaged, and the rest of the set is compiled.
- Each cell is one transaction. The command reports what was added, replaced, removed, marked and
  refused, with the warnings, and fails if any cell was refused or left behind.

The store follows SPEC-0103's rules for a file: another schema version, or a file that cannot be read,
is left as it is and reported.

## Acceptance criteria

1. **Given** a cell added, **then** `cells` states its header, and `feature` gives each feature's
   identifier, class, values in their three states, attributes, links and qualities as the cell has
   them, and its positions and depths to within 1e-7 degrees and exactly.
2. **Given** lines and soundings of more than 64, areas of more than 256 positions with holes, and a
   line whose quality changes, **then** they are cut as above: every position is in a piece, and a
   place well inside, outside or in a hole of the area is so in its pieces.
3. **Given** geometry across 180°, **then** its pieces and boxes lie on both sides and none spans the
   world.
4. **Given** an area box, also one across 180°, and classes, **then** `find` gives every feature with a
   piece in it and none of another class, in order.
5. **Given** a newer, equal or older cell of a stored name, **then** it replaces, replaces, or changes
   nothing but the behind mark, as above. **Given** another agency, **then** it is refused.
6. **Given** a cancelled or refused cell, or updates without their base, while its name is stored, or not stored, **then** the store is
   as above, and the report says what happened.
7. **Given** a writer that stops in the middle of a cell, **then** the store holds the old cell or
   none, whole. **Given** a reader while a cell is replaced, **then** it sees the old or the new one.
8. **Given** a store of another version, a file that is not a store, or a damaged stored value,
   **then** the operation says so and nothing panics. **Given** any bytes as a stored geometry or any
   ring as an area to cut, **then** there is no panic, and the pieces hold at most four times the
   positions of the area, however it is shaped.
9. **Given** the NOAA cells, **then** they compile to 183 cells, 143,671 features and 93,176 soundings,
   and at 1,000 places the areas containing the place are the same from the store as from the cells.
10. **Given** the same files, **then** the same store content and the same results in the same order.
11. **Given** a cancellation that was compiled, with or without the cell stored, **then** a set from
    before it does not add the cell, a later issue does, and removing the name forgets it.
12. **Given** a stored cell and a set with only later updates of it, **then** it holds the same as
    if the whole set had been compiled, as far as the updates follow; one that is damaged, missing
    or does not follow leaves the cell as it was, marked behind for that reason.

## Design

No UI. No new dependency: SQLite and its R*-tree are in use (ADR-0032). `tools/check-deps.py` lets
`chart-compiler` use `database`.

## Budgets

None in `goals/budgets.toml`. The implementation records, for the NOAA cells on the machine it names,
the compile time, the store size, and query times at a point and in 1 NM and 10 NM boxes.

Measured on 2026-12-28 on a 4-core 2.1 GHz Xeon VM, release build, file in the page cache: the 183
cells compile in 29 s (a process for each), into 99 MB. With each cell's files kept (measured
later the same day), they compile in 40 s into 132 MB, of which the compressed files are 33 MB. Over 1,000 places of wrecks and obstructions,
`find` of every class took, median and 99th percentile: at a point 0.57 and 0.90 ms (76 features), in
a 1 NM box 1.6 and 3.7 ms (262 features), in a 10 NM box 25 and 62 ms (3,849 features). Opening the
store checks the whole file, which took 0.17 s.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Features are stored in pieces, not as the source's shared edges.** Alternative: each edge once,
   with features pointing to it. That would be smaller, but a point in a large area would need all its
   edges, as in the uncut row above (2.5 ms against 0.27 ms; shared edges themselves were not tried). Cost if wrong: display compiling
   (#712) wants the masked and data-limit marks, and reads the cells again.
2. **A refused cell marks the stored one behind.** Alternative: leave it unmarked. A refused file may
   be a new edition that cannot be read, and an unmarked old cell would then pass as current. A rerun
   of a bad copy of the same cell marks it too, until a good copy is compiled. Cost if wrong: a
   warning the crew did not need.
3. **Areas are cut at 256 positions, lines at 64.** Cutting at 256 made a point query nine times
   faster than uncut and left box queries about as they were; cutting at 64 made 10 NM boxes half
   again as slow. 64 for lines is what tracks use (SPEC-0163). Cost if wrong: two numbers and a
   recompile.
4. **Delta-encoded positions.** Alternative: 8 bytes each. It halves the store (148 to 79 MB) for
   about 0.1 ms on a point query and 3 ms on a 10 NM box. 2,000 cells like these would be near 1 GB;
   that is an estimate from size per cell. Cost if wrong: a recompile.
5. **A store of another version is left alone, and the user removes it.** Alternative: the compiler
   replaces it. The source cells may no longer be at hand, so deleting charts is not done unasked. Cost:
   one manual step after an upgrade that changes the schema.
6. **No backup copy.** Unlike routes and tracks, the store can be compiled again from the cells.
7. **The store keeps each cell's files.** Update-only sets are the weekly ones, and an update
   changes records of the file, not of the store. Alternative: keep the records instead of the
   files, which would need a second format of everything the reader reads. Cost: see the size below,
   and `flate2` (ADR-0031) is used by `database` too.
8. **Applying later updates can clear a damaged mark.** A refused base marks the stored cell, and it
   may have been a newer edition; later updates of the stored edition then make it whole and clear
   the mark, as compiling the whole set of that edition again does. Alternative: only a whole set
   clears it. Cost if wrong: a newer edition goes unnoticed until its next file.
9. **One file for all cells.** Alternative: a file a cell, which makes replacing one a rename but every
   query a search of many files.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 4 to 8, 10 | `database::chart::tests` | unit, on cells built in the test |
| 2, 3 | `chart::pieces::tests` | unit and property |
| 6 | `chart_compiler::compile::tests` | unit, on exchange sets built in the test |
| 8 | fuzz targets for the geometry decoder and the cutting | fuzz |
| 9 | `crates/chart-compiler/tests/noaa.rs` | integration |
| 11 | `database::chart::tests`, `chart_compiler::compile::tests` | unit |
| 12 | `database::chart::tests`, `chart_compiler::compile::tests` | unit |

## Out of scope

- Features and depth through `engine-api`, and telling a client that a cell is behind: #707.
- Display tiles and drawing instructions: #712. The routing index: #710.
- Where the engine keeps the store, and adding and removing charts through `engine-api`: #732.
