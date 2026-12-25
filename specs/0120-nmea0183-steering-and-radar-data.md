# SPEC-0120: NMEA 0183: heading to steer, speed parallel to wind, radar data (HSC, VPW, RSD)

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper with an autopilot, a racing instrument system and a radar, I want their heading command, speed
parallel to the wind and radar cursor and markers read, so that the application can later show them.

## Coverage goal

Part of #80.

## Acceptance criteria

1. **Given** an HSC of four fields, **then** the true and magnetic heading to steer are read, each with its
   `T` or `M`. Another letter is `InvalidUnit`.
2. **Given** a VPW of four fields, **then** the speed is in metres per second, negative downwind, from whichever
   of the knots (`N`) and metres per second (`M`) fields is filled. Two that disagree by more than their printed
   precision are `InconsistentSpeed`.
3. **Given** an RSD of thirteen fields, **then** for each of two origins the range, bearing, variable range
   marker and bearing line, then the cursor range and bearing, the range scale, and the display orientation
   (`C` course up, `H` head up, `N` north up) are read. Distances are in metres, converted from the unit letter
   (`K`, `N`, `S`), and absent without it; another letter is `InvalidUnit`.
4. **Given** a negative RSD distance or a bearing outside 0 to 360, **then** `OutOfRange`.
5. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all three.

## Decisions

1. **HSC is the heading steering command.** One reference gives the same name to water temperature sensors; a
   sentence without `T` and `M` there is rejected. Nothing steers from it.

## Design

No UI. `nmea0183::parse` gains `Hsc`, `Vpw`, `Rsd`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::steering::`) | Kind |
| --- | --- | --- |
| 1 | `hsc_reads_both_headings` | unit |
| 2 | `vpw_is_signed_metres_per_second`, `vpw_has_no_negative_zero` | unit |
| 3, 4 | `rsd_reads_markers_and_cursor`, `rsd_converts_kilometres_and_statute_miles` | unit |
| 5 | the existing table tests over `SUPPORTED` | unit |

## Out of scope

- Storing or showing the radar data: #445.
- Storing or showing HSC and VPW, and steering from HSC: #460.

## Sources

Public references only (ADR-0026). No GPL code was read.

- gpsd's NMEA reference (`NMEA.adoc`, BSD-2-Clause): HSC, VPW, RSD.
- go-nmea 1.11.0 (MIT): `hsc.go`, `vpw.go`, `rsd.go`. pynmea2 1.19.0 (MIT): HSC, VPW.
