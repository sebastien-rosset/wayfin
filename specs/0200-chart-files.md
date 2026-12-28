# SPEC-0200: The text and picture files of charts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0032
- **Issues:** #728 (tracker #715). Builds on SPEC-0186 and SPEC-0187.

## User story

As a skipper, I want the notes and pictures that a chart's features refer to, so that I can read the
harbour rule or see the landmark without the chart set at hand.

## What this is

An S-57 feature names files in its attributes: TXTDSC and NTXTDS a text, PICREP a picture. The files
travel in the exchange set beside the cell. The store keeps, for each cell, those that its features
name, and a client of `engine-api` reads one by cell and name, the name being the attribute's value.
The bytes are given as they are; the engine does not read or convert them.

- A name is matched with the files that the set's catalogue lists in the cell's folder, without
  regard to case. A name is never used as a path.
- After a cell of a set is added or replaced, also by a set with only updates of it, the kept
  files are: for each name the stored cell refers to, the set's file of that name if it has one,
  else the one kept before. Files no longer referred to are dropped.
- A file is kept when its catalogue checksum, if given, is right and it has at most 4 MiB. Otherwise
  the one kept before stays.
- A set that adds or replaces nothing of a cell (an older one, or updates already applied) changes
  no file.
- Removing or cancelling a cell removes its files.

## Acceptance criteria

1. **Given** a set whose features name text and picture files, **then** each is read back by cell and
   name, byte for byte, and a name no feature refers to is not kept.
2. **Given** an update set with a new version of a file, **then** the new one is read; **given** one
   that does not carry it, **then** the earlier stays; **given** an update after which no feature
   names it, **then** it is gone.
3. **Given** a file whose checksum is wrong, that is too large, that is not in the set or that the
   catalogue places outside the set, **then** it is not kept, the one kept before stays, and the cell
   is compiled.
4. **Given** a cell that is removed or cancelled, **then** its files are gone.
5. **Given** an older set, **then** the kept files are unchanged.
6. **Given** an unknown cell or name, **then** the answer is none; **given** a damaged kept file,
   **then** the query says so and nothing panics.
7. **Given** the NOAA cells, **then** every text file a feature names that the set carries is kept.


## Design

No UI. No new dependency: the files are compressed as the kept cell files are (SPEC-0187). The store
schema version goes up.

## Budgets

Measured on 2026-12-28: the NOAA cells name 500 files, which add 0.6 MB, compressed, to a store of
133 MB.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The bytes are kept in the store.** Alternative: files beside the store. Cost if wrong: the store
   grows; NOAA's text files are under 5 MB.
2. **At most 4 MiB a file.** S-57 text files are a few kilobytes and pictures are small; the limit
   keeps a hostile set from filling the disk. A larger file is not kept, and says nothing.
3. **Kept when a set does not carry it.** An update set need not repeat unchanged files. Cost if
   wrong: a file a producer withdrew without removing its reference stays.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 3 to 5 | `crates/chart-compiler/tests/files.rs` | integration, on a NOAA set |
| 2, 4, 6 | `database::chart::tests` | unit |
| 7 | `crates/chart-compiler/tests/noaa.rs` | integration, on the NOAA cells |

## Out of scope

Showing them on a screen (a UI issue when UI work starts). Text in other character sets is given as
its bytes.
