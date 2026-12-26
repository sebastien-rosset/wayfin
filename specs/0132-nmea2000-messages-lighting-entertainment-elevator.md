# SPEC-0132: NMEA 2000 messages: lighting, entertainment and elevator

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As the crew of a boat with these systems on NMEA 2000, I want what they message readable, so that nothing on the bus is opaque.

## Behaviour

26 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 128538 | Elevator Car Status |
| 128768 | Elevator Motor Control |
| 128769 | Elevator Deck Push Button |
| 130330 | Lighting System Settings |
| 130561 | Lighting Zone |
| 130562 | Lighting Scene |
| 130563 | Lighting Device |
| 130564 | Lighting Device Enumeration |
| 130565 | Lighting Color Sequence |
| 130566 | Lighting Program |
| 130568 | Entertainment - Diagnostic Status |
| 130569 | Current Status and File |
| 130570 | Library Data File |
| 130571 | Library Data Group |
| 130572 | Library Data Search |
| 130573 | Supported Source Data |
| 130574 | Supported Zone Data |
| 130575 | Entertainment - Parental Control Status |
| 130579 | System Configuration |
| 130580 | System Configuration (deprecated) |
| 130581 | Zone Configuration (deprecated) |
| 130582 | Zone Volume |
| 130583 | Available Audio EQ presets |
| 130584 | Available Bluetooth addresses |
| 130585 | Bluetooth source status |
| 130586 | Zone Configuration |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **Comfort equipment gets messages like the rest.** No charter job depends on them; they cost generated code only.

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard or manufacturer's confidential document was read.
