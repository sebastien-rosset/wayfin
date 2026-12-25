# SPEC-0128: NMEA 2000: typed messages written from the database, starting with propulsion and equipment

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0027 (field tables), SPEC-0083 (lookup names)

## User story

As the crew of a boat with thrusters, electric drives, a watermaker or air conditioning on NMEA 2000, I want
what they message as plain named values in SI units, so that a panel can show them.

## Behaviour

`tools/gen_n2k_messages.py` writes a struct for each definition that `data/nmea2000/messages.json` chooses, one
field for each field of the database. `typed` returns it as `Typed::Message` for every number without a
hand-written decoder.

This group: 128002 and 128003 (electric drive and storage, rapid update), 128006 to 128008 (thrusters), 128780
(linear actuator), 130315 (set pressure), 130329 (HVAC), 130560 (payload mass), 130567 (watermaker).

Messages are values read from the bus: nothing is switched and nothing raises an alarm.

## Acceptance criteria

1. Each chosen definition gives its own message, with its fields in SI units.
2. **Absent stays absent.** A field that is unknown, out of range or reserved, or missing from a short payload,
   is `None`. A lookup of all ones that the database does not name is `None`.
3. Off/on and no/yes lookups are booleans; any other lookup is its number, and its name when the database
   lists it.
4. `--check` fails when a generated file is not what the generator writes.
5. The `n2k_messages` fuzz target covers every message: no payload panics.

## Decisions

Ordered by cost of changing later.

1. **The structs are generated, not written by hand.** Issue #81 has some 400 definitions left; a generated
   struct cannot mistype a field and follows a database upgrade. The hand-written types of earlier specs keep
   their enums and range limits. Cost: generated code is checked in, and a message that needs a limit or an enum
   has to be moved to a hand-written decoder.
2. **Values are as the database reads them.** No range limit beyond the database's special values is applied,
   so a sender's ratio above 100 % is shown as sent. A hand-written decoder would add the limit where a
   display needs it.
3. **A lookup is a number and its name**, not a Rust enum. Cost if wrong: an API break in types with no users.
4. **A definition that only carries a field of unnamed data has no message**, and neither does one that names no
   manufacturer on a number each manufacturer lays out for itself: any sender's message would match it.

## Changes to existing tests

The tests that say a neighbouring number is not typed now say that no hand-written decoder reads it
(`hand_written`), since a message is typed too. The count of typed messages in `n2k_recordings.rs` rises.

## Out of scope

Putting these values in the store, showing them, and commanding any device.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
