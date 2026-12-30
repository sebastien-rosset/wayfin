# SPEC-0211: What S-57 says in notes and zones of confidence

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0030
- **Issues:** #873

## User story

As a skipper with S-57 charts, I want what the producer wrote in a standard note or a zone of
confidence to reach the S-101 attributes, as it would from an S-101 chart.

## What this is

More of the conversion of SPEC-0202, by S-65 Annex B 2.0.1. The S-57 attributes and the note stay
as written; this only adds.

A **phrase** is a whole note (`INFORM`), or a part of it between semicolons or lines, that reads as
one of the standard texts. Case and a full stop at its end do not matter.

| Feature | Phrase | S-101 |
| --- | --- | --- |
| Anchorage area | Reported anchorage | category of anchorage 15 |
| Navigation line | Measured distance = N metres | measured distance |
| Recommended track, berth, docks | Maximum draught permitted = N metres | maximum permitted draught |
| Offshore production area | Wave farm, Current farm | category 2, 3 |
| Harbour facility, an area | Structure over navigable water | that feature type, its structure category from `CATHAF`, and clearances from Horizontal or Vertical clearance = N metres |

A **zone of confidence** (`CATZOC` of `M_QUAL`) also gives the data assessment, the temporal
variation, the features detected, the seafloor coverage and the uncertainties of position and
depth, with the values of the ZOC table (S-57 Appendix A, as amended; S-67 1.0.0, table 4-1). A
position accuracy (`POSACC`) or sounding accuracy (`SOUACC`) that is written takes the place of the
table's.

## Acceptance criteria

1. **Given** each phrase of the table on its feature, alone or among other parts of a note, **then**
   the attribute is added and the note kept.
2. **Given** a note that only resembles a phrase, a number that is none, or a phrase on another
   feature, **then** nothing is added.
3. **Given** a harbour facility that is an area with the phrase, **then** it converts to a structure
   over navigable water; a point does not.
4. **Given** each zone of confidence, **then** the values of the table are added.
5. **Given** a written position or sounding accuracy, **then** the zone adds none of its own for it.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **Physical AIS aids are not created from the phrase.** S-101 makes it a feature of its own beside
   the aid, which needs an identifier that no chart gave; nothing reads AIS aids from the chart, and
   the note is kept. Alternative: make the feature with a made-up identifier. If wrong: a client
   cannot list charted AIS aids of an S-57 cell until it is done.
2. **The uncertainties are on the area's feature,** not on a spatial quality record. S-65 allows
   both, and the model has no spatial quality for an area.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `chart-compiler::s57::convert::tests` | unit |
