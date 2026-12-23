# SPEC-0089: NMEA 0183 DSE: the data of the other expansion sets

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026

## User story

As a skipper who hears a distress call, I want what the caller's radio adds about the fix, the speed and the
persons on board to be read, not shown as a string of digits.

## Coverage goal

Every expansion data set of ITU-R M.821-1, Table 1 (#284). Code 00, the enhanced position, is SPEC-0034.

| Code | Data | Read |
| --- | --- | --- |
| 01 | source of the position, its HDOP and its datum: 6 digits | yes |
| 02 | speed: 4 digits, tenths of a knot | yes |
| 06 | persons on board: 4 digits | yes |
| 03 | course | no, see Decision 2 |
| 04 | station identification | no: the data is text, and it is already given as sent. Whether a radio sends the characters or the recommendation's two-digit symbols for them is not known |
| 05 | enhanced geographic area | no: it is only sent in a call to the ships in an area, and the recommendation describes its digits in two ways that do not agree |

## Acceptance criteria

1. **Given** a set with code 01 and six digits, **then** `DataSet::value()` is the source (00 "position data
   invalid" to 08 "other", any other number kept), the HDOP (two digits, units and tenths) and the datum (00
   WGS 84, 01 WGS 72, 02 other, any other number kept). An HDOP of 00 is absent; 99 is "9.9 or more".
2. **Given** code 02 and four digits, **then** it is the speed over ground in metres per second.
3. **Given** code 06 and four digits, **then** it is the number of persons on board.
4. **Given** any other code, no data, or data that is not exactly that many digits (as a request or "no data"
   would be), **then** `value()` is `None`; the data stays as sent in every case.
5. No data set panics (property test and the `nmea0183_message` fuzz target).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The NMEA field holds the digits of the radio's symbols.** No NMEA layout or capture of codes 01 to 06 is
   public. Code 00 is sent that way (SPEC-0034), and these follow the same rule from ITU-R M.821-1. Alternative:
   read nothing until a capture exists. Recommendation: read them; only data of exactly the right length is
   read, and the digits stay available. Cost if wrong: a wrong speed, HDOP or head count beside a call.
2. **The course is not read.** M.821-1 says the four digits are hundreds, tens, units and tenths of degrees,
   and its own example sends 298 degrees as `0298`, which by that rule is 29.8. Alternative: follow the rule.
   Recommendation: do not guess the course of a vessel in distress. Cost if wrong: the crew reads the digits.

## Design

No UI. `ingest::nmea0183::dsc::expansion`.

## Budgets

None.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `ingest::nmea0183::dsc::expansion::tests` | unit, property |
| 5 | `nmea0183_message` fuzz target | fuzz |

## Out of scope

- Showing a call or raising an alarm: #287.

## Sources

ITU-R M.821-1 (02/97), Annex 1, sections 2.1.2 and 3 and Tables 4 and 5, free from the ITU.
