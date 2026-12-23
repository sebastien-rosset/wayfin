# SPEC-0061: AIS type 28: aid to navigation in one slot, with mobile aids

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0026

## User story

As a skipper near a drifting marker, a towed object or a newly reported hazard, I want its AIS report to be
read, with where it is, how it moves and how large the area is, so that it can be shown and not ignored.

## Coverage goal

Type 28 came with ITU-R M.1371-6 (February 2026). With it every type of that revision, 1 to 28, decodes (#231).
The revision also names more aid types, one of which a type 21 can carry.

## Acceptance criteria

1. **Given** a type 28 of 168 bits, **then** every field of Table 84 is read into `SlotAidToNavigation`; a shorter
   one is `TooShort`.
2. **Given** the defaults (no position, time stamp 60, resource number 0), **then** they are absent, not zero.
3. **Given** a station type or on-station status, **then** it is named; a reserved one keeps its number. Status 0
   and 1 are both `OnStation`.
4. **Given** dimensions of types 1 to 13, **then** they are a structure, a swing circle, a movement, the corner of a
   polygon, a circle or a line, in metres, metres per second and true directions. A length of 0 is absent.
5. **Given** a mobile aid whose course is 360 to 364, **then** the reason it has none is given. A speed of 60 is
   absent.
6. **Given** a reserved extent type or a value in a reserved range, **then** the whole extent is `Raw`, as sent, so
   that a reserved number is never read as a size, a course or a direction. The other fields still stand.
7. **Given** an aid type, **then** `aid_type_name` names 0 to 50; types 2 to 4 have the names of the new revision
   ("RACON or mobile aid", "Fixed structure", "Emergency wreck marking buoy"; 4 was a spare). Above 50 there is no name.
8. **Given** a sentence that another program encoded (pyais), **then** the values are those it was made from.

## Decisions

1. **The default extent type (0) is `Raw`.** The recommendation points to type 21, whose four distances take 30 bits
   and cannot be in these 20, so it does not say how to read them. Alternative: guess. Cost if wrong: one match arm.
2. **`authenticated` only repeats the sender's flag.** Nothing here checks a signature. Cost if wrong: a consumer that
   trusts it; the field says so.
3. **The new name of type 4 applies to type 21 too.** A sender of the older revision had no meaning for 4. An emergency
   wreck buoy marks a new danger, so "Spare" would hide it. Cost if wrong: a wrong name for a sender that uses 4
   for something of its own.
4. **Nothing is drawn or raised from it yet.** AIS targets reach the store with #212.
5. **The line count of a polygon is given as sent.** Table 84 allows 0 to 8 but says "up to 9 lines", and eight
   numbered corners and the closing one do make nine. The count may be one less than the lines, or 0 may mean "not
   known". A consumer should close the polygon at corner 0 and not rely on the count. Cost if wrong: one field.
6. **One reserved number makes the whole extent `Raw`** (criterion 6). Alternative: drop only that number, which leaves
   half a shape. Cost if wrong: one match arm.

## Design

No UI. `nmea0183::ais` gains `AisMessage::SlotAidToNavigation` and its types.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ais::tests::slot_aid_every_field`, `remaining_types_too_short` | unit |
| 2 | `ais::tests::slot_aid_defaults_are_absent` | unit |
| 3 | `ais::tests::slot_aid_stations_and_statuses` | table-driven |
| 4 | `ais::tests::slot_aid_sizes_and_areas`, `slot_aid_movement`, `slot_aid_lines` | table-driven |
| 5 | `ais::tests::slot_aid_movement` | table-driven |
| 6 | `ais::tests::slot_aid_reserved_extents_are_kept_as_sent` | table-driven |
| 7 | `ais::tests::aid_type_names_of_the_latest_revision` | unit |
| 8 | `ais::tests::slot_aid_written_by_another_program` | unit |

The fuzz target `ais_decode` covers the type like any other. No recording we hold has one.

## Out of scope

- AIS targets in the store: #212.
- Other changes that ITU-R M.1371-6 makes to types 1 to 27: #237.

## Sources

Public references only (ADR-0026).

- ITU-R M.1371-6 (02/2026), free download from itu.int: Table 84 (type 28), Tables 72 and 85 (aid types).
- pyais (MIT): its layout agrees, and its test sentence is the one of criterion 8.
