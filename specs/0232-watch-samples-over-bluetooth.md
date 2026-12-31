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

A Connect IQ app can only connect out over Bluetooth, and one write holds at most 20 bytes. Measured
on a fēnix 8 with a Mac: about 2 writes a second when the watch waits for an answer to each, and
about 35 when it does not. So the watch writes without a response, and the boat confirms what it has
in a notification. The raw samples of both sensors at 100 Hz are about 1,200 bytes a second, more
than that carries, so the watch sends averages: one record every 0.5 s, the window SPEC-0212 already
averages turning over.

A record is 20 bytes, little-endian: the watch's number (1 byte, from its unique identifier), the
record's sequence number (2), the UTC second (4), the tenth of a second (1, with the top bit set when the watch keeps no older record, and the helm mark of SPEC-0236 in bits 4 and 5), the mean acceleration on
three axes in mg (3 × 2) and the mean turning rate on three axes in 0.1 deg/s (3 × 2). That is 40
bytes a second for each watch.

A confirmation is 3 bytes: the watch's number (1) and the sequence number of the newest record the
boat has received with none missing before it (2). Every watch connected sees it and ignores the
others' numbers.

A record with the top bit set tells the boat that nothing before it is still to come: the watch has
dropped older records, or was restarted, or the boat was. Without it a gap that can never be filled
would stop the confirmations for good. The boat confirms nothing for a watch until it has had one.

The boat's computer is the Bluetooth peripheral: one service with two characteristics.

| | UUID |
| --- | --- |
| Service | `0bbcbb14-90f9-4097-b989-4d7742c36cbf` |
| Characteristic the watch writes a record to, without a response | `2fd5e58f-c6f7-4a67-add1-79d215a51150` |
| Characteristic the boat notifies a confirmation on | `d63fc13a-dabc-46e4-aa10-b972562ec43a` |

The engine adds each record to a file of the session, which `engine wrist` reads in place of an
activity file.

## The boat's computer

macOS comes first, then Linux and Windows. The record, the service and everything done with a record
are the same on each; only the code that makes the computer a peripheral differs, and it stays out of
the core crates (ADR-0014).

## Acceptance criteria

Not implemented: #915, criteria 1 and 10
Not implemented: #914, criteria 8

1. **Given** the app is started and the boat is in range, **then** a record arrives at least every
   second, with no button pressed after the start and no activity saved.
2. **Given** the sensor samples of one window, **then** the record holds their mean in the units above,
   clamped to what two bytes hold.
3. **Given** the boat is out of range, **then** the watch keeps the newest 10 minutes of records, drops
   the oldest beyond that, and sends what it kept, oldest first, once it is back.
4. **Given** a record the boat has not confirmed, **then** the watch sends it again; a record is
   dropped from the watch only when the boat has confirmed it.
5. **Given** the app is open, **then** it says whether it is connected, how many records wait, and
   which build of the app it is, so that an old one is seen at once.
6. **Given** bytes that are not a record, **then** they are refused and nothing panics (fuzz target).
7. **Given** records of several watches, **then** each is kept under its watch's number, and a record
   received twice is kept once.
8. **Given** a session's file of records, **then** `engine wrist` compares it with the rudder as it does
   an activity file (SPEC-0212, criteria 3 to 9).
9. **Given** a record received from a watch, **then** nothing but the session's file changes: no value,
   alarm or autopilot command.
10. **Given** the engine on a Mac, **then** a watch running the app finds it and connects, with nothing
    paired or set up on the Mac beforehand but the permission to use Bluetooth.
11. **Given** a computer whose system is not yet supported, **when** the watches are asked for, **then**
    the engine says why it cannot and everything else runs.

## Measured

On a fēnix 8, with a Mac as the boat's computer, ashore. What needs the boat or a crew is #1032.

| What | Result |
| --- | --- |
| Writes a second with a response, one watch | 2 (2026-12-30) |
| Writes a second without a response, one watch | 21 to 40, about 35 on average; none lost in range, 9 lost when the wearer walked out of range and back (2026-12-30) |
| Writes a second without a response, three watches | not measured |
| Confirmations reach the watch as notifications | yes, 71 in one run (2026-12-30) |
| Range, computer below deck, wrist at the helm and at the bow | on land only: went silent about 15 m from the Mac with a wall between, resumed on return (2026-12-30) |
| The app and the Mac, out of range and back | 90 records waited, all confirmed on return; 1298 records in 11 minutes, none missing from the file (2026-12-30) |
| Battery used in one hour of sending | not measured |

## Budgets

None in `goals/budgets.toml` applies.

## Out of scope

- Range, battery and three watches aboard: #1032.
- Windows computers, and trying a Linux computer with a watch: #1021.
- Raw 100 Hz samples while sailing. They stay in the activity file, if the crew saves one.
- Showing crew activity, or a result in `engine-api`: as in SPEC-0212, these follow from what the
  sessions show.
- Keeping anyone else in range from writing false records. A record changes nothing but the file
  (criterion 9).
