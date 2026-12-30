# SPEC-0215: NMEA 0183: SeaTalk datagrams (STALK, PSMDST)

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0026
- **Issue:** #468
- **Builds on:** SPEC-0031 (sentences to the store), SPEC-0125

## User story

As a skipper with older Raymarine instruments behind a converter, I want their depth, wind, speed and
heading read, so that I do not need a second converter.

## Behaviour

A converter sends each SeaTalk datagram as `$STALK,cc,an,dd,...` or `$PSMDST,cc,an,dd,...`: the command,
a byte whose lower half says how many data bytes follow the first, then the data, each byte as one or two
hexadecimal digits; a value whose data byte is left empty is not there. Both addresses are read alike, and their values are those of one source,
`nmea0183:<connection>:STALK`, ranked after every native sentence for the same path.

| Command | Says | Read as |
| --- | --- | --- |
| `00` | depth below the transducer, tenths of feet | depth; "no valid data" when the transducer is defective |
| `10` | apparent wind angle, half degrees to starboard | wind angle, -180° to 180° |
| `11` | apparent wind speed, knots and tenths | wind speed; nothing when flagged as metres per second |
| `20` | speed through water, tenths of knots | speed |
| `21` | trip, hundredths of miles | trip log |
| `22` | total, tenths of miles | log |
| `25` | total and trip | log and trip log |
| `26` | speed through water, hundredths of knots | speed, when flagged valid |
| `27` | water temperature, (tenths of °C) + 100 | temperature |
| `52` | speed over ground, tenths of knots | speed |
| `53` | magnetic course over ground | course |
| `84` | heading and rudder of an autopilot | magnetic heading, rudder angle |
| `9C` | heading and rudder | magnetic heading, rudder angle |
| `99` | variation in whole degrees, positive west | variation, positive east |

A known command with another count of data bytes, or bytes that are not hexadecimal, is an invalid
sentence. Every other command is reported as not decoded.

**Not read**, each with why: `50` and `51` (latitude and longitude come in two datagrams, and a position
made of two times is not one); `54` and `56` (time and date likewise); `57` (satellite count and dilution
with no unit or mode to judge them by); `58` (no layout in the reference read); `23` (second water
temperature, no layout in the reference read); `82` and `85` (the waypoint and course of another device,
which SPEC-0069 would have to take); the autopilot mode and target of `84` (#316 and after: autopilot);
keystrokes, lamp levels and alarms of the bus, which carry no boat data.

## Acceptance criteria

1. **Given** a `STALK` or `PSMDST` of a command of the table, **then** its values are read with the units and
   signs of the table.
2. **Given** a defective transducer in `00`, **then** depth is "no valid data"; **given** the metres per
   second flag in `11` or a clear valid flag in `26`, **then** that value says nothing.
3. **Given** each value, **then** it fills its path of the store, after native sentences.
4. **Given** a command not in the table, **then** it is reported as not decoded; **given** a wrong count or a
   byte that is not hexadecimal, **then** an invalid sentence.
5. **Given** any input, **then** nothing panics (fuzz target `nmea0183_parse`).

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 2, 4 | `ingest::nmea0183::parse::tests::seatalk` | table |
| 3 | `ingest::mapping::tests` | table |
| 5 | `crates/ingest/fuzz` (`nmea0183_parse`), `parse::tests::seatalk` | fuzz, generated |

## Out of scope

- The commands listed as not read. Autopilot state: with the autopilot work.
- Writing SeaTalk.

## Decisions

Ordered by cost of changing later. Merging accepts them.

1. **One source for both wrappers**, `STALK`: they are one bus. Cost if wrong: a rename.
2. **After every native sentence.** A converter that also sends the standard sentence is preferred. Alternative:
   above the older sentences. Cost if wrong: which of two equal values is taken.
3. **The metres per second flag of `11` gives nothing**: the reference says it sets the display unit and also
   names the flag "Meter/Second", so the unit of the number is in doubt. Alternative: read it as knots.
4. **Layouts are those of Signal K's `nmea0183-signalk`** (Apache-2.0), which cites Thomas Knauf's SeaTalk
   reference. No capture from a device was checked.

## Sources

Signal K `nmea0183-signalk` 3.23.0, `hooks/seatalk/` (read 2026-12-30), which follows Thomas Knauf, "SeaTalk
Technical Reference". Facts only; no code copied.
