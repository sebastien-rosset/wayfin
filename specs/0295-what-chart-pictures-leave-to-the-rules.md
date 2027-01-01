# SPEC-0295: Objects that the portrayal rules cannot take

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** #1196

## User story

As a navigator, I want a chart picture to show the default symbol only where something is charted
that could not be portrayed, so that it does not mark things that are not there or hide what an
obstruction is.

## What this is

Two groups of features of NOAA cells make the IHO rules fail, and get the default symbol
(a question mark):

- S-57 objects that S-101 does not chart: the collections `C_AGGR`, `C_ASSO` and `C_STAC`, the
  meta objects (`M_…`), a control point (`CTRPNT`) that is no landmark, and any object with no
  geometry. The rules have nothing to run for them.
- Obstructions, rocks and wrecks with neither a sounding nor a clearance depth. The S-101 encoding
  guide gives no clearance depth to a hazard that is always dry or floating where the depths around
  it are charted (SPEC-0202), but the rules need one.

## Acceptance criteria

1. **Given** a collection, a meta object, a control point or a feature with no geometry, **then**
   the rules are not run for it, nothing is drawn for it and it is not counted as a feature that
   could not be portrayed.
2. **Given** an obstruction, a rock or a wreck with neither `valueOfSounding` nor
   `defaultClearanceDepth`, **then** the rules portray it as they do a hazard whose depth is not
   known around it, which the guide gives as -15 m, and its water level effect still says whether it
   dries. The stored chart is not changed.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Features whose geometry the rules do not take, such as a mooring dolphin drawn as a line: they
  keep the default symbol, as the data is not what S-101 allows.
- Cells of S-101 editions before 2.0, which name feature types as the 2.0 rules do not.
