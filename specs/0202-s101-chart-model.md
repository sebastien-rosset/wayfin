# SPEC-0202: S-101 names and structure as the chart data model

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0011, ADR-0014, ADR-0020, ADR-0030
- **Issues:** #831 (tracker #715). Changes the model of SPEC-0185.

## User story

As a skipper or racer, I want a chart to mean the same to the engine whether my hydrographic office
publishes it in S-57 or S-101, so that moving to the new charts changes nothing that I rely on.

## What this is

S-101 is the one vocabulary of the feature model. The S-101 reader (SPEC-0201) already gives it. The
S-57 reader (SPEC-0185) **converts** to it as it reads. Every consumer (the store, the queries, the
route check, the router and later portrayal) reads S-101 names only.

Not implemented: #831

## Sources

- IHO S-101 edition 2.0.0, Feature Catalogue and Data Classification and Encoding Guide
  ([repository](https://github.com/iho-ohi/S-101-Documentation-and-FC)). The catalogue gives S-57
  acronyms as aliases for many of its names, not for all.
- IHO S-65 Annex B, S-57 to S-101 conversion guidance. The edition read so far is the
  [draft 0.0.1](https://iho.int/uploads/user/Services%20and%20Standards/S-100WG/S-101PT6/S-101PT6_2021_INF02A_EN_S-57%20to%20S-101%20Conversion%20Guidance_Draft.pdf);
  the implementation uses the current edition and names it here.
- IHO S-57 Appendix A, for the classes and attributes converted from.
- IHO [S-98 edition 3.0.0](https://iho.int/uploads/user/pubs/standards/S-98/S-98%20Ed%203.0.0_FINAL.pdf),
  for the transition. Section 4.1 quotes IMO MSC.530(106): an ECDIS keeps the chart data in a format
  of its maker's choosing, transformed without loss. Keeping the written attributes serves that.
  Section 17.1 has an ECDIS draw S-57 data by the S-57 and S-52 rules, not the S-101 ones. This spec
  does not choose how to draw (#712).

## The model

Changes to SPEC-0185; the rest of it stands.

- **Feature:** its S-101 feature type name and its S-101 attributes, with nesting written as
  SPEC-0201 writes it (`topmark.topmarkDaymarkShape`).
- **As written:** a feature from an S-57 cell also keeps its S-57 class and every attribute as it was
  written. Nothing that the cell held is lost by converting.
- **Class, typed values, geometry and links** stay as they are. For an S-57 cell they are read from
  what was written, not from the converted names, so an error in the conversion cannot change a depth
  or a clearance.

## Conversion

It runs after update files are applied (SPEC-0186), so updates still work on S-57 records.

- **Names:** each S-57 class and attribute becomes the S-101 feature type or attribute that means the
  same. The table is written in our code; no IHO file is copied into the repository.
- **One to several:** where S-101 splits a class, the feature's own attributes and geometry choose
  the type. `LIGHTS` becomes `LightAllAround`, `LightSectored` or `LightAirObstruction`; `BRIDGE`
  becomes `SpanFixed` or `SpanOpening` where it states a clearance, and `Bridge` otherwise.
- **Nesting:** `OBJNAM` and `NOBJNM` become `featureName`, one for each language. A `TOPMAR` that
  stands on a mark becomes the mark's `topmark`; the `TOPMAR` feature is also kept, so that features
  stay one for one with the cell's records.
- **Values:** a code is renumbered where S-101 renumbers it, and becomes true or false where S-101
  has a Boolean. A value that S-101 does not allow is left out of the converted attributes and gives
  a warning; it remains as written.
- **No counterpart:** a class or attribute that S-101 lacks keeps its S-57 acronym as its name. No
  feature is dropped. The table lists each one with the reason.
- **Derived attributes** that S-57 has no source for are not filled: #832.

## Consumers

- The store keeps both the converted and the written attributes.
- `features` (SPEC-0191) gives S-101 names and codes. Marks and lights are read from S-101 names
  only. The names of files (SPEC-0200) are found by their S-101 names.
- The route check (SPEC-0193) reads `restriction` for features from either kind of cell. Today it
  reads the S-57 number only, so it would miss a restriction from an S-101 cell.

## Acceptance criteria

1. **Given** an S-57 cell with a class and attributes that have a counterpart, **then** each feature
   has the S-101 names and values, and keeps the S-57 class and attributes as written.
2. **Given** each class that S-101 splits, **then** the feature has the type that its attributes and
   geometry choose.
3. **Given** names in two languages, and a topmark on a mark, **then** they are nested as above and no
   feature is lost.
4. **Given** every class and attribute of S-57 Appendix A, **then** each is in the table, with its
   S-101 counterpart or the reason that it has none.
5. **Given** a class or attribute with no counterpart, or a value that S-101 does not allow, **then**
   the feature is kept, the original is kept, and a disallowed value gives a warning.
6. **Given** the base cells in `third-party-data/noaa/`, **then** class, typed values, geometry and
   the number of features are what they were before the conversion, for every feature.
7. **Given** the same area charted in S-57 and in S-101 (built cells), **then** `features` gives the
   same names, and the route check the same findings, restrictions included.
8. **Given** any bytes, **then** reading and converting does not panic, and what it builds is bounded
   by the input.

## Budgets

None in `goals/budgets.toml`. The implementation reports the store size and the read time of the NOAA
cells before and after.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **S-101 is the model, and S-57 is converted.** Replaces decision 1 of SPEC-0185, which kept each
   source's codes. Alternative: keep that, and translate only for portrayal. That leaves the safety
   path untranslated, but every consumer of an attribute handles two vocabularies, and it gets harder
   to change as consumers are added. Cost if wrong: the store and the consumers change back.
2. **Safety values do not go through the conversion.** Alternative: convert everything and read the
   typed values from the result. One path, but a table error could change what the route check
   trusts.
3. **The written attributes are kept.** Alternative: drop them and save space. The conversion loses
   information by design, and pick reports and later fixes to the table need the original. Cost: a
   larger store; the size is not measured yet.
4. **One feature for each S-57 record.** S-101 conversion would also merge sector lights of one place
   into one feature and add bridge geometry. That changes identifiers and counts, and nothing needs it
   yet (#819, #818). Cost if wrong: portrayal of sector lights needs a merging step.
5. **Our own table, not the Feature Catalogue file.** Alternative: read the catalogue's aliases at
   build time. It does not cover every name, and whether its files may be in this repository is not
   settled (#40).

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `chart-compiler`, on cells built in the test | unit |
| 6 | `crates/chart-compiler/tests/noaa.rs` | integration |
| 7 | `route` and `engine` tests | integration |
| 8 | `crates/chart-compiler/fuzz` (`s57_cell`) | fuzz |

## Out of scope

- Derived depths: #832.
- Merging sector lights and reading their sectors: #819.
- Bridge spans as separate geometry: #818.
- Drawing instructions, and the choice between the IHO rules and our own: #712.
