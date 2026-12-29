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
| Text | attributes at lexical level 1; 48 cells declare level 2 for national attributes, but none of those has one |
| Datums | soundings MLLW (12), heights MHW (16), in every cell's header |
| Pointers to vector records | none missing |
| Record counts in the header | match the records in all 183 |
| Feature identifiers | five repeat within their cell |
| Catalogue checksums | correct in all 183, but written without a leading zero in 16 |
| Update files beside them | 89, not read by this spec (#705) |

## The model

In the `chart` core crate, so that the store, the route check and the router are built and tested on it
without a file. An S-101 reader (#713) fills the same model.

- **Cell:** name, producing agency, edition, update number, issue date, intended usage, compilation
  scale, the vertical and sounding datums, and its features. The horizontal datum is always WGS84.
- **Feature:** the producer's identifier (agency, number, subdivision), a **class**, **geometry**,
  typed values, every other attribute as it was written, and its links to other features with their
  relationship (master, slave, peer). The identifier is **not a key**: NOAA cells repeat it, and every
  feature is kept.
- **Class:** one variant for each object class the engine acts on, and `Other`. Every feature also keeps
  its source class code, so an `Other` is never lost. `Other` never means safe water, and a place with
  no depth area or dredged area is not thereby navigable.

  | Group | S-57 classes, one variant each |
  | --- | --- |
  | depth | DEPARE, DRGARE, DEPCNT, SOUNDG |
  | land | LNDARE, COALNE |
  | dangers | UWTROC, WRECKS, OBSTRN |
  | structures and obstacles | SLCONS, PONTON, FLODOC, HULKES, PYLONS, DAMCON, DYKCON, CAUSWY, GATCON, LOKBSN, MORFAC, OFSPLF, FSHFAC, PILPNT, MARCUL, OILBAR, LOGPON |
  | overhead | BRIDGE, CBLOHD, PIPOHD, CONVYR |
  | marks and lights | BOYLAT, BOYCAR, BOYISD, BOYSAW, BOYSPP, BCNLAT, BCNCAR, BCNISD, BCNSAW, BCNSPP, LITFLT, LITVES, LIGHTS, DAYMAR, TOPMAR |
  | restrictions and cautions | RESARE, ACHARE, CBLSUB, CBLARE, PIPSOL, PIPARE, MIPARE, CTNARE, PRCARE |
  | channels and traffic | FAIRWY, DWRTCL, DWRTPT, TWRTPT, RECTRC, RCRTCL, NAVLNE, TSSLPT, TSSRON, TSSCRS, TSSBND, TSELNE, TSEZNE, ISTZNE |
  | coverage, scale and quality | M_COVR, M_CSCL, M_QUAL, UNSARE |
  | datum and buoyage | M_SDAT, M_VDAT, M_NSYS |

- **Geometry:** none, a point, soundings (position and depth), lines, or an area of **one** outer ring
  and its holes, in WGS84 degrees. The cell holds each node and edge **once**; geometry refers to them,
  with a direction, whether the edge lies on the data limit and whether it is masked. An outer ring cut
  by the data limit (USAG 3) is still the outer ring. A ring is closed when its edges meet at the same
  connected node, not merely at equal positions. The position quality and accuracy of a node or edge
  (QUAPOS, POSACC) stay with it.
- **Source codes** (class and attribute) are held so that a number (S-57) and a name (S-101) both fit.
  Attributes are flat here; #713 adds the nesting S-101 needs.
- **Typed values,** SI: DRVAL1, DRVAL2, VALDCO, VALSOU, VERCLR, VERCCL, VERCOP, VERCSA, HORCLR,
  SOUACC, POSACC, WATLEV, QUASOU (a list), EXPSOU, VERDAT, CATCOV, CATZOC, SCAMIN. Light, mark and
  restriction attributes are kept as written; the specs that use them type them.
- **Three states:** a value is **absent** (not written), **unknown** (written empty, or not readable as
  what it should be) or **given**. No default is ever put in its place. A number that is not finite, a
  negative clearance and a code the standard does not define are unknown. A negative depth is valid (it
  dries).

## Operations

In `chart-compiler`, which gets a library next to its binary. Both take bytes and do no I/O.

| Operation | Gives |
| --- | --- |
| `read_cell(bytes, checksum)` | the cell and its warnings, or why it is refused. `checksum` is the catalogue's, if there is one |
| `read_catalogue(bytes)` | the files an exchange set lists, each with its checksum if it has one |

A cell is **refused whole**, with a reason that names the record where there is one, when:

- its structure is damaged: a record or field does not fit, or the fields do not cover the record's
  field area once each; a mandatory record (DSID, DSSI, DSPM) is missing; the records are not as many
  as DSSI declares; two vector or two feature records have the same name; a record or field is of a
  kind the reader does not know; a header record, a field of a record, a typed attribute or a
  position quality is written twice; soundings are beside positions, or on an edge; a pointer is to a
  record that is not there, or has an orientation, usage or mask the standard does not define (a
  line's edge may leave its usage unsaid, and any edge its mask); a feature names an edge or a
  sounding record twice; an edge lacks an end node; an area has a ring that does not close or a second
  outer ring; a coordinate is out of range; or a factor is zero;
- its checksum is wrong;
- it is not what this spec reads: an edition other than 3.1, a product that is not an ENC, a revision
  (update) file, a horizontal datum other than WGS84, or units other than metres;
- it is over 32 MB.

An encrypted file is not recognised as such; it is refused as damaged. A catalogue is refused when its
structure is damaged or it is over 32 MB.

A **warning** keeps the cell: a typed value or a position quality that cannot be read (it becomes
unknown); an intended usage, compilation scale or datum in the header that the standard does not
define (it becomes unknown); or a link to a feature that the cell does not hold, or to an identifier
that more than one feature has.

## Acceptance criteria

1. **Given** a built cell with a feature of each geometry, **then** the model holds its identifier,
   class, positions, soundings and attributes, with positions exact to the cell's factor.
2. **Given** areas made of several edges in either direction, with holes, an outer ring cut by the data
   limit, and edges on the data limit and masked, **then** each ring is closed, in order, and each edge
   keeps its marks. Lines made of several edges are joined the same way.
3. **Given** a typed attribute that is absent, written empty, or given, **then** the model says absent,
   unknown, and the value. **Given** text that is not a number, `nan`, `inf`, `1e999`, a negative
   clearance or an undefined code, **then** unknown with a warning.
4. **Given** each class in the table, **then** the feature has that variant. **Given** an object class or
   attribute the reader has no name for, **then** the feature is kept with its code, geometry and
   attribute text. **Given** two features with one identifier, **then** both are kept.
5. **Given** text at lexical level 0, 1 or 2, **then** it is read as ASCII, ISO 8859-1 or UCS-2, with the
   two-byte terminators of level 2. (NOAA has no level 2 text, so built cells cover it.)
6. **Given** each reason for refusal above, **then** the cell is refused and the reason says which.
7. **Given** a catalogue, **then** its files and checksums are read, a checksum written without leading
   zeros is accepted, and a cell that does not match its checksum is refused.
8. **Given** a cell, **then** the result states its edition and update number, so that it is never taken
   to be more up to date than its base file.
9. **Given** any bytes, **then** neither operation panics. The model holds each position of the file
   once, so what it stores grows in proportion to the input, also when many features share one long
   edge.
10. **Given** the 183 base cells in `third-party-data/noaa/`, **then** all are read with their
    checksums, each with as many features as its DSSI declares, and 93,146 soundings in all (a new
    snapshot updates these figures).
11. **Given** the same bytes, **then** the same result, in the same order.
12. **Given** a header whose intended usage, scale or datum the standard does not define, **then** the
    cell is read, that value is unknown, and there is a warning. No default takes its place.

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
   beside them.** (SPEC-0202 changes this: S-101 names become the model.) Alternative: the model is S-57 (acronyms and attribute strings), and S-101 is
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
6. **No full object catalogue yet.** Only the classes and typed attributes above have names. Alternative: load
   GDAL's tables of every class, attribute and value list, which portrayal and "what is this?" answers
   will want (#712, #707). Cost if wrong: a data file added later.
7. **32 MB a file.** Appendix B.1 allows 5 MB and the largest NOAA cell is 4.7 MB. The limit bounds
   memory and leaves room for producers that exceed the standard. Cost if wrong: a number changes.
8. **A field or record the reader does not know refuses the cell.** S-57 defines records that an ENC
   does not use, and none of the NOAA cells has one. Alternative: pass over it with a warning. An
   unknown field may be positions or a depth in another form, and passing over it would leave a chart
   that looks complete. Cost if wrong: a producer's cell is refused until the field is added.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6, 8, 11, 12 | `chart-compiler::s57::tests` | unit, on cells built in the test |
| 7 | `chart-compiler::s57::tests` | unit |
| 9 | `crates/chart-compiler/fuzz` (`s57_cell`, `s57_records`, `s57_catalogue`) | fuzz |
| 10 | `crates/chart-compiler/tests/noaa.rs` | integration |

## Out of scope

- Update files: #705.
- Storing and indexing the features: #706. Finding them and resolving depth and datum areas: #707.
- Names and value lists for every attribute, and drawing instructions: #712.
- Typed light, mark and restriction attributes: #707 and #708, which use them.
- S-101: #713.
- S-63, raster charts, inland ENC and other S-57 products: #714.
