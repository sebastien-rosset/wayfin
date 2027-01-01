# SPEC-0300: Links between features in chart pictures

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
what stands on it. The host gave them none. The chart store keeps for a link only whether the other
is the master, a slave or a peer, so the association is told from that and from what is linked to:
a link with a `TextPlacement` is a `TextAssociation`, a master or slave link is a
`StructureEquipment`. A link is followed from either end.

## Acceptance criteria

1. **Given** a feature linked with a `TextPlacement`, **then** its name goes where that says. A
   link to a feature that is not in the cell changes nothing.
2. **Given** a distance mark that stands on a structure, **then** it has no symbol of its own.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Associations with information types other than the spatial quality of SPEC-0296: the rules of
  catalogue 2.0.0 draw nothing from one.
