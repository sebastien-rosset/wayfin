# SPEC-0202: S-101 names and structure as the chart data model

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0011, ADR-0014, ADR-0020, ADR-0030
- **Issues:** #831, #832 (tracker #715). Changes the model of SPEC-0185.

## User story

As a skipper or racer, I want a chart to mean the same to the engine whether my hydrographic office
publishes it in S-57 or S-101, so that moving to the new charts changes nothing that I rely on.

## What this is

S-101 is the one vocabulary of the feature model. The S-101 reader (SPEC-0201) already gives it. The
S-57 reader (SPEC-0185) **converts** to it as it reads. Every consumer (the store, the queries, the
route check, the router and later portrayal) reads S-101 names only.

## Sources

- IHO S-101 edition 2.0.0, Feature Catalogue and Data Classification and Encoding Guide
  ([repository](https://github.com/iho-ohi/S-101-Documentation-and-FC)). The catalogue gives S-57
  acronyms as aliases for many of its names, not for all.
- IHO S-65 Annex B, S-57 ENC to S-101 conversion guidance, edition 2.0.1 (October 2026). The IHO
  publishes it on its standards pages; no copy is kept here. Clause numbers below and in the rules
  are its own.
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

- **Rules as data:** what each class and attribute becomes is in `data/s101/s57-conversion.json`,
  written by hand from the guidance, each rule with its clause. `tools/gen_s101_tables.py` writes the
  Rust tables from it. No IHO file is copied into the repository.
- **Allowed values** are generated from the S-101 Feature Catalogue, which the person who runs the
  generator downloads; the rules record its SHA-256. With the catalogue, the generator refuses a
  feature type, attribute path or value in the rules that the catalogue does not have.
- **One to several:** where S-101 splits a class, the feature's attributes and geometry choose the
  type. Where S-101 has no feature for that case (a road at a point, an obscured light), the feature
  keeps its S-57 acronym.
- **Per feature type:** an attribute that the guidance does not convert for a type is left out of
  the converted attributes, without a warning. A type's mandatory attribute that the guidance fills
  (the category of a bridge drawn as a landmark) is added.
- **Nesting:** `OBJNAM` and `NOBJNM` become `featureName`, one for each language. A `TOPMAR` that
  stands on a mark becomes the mark's `topmark`, and on a light vessel, pile, dolphin, bollard or
  mooring buoy it is a `Daymark`. The `TOPMAR` record stays a feature. Each record stays a feature;
  SPEC-0312 adds some.
- **Values:** a code is renumbered where S-101 renumbers it, and becomes true or false where S-101
  has a Boolean. A value that S-101 does not allow is left out of the converted attributes and gives
  a warning; it remains as written.
- **No counterpart:** a class or attribute that S-101 lacks keeps its S-57 acronym as its name. No
  feature is dropped. The rules list each one with the reason.
- **Derived attributes** that S-57 has no source for are derived: see below.

A new edition of the catalogue needs a new download, `--accept`, and mending what is reported. A new
edition of the guidance needs its list of changes read into the rules. Only a new kind of rule needs
code.

## Derived depths

The IHO portrayal rules read two attributes that S-57 does not have, on `Obstruction`,
`UnderwaterAwashRock` and `Wreck`. They are derived from the areas of the same cell that cover the
hazard, as the S-101 Data Classification and Encoding Guide (edition 2.0.0, clauses 30.1 and 30.4)
and S-65 Annex B (clauses 6.1.2 and 6.2) say. Nothing but portrayal reads them.

- **Covered by:** the depth areas, dredged areas and unsurveyed areas that the hazard's point, line
  or area meets.
- **`surroundingDepth`:** the deepest charted minimum depth of the covering areas; 0 where only
  unsurveyed areas cover it.
- **`defaultClearanceDepth`:** only where no depth and no height is charted for the hazard. From the
  guide's tables 30.1 to 30.3; their "least depth" is the shoalest minimum depth, and applies only
  where every covering area charts one. Where the tables have no row (a wreck of category 1 that
  covers and uncovers in unsurveyed water) it is -15, the most cautious value in them. A category
  that is written and unknown is not the same as none.
- **A dredged area with no charted depth** counts as unknown: the depth taken for it (SPEC-0204) is
  our inference and is not written into a chart attribute.
- **Bounded:** the work for one cell, and what is held for it, are limited. Past the work limit the
  remaining hazards get neither; where the depth areas are more than may be held, all do, as a part
  of them could miss the shoalest. Either way there is a warning.

## Consumers

- The store keeps both the converted and the written attributes, and its version is raised.
- `features` (SPEC-0191) gives S-101 names and codes. The names of files (SPEC-0200) are found by
  their S-101 names.
- **Marks and lights**, which the route check and the router also read, are read like the typed
  values: from what was written for a feature from an S-57 cell, and from the S-101 names otherwise.
  A value that S-101 does not allow (a faint light, an interrupted quick light) is still a fact
  about the light.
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
   the number of features are what they were before the conversion.
7. **Given** the same mark charted in S-57 and in S-101 (built cells), **then** both readers give the
   same feature type, attribute names and codes; and the route check finds a restriction written
   either way.
8. **Given** any bytes, **then** reading and converting does not panic, and what it builds is bounded
   by the input.
9. **Given** the rules and the Feature Catalogue, **then** the generator writes the committed table
   from the rules, and refuses a name, path or value that the catalogue does not have.
10. **Given** an obstruction, rock or wreck in a depth area, **then** it has `surroundingDepth`, and
    no other feature does.
11. **Given** a hazard with no charted depth or height, **then** it has the
    `defaultClearanceDepth` of the guide's tables; with either, none.
12. **Given** a hazard that meets two depth areas, **then** the deeper surrounds it and the shoaler
    bounds its clearance.
13. **Given** a hazard in unsurveyed water, in an area of unknown depth, or in none, **then** the
    tables for unknown depth apply, or nothing is derived; and past the work limit of a cell the
    remaining hazards get neither, with a warning.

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
4. **One feature for each S-57 record** (replaced by SPEC-0312). S-101 conversion would also merge sector lights of one place
   into one feature and add bridge geometry. That changes identifiers and counts, and nothing needs it
   yet (#819, #818). Cost if wrong: portrayal of sector lights needs a merging step.
5. **Our own rules, and generated tables.** Alternative: read the catalogue's aliases at build time.
   They do not cover every name, and whether its files may be in this repository is not settled
   (#40). Cost: `values.rs` can be checked against the catalogue only by someone who has downloaded
   it.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `chart-compiler`, on cells built in the test | unit |
| 6 | `crates/chart-compiler/tests/noaa.rs` | integration |
| 7 | `chart-compiler` (both readers) and `route` tests | unit |
| 8 | `crates/chart-compiler/fuzz` (`s57_cell`) | fuzz |
| 9 | `tools/tests/test_gen_s101_tables.py` | unit |
| 10 to 13 | `chart-compiler`, on cells built in the test | unit |

## Out of scope

- What the guidance takes from standard phrases in `INFORM`, and from `CATZOC` into position and
  depth accuracy: SPEC-0211.
- Merging sector lights and reading their sectors: #819.
- Bridge spans as separate geometry: #818.
- Drawing instructions, and the choice between the IHO rules and our own: #712.
