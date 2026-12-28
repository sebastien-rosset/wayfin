# SPEC-0185: Reading S-57 base cells into a chart feature model

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0020, ADR-0023, ADR-0030
- **Issues:** #704 (tracker #715)

## User story

As a skipper or racer, I want the engine to read my official charts completely or to say that it could
not, so that no rock, depth or bridge is missing without my knowing.

## What this is

The first step from a chart file to a checked route (#715): a reader for S-57 base cells (`.000`) and
their exchange set catalogue (`CATALOG.031`), and the feature model it fills. Nothing is stored, drawn
or queried yet.

## Sources

- IHO S-57 edition 3.1, [Part 3, data structure](https://www.ocsdev.noaa.gov/RNC2.0/S-57.pdf): ISO/IEC
  8211 records, feature and vector records, chain-node topology, lexical levels.
- IHO S-57 edition 3.1, [Appendix B.1, ENC product specification](https://www.ocsdev.noaa.gov/RNC2.0/S57AppB%20Product%20Spec.pdf):
  file size, units, datum, factors, checksums, mandatory records.
- Object class and attribute numbers: IHO S-57 Appendix A, cross-checked with the tables GDAL ships
  (MIT).
- [recdis](https://github.com/cguegan/recdis) (MIT or Apache-2.0), as a second opinion. Anything copied
  from it keeps its copyright and licence notices. No GPL or AGPL code is read or copied.

## What the NOAA cells hold

The 183 base cells in `third-party-data/noaa/`, surveyed on 2026-12-28:

| Fact | Value |
| --- | --- |
| Size | 80 MB in all, the largest 4.7 MB |
| Content | 143,270 features, 3.7 million 2-D positions, 93,146 soundings, 119 object classes |
| Header | S-57 edition 03.1, ENC, new data set, WGS84, metres, COMF 10,000,000, SOMF 10 |
| Text | attributes at lexical level 1; national attributes at level 2 in 48 cells |
| Datums | soundings MLLW (12), heights MHW (16), in every cell's header |
| Pointers to vector records | none missing |
| Catalogue checksums | correct in all 183, but written without a leading zero in 16 |
| Update files beside them | 89, not read by this spec (#705) |

## The model

In the `chart` core crate, so that the store, the route check and the router are built and tested on it
without a file. An S-101 reader (#713) fills the same model.

- **Cell:** name, producing agency, edition, update number, issue date, intended usage, compilation
  scale, horizontal datum, the vertical and sounding datums, and its features.
- **Feature:** the producer's identifier (agency, number, subdivision), a **class**, **geometry**,
  typed values, every other attribute as it was written, and its links to other features.
- **Class:** a closed list of the kinds the engine acts on, and `Other`. Every feature also keeps its
  source class code, so an `Other` is never lost.

  | Kind | S-57 classes |
  | --- | --- |
  | depth | DEPARE, DRGARE, DEPCNT, SOUNDG |
  | land | LNDARE, COALNE |
  | dangers | UWTROC, WRECKS, OBSTRN |
  | overhead | BRIDGE, CBLOHD, PIPOHD, CONVYR |
  | coverage and quality | M_COVR, M_QUAL, UNSARE |
  | datum | M_SDAT, M_VDAT |

- **Geometry:** none, a point, soundings (position and depth), lines, or an area of one or more outer
  rings and their holes, in WGS84 degrees. Each edge says whether it lies on the data limit and whether
  it is masked. The position quality and accuracy of a node or edge (QUAPOS, POSACC) stay with it.
- **Typed values,** SI: DRVAL1, DRVAL2, VALDCO, VALSOU, VERCLR, VERCCL, VERCOP, VERCSA, HORCLR,
  SOUACC, POSACC, WATLEV, QUASOU, EXPSOU, VERDAT, CATCOV, CATZOC, SCAMIN.
- **Three states:** a value is **absent** (not written), **unknown** (written empty, or not readable as
  what it should be) or **given**. No default is ever put in its place.

## Operations

In `chart-compiler`, which gets a library next to its binary. Both take bytes and do no I/O.

| Operation | Gives |
| --- | --- |
| `read_cell(bytes, checksum)` | the cell and its warnings, or why it is refused. `checksum` is the catalogue's, if there is one |
| `read_catalogue(bytes)` | the files an exchange set lists, each with its checksum if it has one |

A cell is **refused whole**, with a reason that names the record, when its structure is damaged: a
record or field that does not fit, a pointer to a record that is not there, an area ring that does not
close, a coordinate out of range, a wrong checksum, a missing mandatory record, an edition other than
3.1, a product that is not an ENC, a horizontal datum other than WGS84, units other than metres, a zero
factor, encrypted content, or more than 32 MB.

A **warning** keeps the cell: a typed value that cannot be read (it becomes unknown), or a link to a
feature that the cell does not hold.

## Acceptance criteria

1. **Given** a built cell with a feature of each geometry, **then** the model holds its identifier,
   class, positions, soundings and attributes, with positions exact to the cell's factor.
2. **Given** areas made of several edges in either direction, with holes, more than one outer ring, and
   edges on the data limit and masked, **then** each ring is closed, in order, and each edge keeps its
   marks. Lines made of several edges are joined the same way.
3. **Given** a typed attribute that is absent, written empty, not a number, or given, **then** the model
   says absent, unknown, unknown with a warning, and the value.
4. **Given** an object class or attribute the reader has no name for, **then** the feature is kept with
   its code, geometry and attribute text.
5. **Given** text at lexical level 0, 1 or 2, **then** it is read as ASCII, ISO 8859-1 or UCS-2.
6. **Given** each reason for refusal above, **then** the cell is refused and the reason says which.
7. **Given** a catalogue, **then** its files and checksums are read, a checksum written without leading
   zeros is accepted, and a cell that does not match its checksum is refused.
8. **Given** a cell, **then** the result states its edition and update number, so that it is never taken
   to be more up to date than its base file.
9. **Given** any bytes, **then** neither operation panics, and each ends using memory in proportion to
   the input.
10. **Given** every base cell in `third-party-data/noaa/`, **then** each is read with its checksum, or
    refused for a reason the test lists; its features and soundings are as many as its records hold.
11. **Given** the same bytes, **then** the same result, in the same order.

The pull request also records where the reader and recdis differ on the NOAA cells, and which is right.
recdis is not a dependency and no test needs it.

## Design

No UI. ADR-0006 and `docs/plan.md`: charts are compiled once, in a separate process, so a bad file
cannot take down the engine. No new dependency: the checksum is CRC-32, written here.

## Budgets

None in `goals/budgets.toml`. The implementation adds a benchmark and reports the time to read the
largest NOAA cell and all of them, on the machine it names.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The model has the engine's own kinds and typed values, and keeps the source's codes and text
   beside them.** Alternative: the model is S-57 (acronyms and attribute strings), and S-101 is
   translated into it later. That is less code now, but every consumer then parses strings and decides
   for itself what an empty one means, and S-101's structured attributes do not fit. Cost if wrong: the
   kinds are a layer nobody needed. The list grows as specs need more; it is closed so that a new kind
   makes the compiler point at every place that must handle it.
2. **The model is in `chart` and the reader in `chart-compiler`.** Alternative: a core crate `s57`. The
   runtime never reads cells (ADR-0006), so only the compiler needs the reader. Cost if wrong: a module
   moves.
3. **Our own ISO 8211 and S-57 reader.** Alternatives: GDAL, which is mature but a C++ dependency that
   a fuzzer cannot easily reach into; recdis as a dependency, which is about a month old (started
   2026-11) and has one author. Cost if wrong: a few thousand lines replaced behind two operations.
4. **A damaged cell is refused whole.** Alternative: skip the bad record and keep the rest. A skipped
   record may be the rock, and the chart would look complete. Cost: one bad byte loses a cell until it
   is fixed. If real producers' cells are refused for harmless faults, each such case becomes a warning,
   with the cell as its test.
5. **A value that cannot be read is unknown, not a refusal.** The route check must treat an unknown
   depth or clearance as unsafe (ADR-0020), so this loses no safety. Alternative: refuse the cell.
6. **No full object catalogue yet.** Only the classes and attributes above have names. Alternative: load
   GDAL's tables of every class, attribute and value list, which portrayal and "what is this?" answers
   will want (#712, #707). Cost if wrong: a data file added later.
7. **32 MB a file.** Appendix B.1 allows 5 MB and the largest NOAA cell is 4.7 MB. The limit bounds
   memory and leaves room for producers that exceed the standard. Cost if wrong: a number changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6, 8, 11 | `chart-compiler::s57::tests` | unit, on cells built in the test |
| 7 | `chart-compiler::s57::catalogue::tests` | unit |
| 9 | `crates/chart-compiler/fuzz` (`s57_cell`, `s57_catalogue`) | fuzz |
| 10 | `crates/chart-compiler/tests/noaa.rs` | integration |

## Out of scope

- Update files: #705.
- Storing and indexing the features: #706. Finding them and resolving depth and datum areas: #707.
- Names and value lists for every attribute, and drawing instructions: #712.
- S-101: #713.
- S-63, raster charts, inland ENC and other S-57 products: #714.
