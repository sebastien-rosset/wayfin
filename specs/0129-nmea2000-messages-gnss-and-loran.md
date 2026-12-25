# SPEC-0129: NMEA 2000 messages: GNSS status, almanacs and Loran

- **Charter job:** Navigate
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As a navigator, I want to see what my satellite receiver says about its own fix, corrections and almanac, so that I know when not to trust a position.

## Behaviour

14 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 129045 | User Datum |
| 129538 | GNSS Control Status |
| 129541 | GPS Almanac Data |
| 129542 | GNSS Pseudorange Noise Statistics |
| 129545 | GNSS RAIM Output |
| 129546 | GNSS RAIM Settings |
| 129547 | GNSS Pseudorange Error Statistics |
| 129549 | DGNSS Corrections |
| 129550 | GNSS Differential Correction Receiver Interface |
| 129551 | GNSS Differential Correction Receiver Signal |
| 129556 | GLONASS Almanac Data |
| 130052 | Loran-C TD Data |
| 130053 | Loran-C Range Data |
| 130054 | Loran-C Signal Data |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

None beyond SPEC-0128.

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard or manufacturer's confidential document was read.
