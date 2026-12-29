# SPEC-0207: S-101 update files

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0023
- **Issues:** #817 (tracker #715). Builds on SPEC-0201 and SPEC-0186.

## User story

As a skipper whose hydrographic office publishes S-101 charts, I want their updates applied, and to
be told when a chart lacks one.

## What this is

The S-101 reader of SPEC-0201 takes a base cell and its update files (`.001` and on) and gives the
cell as updated. It behaves as the S-57 reader does in SPEC-0186: the same reasons to be behind, the
same mark, the same refusal of a cancelled cell. Only the encoding differs.

## Sources

IHO [S-100 edition 5.2.0](https://iho.int/uploads/user/pubs/standards/s-100/S-100_5.2.0_Final_Clean.pdf),
Part 10a (record, coordinate, segment, component, association and attribute update instructions) and
Part 17 clause 17-4.4.1 (editions, updates and cancellations). No IHO test dataset has an update
file, so the tests build their own.

## Applying

- A record is inserted, deleted or modified by its update instruction. An inserted record is of
  version 1. A deletion or modification names a record that is there, with a record version one
  higher than the one held; a deletion carries nothing else.
- An update file has its own tables of codes: classes, attributes and roles are matched by name.
- Attributes are addressed by their code and index under their parent. A complex attribute whose
  last part is deleted goes with it.
- Coordinates, curve segments and composite curve components are changed at their index. Surface
  rings, spatial and feature associations and masks are added and removed by what they name.
- A composite curve may come to use a curve or composite curve that a later update added.

## Behind

As SPEC-0186: a missing update, one out of sequence, a wrong checksum, another cell or edition, the
notice of a new edition, or a damaged update stops at the last update that leaves a sound cell, which
is marked behind. A change the standard does not describe damages the update (a changed class or
identifier, a list changed without its control field, a different coordinate factor, origin or
sounding datum). A
cancellation (edition 0, no records) refuses the cell.

## Acceptance criteria

1. **Given** an update that inserts, deletes and modifies features, points, soundings, curves,
   composite curves, surfaces and information records, **then** the cell is as if written that way,
   and states the update's number and date.
2. **Given** attributes inserted, modified and deleted, also inside complex attributes and among
   repeated ones, **then** typed values and kept attributes follow.
3. **Given** each coordinate, segment and component instruction, **then** the geometry is as the
   standard says.
4. **Given** an update whose code tables number things differently from the base, **then** the names
   are right.
5. **Given** each reason to be behind, **then** the cell has the updates before it, says why and at
   which number, and no later update is applied.
6. **Given** each way to be damaged, also late in a file after sound records, **then** nothing of that
   update is applied.
7. **Given** a cancellation, **then** the cell is refused as cancelled.
8. **Given** a re-issued base with update number *n*, **then** updates up to *n* are passed over.
9. **Given** any bytes as base or update, **then** there is no panic, and repeated work is limited.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **The S-57 rules for a bad update apply** (keep the last sound state, mark it behind). Alternative:
   refuse the cell. See SPEC-0186.
2. **Record versions are required to follow.** Alternative: ignore them and rely on the file sequence.
   A producer that does not increase them leaves the cell behind, which is visible; the other mistake
   is silent.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 8 | `chart-compiler::s101::tests::updates` | unit, on files built in the test |
| 9 | `crates/chart-compiler/fuzz` (`s101_updates`) | fuzz |

## Out of scope

- Exchange sets and the chart library: the rest of #817.
- Digital signatures (S-100 Part 15).
