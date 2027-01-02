# SPEC-0321: Display settings of a chart picture, checked against the IHO display tests

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052, ADR-0053
- **Issues:** #1268 (part of #712)

## User story

As a developer of the chart display, I want a picture to have the display settings that an ECDIS
has, and the IHO display tests run against it, so that what a picture shows is checked against what
the IHO says it shows.

## What this is

S-164 is the IHO's test data for ECDIS. Part 3 of its instruction manual (edition 2.0.1) gives, for
each case, an exchange set, the settings and the expected picture. Its settings need four things that
a chart picture did not have:

| Setting | Values | Default |
| --- | --- | --- |
| display category | base, standard, all: the display modes of the portrayal catalogue | all |
| boundaries | plain or symbolized | the catalogue's (plain) |
| point symbols | simplified or paper chart | the catalogue's (paper chart) |
| full light lines | on or off | the catalogue's (off) |
| isolated dangers in shallow water | marked or not | the catalogue's (marked) |
| text layers, to hide | important-text (viewing group 11), names (21, 26, 29), light-descriptions (23), other-text (24, 25, 27, 28, 30, 32), and contour-labels (90030, 90031) | none hidden |

A drawing is in a display category when every one of its viewing groups that a display mode holds is
in that mode. A viewing group that no mode holds (the text groups and the mariner's independent
selectors) is not filtered by the category. So a text goes with the feature it belongs to.

The test data is fetched from the IHO working group's repository at a pinned commit, each file with
its checksum, into `target/test-data/s164/`. It is not committed: the files are IHO material (#40).

## Acceptance criteria

1. **Given** display category base, **then** only what the catalogue's base mode holds is drawn;
   standard adds what its standard mode holds; all draws everything. What is left out is counted.
2. **Given** a hidden text layer, **then** no text of its viewing groups is drawn, and the feature
   is.
3. **Given** symbolized boundaries, simplified symbols, full light lines or no marks for isolated
   dangers in shallow water, **then** the rules are
   told, and **given** none, **then** the catalogue's default holds.
4. **Given** `chart draw`, **then** `--category`, `--boundaries`, `--symbols`, `--full-light-lines`,
   `--no-shallow-water-dangers` and `--hide` set these.
5. **Given** the fetch of the test data, **then** each file has its recorded checksum, or the fetch
   fails and leaves no file of that name; a folder that already matches is not fetched again.
6. **Given** the S-164 sets of the three display categories, **then** base draws of the standard set
   only its depth areas, land areas and coastline, a smaller category leaves features of the other
   set out, standard draws the standard set whole and all draws the other set whole.
7. **Given** the S-164 cells of the safety contour, **then** the contour of the asked depth is drawn
   as the safety contour, or the next deeper one where the cell has none of that depth.
8. **Given** the S-164 scale minimum set, **then** features are left out above their scale minimum.
9. **Given** the S-164 sets that a picture can be drawn from, **then** every cell is compiled and
   drawn with no feature that the rules cannot portray, or the number is recorded with its reason.
10. **Given** every test reference of S-164 Part 3 and Part 4, **then** it is recorded as run, with
    its test, or as not run, with a reason.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

The S-164 cases that are not run are listed, each with its reason, in
`crates/chart-compiler/tests/s164/cases.tsv`. Reasons that are missing work have an issue:

- the pick report of a feature: #1324;
- comparing pictures with the IHO's expected pictures: #1325;
- water level adjustment: #1326;
- a switch for each viewing group layer: #1327;
- the damaged cell of the display priority set: #1328;
- navigational warnings (S-124): #1329;
- manual chart updates: #1330;
- the language of a picture's text: #1331;
- the cases that need a screen: #1332.
