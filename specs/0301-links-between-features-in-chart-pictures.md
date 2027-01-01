# SPEC-0301: Links between features in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052
- **Issues:** #1267 (part of #712)

## User story

As a navigator, I want a picture to place names and marks as the chart's producer linked them, so
that a name does not cover what the producer moved it away from.

## What this is

Some rules follow the links between features: `TextAssociation` from a feature to the
`TextPlacement` that says where its name goes, and `StructureEquipment` between a structure and
what stands on it. The chart store keeps for each link what S-101 says of it: the feature it leads
to, the name of the association and the role of the other in it. A link is said once and followed
from either end, with the roles turned about. Nothing is guessed when a picture is drawn: what a
source does not say is settled when the cell is read.

- **S-101:** the association and the role as written. The two role names from before S-101 2.0,
  `supports` and `consistsOf`, are read as `theEquipment` and `theComponent`.
- **S-57:** a link to a slave is `StructureEquipment` with the other as `theEquipment`, one to a
  master `StructureEquipment` with the other as `theStructure`. A peer link has no association.

## Acceptance criteria

1. **Given** a feature linked with a `TextPlacement`, **then** its name goes where that says. A
   link to a feature that is not in the cell changes nothing.
2. **Given** a distance mark that stands on a structure, **then** it has no symbol of its own.
3. **Given** a link of an S-101 or S-57 cell, **then** its association and the role of the other are
   as above, and it is followed as that association and no other.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- The S-101 association of the members of an S-57 collection (`C_AGGR`, `C_ASSO`): #1296.
- Associations with information types other than the spatial quality of SPEC-0296: the rules of
  catalogue 2.0.0 draw nothing from one.
