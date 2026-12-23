# SPEC-0079: AIS safety texts and the areas of type 28, kept in the store

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026

## User story

As a skipper, I want to read the safety messages that stations send, and to know how large the area or
the object is that a mobile aid reports, so that a warning or a hazard is not lost after it is decoded.

## Scope

The store (`navcore`) keeps the text of AIS types 12 and 14 and the extents of type 28; `ingest::mapping::ais`
tells it; the headless engine prints both. Time is an argument. Nothing raises an alarm.

## Acceptance criteria

### Safety messages

1. **Given** a type 14 of a station that is no distress beacon, **then** the store has its text as a safety
   message from that MMSI, with no addressee; **given** a type 12, the addressee is its destination.
2. **Given** a type 14 of a distress beacon that says its state (`ACTIVE`, `TEST`, `OFF`, `CANCEL`),
   **then** it changes the beacon state only; any other text of a beacon is also kept as a message.
3. **Given** a safety message with no text, **then** nothing is kept.
4. **Given** the same text from the same station to the same addressee again, **then** there is one message,
   with the time it was first heard, the time and the source it was last heard from.
5. **Given** a message not heard for more than 24 hours, **then** it is gone at the next tick.
6. **Given** 100 messages and a new one, **then** the one heard longest ago is dropped.
7. **Given** a safety message, **then** it makes no target by itself, and it stays when its sender's target is
   dropped or its connection is removed.

### Areas of type 28

8. **Given** a type 28 with a structure, a swing circle, a movement, a polygon corner, a circle or a line,
   **then** the target keeps that part with the position of its message; a raw extent keeps nothing.
9. **Given** a message that says more extents follow, **then** the part replaces the one of its kind (a corner
   by its number, a line by its kind) and the others stay; **given** one that says none follow, it replaces
   all of them.
10. **Given** a corner of a polygon with another line count, **then** the corners held are dropped first.
11. **Given** a part not heard for more than 9 minutes, **then** it is no longer among the target's parts.
12. **Given** more than 20 parts, **then** the one heard longest ago is dropped.
13. **Given** a message older than the part it would replace, **then** the part stays.
14. **Given** a type 28 that says the aid is off station at an unknown position, **then** its part has no
    position.

### Printing

15. **Given** the headless engine, **then** each safety message is a line with sender, addressee, age and text,
    and each part of a target is a line with the MMSI, what it is and its sizes.

## Budgets

None.

## Decisions

Ordered by cost of changing later.

1. **Messages are a list of the store, not a property of a target.** A warning stays readable after its
   sender is out of range (targets are dropped after 20 minutes). Alternative: keep it in the target. Cost if
   wrong: a consumer joins the two by MMSI.
2. **24 hours and 100 messages.** As long as a distress beacon is kept; a passage watch can read what came
   in the night. Alternative: 20 minutes, as a target. Cost if wrong: two constants.
3. **Messages to other stations are kept too**, with their addressee: a VHF receiver hears them, and a
   safety text is for anyone near. Alternative: only broadcasts and those to the own MMSI. Cost if wrong: a
   consumer filters.
4. **The parts are kept as sent; no shape is built.** Which corners and lines make an area is the drawing's
   work (#288). Cost if wrong: none for what is stored.
5. **A message with the "multiple dimension types" flag off replaces every part**, since it says the aid has
   one kind only; with the flag on, only parts of its own kind are replaced, as the recommendation asks
   (Table 84, note 1). Alternative: never remove other kinds, and let them age out. Cost if wrong: a part of an
   area disappears until it is sent again.
6. **9 minutes for a part**, three intervals of 3 minutes, as for what does not move (SPEC-0066). Alternative:
   as long as the target. Cost if wrong: a part of an aid that reports less often disappears between messages.

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3 | `mapping::ais::tests::safety_texts_and_extents_are_told` | unit |
| 4 to 7 | `targets::tests::safety_messages_*` | unit |
| 8 to 14 | `targets::tests::extents_*`, `mapping::ais::tests::safety_texts_and_extents_are_told` | unit |
| 15 | `report::tests::safety_messages_and_parts_are_printed` | unit |

Decoding is covered by the `ais_decode` fuzz target, and the `receive` target feeds the store's reports.

## Out of scope

- Showing them in a head, and building a shape from the parts: #288.
- The safety messages of NMEA 2000 (PGN 129801 and 129802), which have no typed decoder yet: #197.

## Sources

ITU-R M.1371-6 as recorded in SPEC-0019 and SPEC-0061.
