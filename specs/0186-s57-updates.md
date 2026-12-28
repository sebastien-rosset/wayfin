# SPEC-0186: Applying S-57 update files to a base cell

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0020, ADR-0023, ADR-0030
- **Issues:** #705 (tracker #715). Builds on SPEC-0185.

## User story

As a skipper or racer, I want my charts to include the corrections published for them, and to be told
when one does not, so that I never take an old chart for a current one.

## Sources

- IHO S-57 edition 3.1, [Part 3, clause 8](https://iho.int/uploads/user/pubs/standards/s-57/31Main.pdf):
  record update instructions, record versions, and the pointer and coordinate control fields.
- IHO S-57 edition 3.1, [Appendix B.1](https://iho.int/uploads/user/pubs/standards/s-57/20ApB1.pdf),
  clauses 5.7 and 6.4: update numbers, editions, re-issues, cancellation and the update file.

## What the NOAA update files hold

The update files in `third-party-data/noaa/`, surveyed on 2026-12-28 with a throwaway script that
applied them by the rules below:

| Fact | Value |
| --- | --- |
| Files | 89, for 45 of the 183 cells, up to 7 for one cell, the largest 52 KB |
| Sequence | each cell's run from 1 without a gap; the number in the file matches its extension |
| Kind | all revisions of the same edition; no cancellation, new edition or re-issue |
| Records | 1,867 feature and 2,092 vector update records: insert, delete and modify |
| Same record twice in one file | common (1,088 times), each with the next version |
| Against the rules | every target exists, every version is the next one, every index is in range, no pointer is left dangling |
| After all updates | 143,671 features and 93,176 soundings |

## Operation

`read_cell` of SPEC-0185 also takes the cell's updates, in order. Each is its number (the file's extension), its bytes,
or nothing when the catalogue lists a file that is not there, and the catalogue's checksum if there is
one.

The cell states the number and issue date of the **last update applied**, and whether it is **behind**:

| Behind because the next update | |
| --- | --- |
| is not there | a listed file is absent |
| is not the next number | a gap, a repeat or the wrong order |
| fails its checksum | |
| is damaged | for any reason below |
| is for another cell or another edition | a different name, agency or edition number |
| announces a new edition | a file with only DSID, one edition higher |

A cell that is behind holds the base and every update **before** the one that stopped it. No update
after it is applied. An update is applied **whole or not at all**.

- **Cancellation** (edition number 0): the cell is **refused** as cancelled, also when an update before
  the cancellation cannot be applied.
- **Re-issue:** a base file with update number *n* already holds updates 1 to *n*. Those files are
  passed over, and *n* + 1 is next.

## Applying a record

Records keep their names (RCNM, RCID) from the base. Within a file they apply in the order written.

- **Insert:** the name is not in use, and the version is 1.
- **Delete:** the record is there, the version is the next one, and no other field comes with it.
- **Modify:** the record is there and the version is the next one. A feature keeps its class, geometry
  primitive and identifier.
  - An attribute is added or replaced. A value of the delete character removes it.
  - FSPT, FFPT and VRPT pointers change only as their control field (FSPC, FFPC, VRPC) says: insert,
    delete or replace, from an index that counts from 1.
  - Coordinates and soundings change only as SGCC says. The one exception is the standard's: points
    added to an edge that has none between its nodes come without SGCC.

An update is **damaged** when a record breaks a rule above, an index or count does not fit its target,
its records are not as many as its DSSI declares, or it holds a field that an update file may not. It is
also damaged when the cell that results would be refused by SPEC-0185 (a missing pointer target, a ring
that does not close, a coordinate out of range), **unless a later update given puts it right**: the
cell is checked once all have been applied, and after each one only to find where to stop when that
fails. Its warnings are those of SPEC-0185.

An update is also damaged when the updates together would make the reader go over more than about 30
million list entries again. NOAA's need a few thousand.

## Acceptance criteria

1. **Given** an update that inserts, deletes and modifies features, nodes, edges and soundings,
   **then** the cell is as if it had been written that way, and states the update's number and date.
2. **Given** attributes added, replaced and removed, **then** typed values and kept attributes follow,
   and a removed typed value is absent.
3. **Given** each pointer and coordinate control instruction, at the start, middle and end of its
   list, and points added to a straight edge, **then** the geometry is as the standard says.
4. **Given** several updates, also with one record changed more than once in a file, **then** they
   apply in order.
5. **Given** each reason to be behind in the table, **then** the cell has the updates before it, says
   it is behind, why and at which number, and no later update is applied.
6. **Given** each way to be damaged, also late in a file after sound records, **then** nothing of that
   update is applied.
7. **Given** a cancellation, **then** the cell is refused as cancelled.
8. **Given** a re-issued base with update number *n*, **then** updates up to *n* are passed over and
   *n* + 1 applies.
9. **Given** any bytes as base or update, **then** there is no panic, and the time and memory used grow
   in proportion to the size of the files and, at worst, to their number times the size of the base. One
   long edge can be changed thousands of times, and a long list rewritten without end is refused.
10. **Given** the NOAA cells with their updates, **then** none is behind or refused, each states its
    last update number, and there are 143,671 features and 93,176 soundings in all (a new snapshot
    updates these figures).
11. **Given** the same files, **then** the same result.

## Design

No UI. The model in `chart` gains the behind state, so that the store, the queries and the route check
cannot take a cell without it. Updates are applied to the records before the model is built, so the
SPEC-0185 checks cover the result. No new dependency.

## Budgets

None in `goals/budgets.toml`. The benchmark adds all NOAA cells with their updates.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A cell with a bad or missing update is kept, and marked behind.** Alternative: refuse the whole
   cell. An older chart that says it is old is more use at sea than no chart, and paper and ECDIS
   practice both keep the last good state. The risk is a consumer that ignores the mark, which is why
   it is in the model. Cost if wrong: the reader refuses where it now marks.
2. **A cancelled cell is refused.** Alternative: keep it, marked. The producer has withdrawn it. Cost
   if wrong: an area has no chart where an old one would have helped.
3. **Changes the standard does not describe damage the update** (pointers or coordinates without a
   control field, a changed class or identifier). Alternative: guess what was meant. A wrong guess
   moves a shoreline or a depth. NOAA's files follow the rules. Cost if wrong: another producer's cell
   stays behind until the case is added.
4. **The caller lists the updates, including absent ones.** The reader takes bytes and does no I/O, so
   it cannot know of a last update that nobody mentions. Alternative: the reader walks the exchange
   set folder. Cost if wrong: the walking code moves into the reader.

5. **The cell is checked when all updates have been applied.** Alternative: after every update, which
   an earlier draft asked for. That reads the whole cell once for each update: 999 empty updates of the
   largest NOAA cell took 31 seconds. A cell that a later update puts right is the one the producer
   meant. When the final cell is bad, each step is still checked, so the slow path is only for damaged
   sets.
6. **A limit on repeated work** (2^25 entries). Alternative: none. Without it a 9 MB update took 101
   seconds. Cost if wrong: a producer with very long lists and very many updates is left behind until
   the limit is raised.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8, 11 | `chart-compiler::s57::tests` | unit, on files built in the test |
| 9 | `crates/chart-compiler/fuzz` (a target with updates) | fuzz |
| 10 | `crates/chart-compiler/tests/noaa.rs` | integration |

## Out of scope

- Replacing or removing a cell already in a chart store: #706.
- Telling an API client that an answer comes from a cell that is behind: #707.
- Text and picture files that travel with updates: #728.
