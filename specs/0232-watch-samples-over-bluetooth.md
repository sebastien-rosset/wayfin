# SPEC-0232: A watch sends its wrist motion to the boat over Bluetooth

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0043, ADR-0003, ADR-0014, ADR-0023, ADR-0028
- **Issues:** #915
- **Builds on:** SPEC-0212 (wrist and rudder)

## User story

As a skipper, I want the crew's watches to report to the boat by themselves, so that nobody saves or
copies anything and no phone is needed offshore.

## What is sent

A Connect IQ app can only connect out over Bluetooth, and one write holds at most 20 bytes. Forum
measurements on other watches give about 240 bytes a second. The raw samples of both sensors at
100 Hz are about 1,200 bytes a second, so the watch sends averages: one record every 0.5 s, the
window SPEC-0212 already averages turning over.

A record is 18 bytes, little-endian: the watch's number (1 byte, from its unique identifier), the
UTC second (4), the tenth of a second (1), the mean acceleration on three axes in mg (3 × 2) and the
mean turning rate on three axes in 0.1 deg/s (3 × 2). That is 36 bytes a second for each watch.

The boat's computer is the Bluetooth peripheral: one service with one writable characteristic. The
engine adds each record to a file of the session, which `engine wrist` reads in place of an activity
file.

## Acceptance criteria

Not implemented: #915

1. **Given** the app is started and the boat is in range, **then** a record arrives at least every
   second, with no button pressed after the start and no activity saved.
2. **Given** the sensor samples of one window, **then** the record holds their mean in the units above,
   clamped to what two bytes hold.
3. **Given** the boat is out of range, **then** the watch keeps the newest 10 minutes of records, drops
   the oldest beyond that, and sends what it kept, oldest first, once it is back.
4. **Given** a write that fails, **then** its record is sent again; a record is dropped from the watch
   only when the boat has acknowledged it.
5. **Given** the app is open, **then** it says whether it is connected and how many records wait.
6. **Given** bytes that are not a record, **then** they are refused and nothing panics (fuzz target).
7. **Given** records of several watches, **then** each is kept under its watch's number, and a record
   received twice is kept once.
8. **Given** a session's file of records, **then** `engine wrist` compares it with the rudder as it does
   an activity file (SPEC-0212, criteria 3 to 9).
9. **Given** a record received from a watch, **then** nothing but the session's file changes: no value,
   alarm or autopilot command.

## To measure before this is merged

On a fēnix 8, with the boat's computer:

| What | Result |
| --- | --- |
| Writes a second that are acknowledged, one watch | not measured |
| The same with three watches | not measured |
| Range, computer below deck, wrist at the helm and at the bow | not measured |
| Battery used in one hour of sending | not measured |

## Budgets

None in `goals/budgets.toml` applies.

## Out of scope

- Raw 100 Hz samples while sailing. They stay in the activity file, if the crew saves one.
- Showing crew activity, or a result in `engine-api`: as in SPEC-0212, these follow from what the
  sessions show.
- Keeping anyone else in range from writing false records. A record changes nothing but the file
  (criterion 9).
