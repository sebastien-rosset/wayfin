# SPEC-0170: Magnetic bearings in the active course and to the autopilot

- **Charter job:** Navigate
- **Owner:** maintainer
- **Issue:** #546
- **Decision records:** ADR-0013 (rule 2), ADR-0014
- **Builds on:** SPEC-0143 (active course), SPEC-0147 (switching the output on), SPEC-0148 (variation),
  SPEC-0150 and SPEC-0152 (NMEA 2000)

## User story

As a skipper whose autopilot steers by a magnetic compass, I want the course sent to it with magnetic
bearings, so that it holds the leg instead of being off by the variation.

## What autopilots expect

Not one thing. The bearing carries its reference (`T` or `M` in NMEA 0183, a reference field in NMEA 2000),
but not every device converts, so what a boat needs depends on its pilot, its heading sensor and any
gateway between.

- Most boats have a magnetic heading sensor. TimeZero's guide says to send APB magnetic for one and true
  for a satellite compass or gyrocompass, and ships with magnetic as the APB default.
- Yacht Devices' NMEA 0183 gateway manual says that some equipment needs magnetic bearings and ignores
  navigation data with true ones. By default it sends PGN 129284 twice, once with each. It says Raymarine
  pilots need the magnetic one and a variation.
- RMB's bearing is true by definition. A pilot that reads only RMB converts it itself and needs a variation
  from its own network.
- No pilot wants a compass heading from the plotter in these sentences. APB's "heading to steer" is the
  bearing to the destination; the pilot corrects for current with the cross-track error, and for deviation
  with its own compass.

This rests on software and gateway documentation and forum reports, not on pilot makers' specifications or
a test on a pilot (#541).

## Behaviour

**The variation** is the selected `navigation.magneticVariation` (SPEC-0148), at the boat. A magnetic
bearing is the true one less the variation (east positive), in `[0, 360)`.

**The active course** carries, beside the true bearing and track, the magnetic ones and the variation used.
With no fresh variation the three are absent.

**The reference of a connection.** A connection document with `course_output` also takes
`course_bearings`, `"magnetic"` (the default) or `"true"`. It applies to the fields that can say only one
reference:

| Output | Bearings sent |
| --- | --- |
| APB (three bearings) | the connection's reference |
| PGN 129284 (reference field and two bearings) | the connection's reference |
| BOD, BWC, BWR (a true and a magnetic field) | both, whatever the setting; magnetic empty without a variation |
| RMB | true, as the sentence is defined |
| XTE, WPL, PGN 129283, PGN 129285 | no bearing |

**No variation.** With `magnetic` and no fresh variation, APB and PGN 129284 are not sent, and the
"output stopped" caution is raised as for any output that stops. They are never sent true instead. The
other outputs go on. They resume by themselves when a variation is back.

The variation itself is not sent (HDG, RMC, PGN 127258).

## Acceptance criteria

1. **Given** an active course and a fresh variation, **then** the course has the magnetic bearing and track,
   each the true one less the variation in `[0, 360)`, for east and west variation and across north.
2. **Given** no fresh variation, **then** the magnetic values and the variation are absent and the true ones
   stay.
3. **Given** no `course_bearings`, **then** the three bearings of APB are magnetic, marked `M`, and
   PGN 129284 carries magnetic bearings with the reference "magnetic".
4. **Given** `course_bearings = "true"`, **then** both carry true bearings, marked so, with or without a
   variation.
5. **Given** a variation, **then** BOD, BWC and BWR carry the true and the magnetic bearing under either
   setting; **given** none, the magnetic field is empty and they are still sent.
6. **Given** any setting, **then** RMB's bearing is true.
7. **Given** `magnetic` and no variation, **then** neither APB nor PGN 129284 is sent, the caution is raised
   and the other chosen outputs go on; **given** the variation returns, they are sent and the caution ends.
8. **Given** `course_bearings` changed in the document, **then** the next sentences follow it without a
   restart.
9. **Given** `course_bearings` with another value, or on a document without `course_output`, **then** the
   document is refused with a message naming the field.
10. **Given** magnetic sentences and messages written, **then** the project's decoders read back the same
    angles and references.

## Design

No UI. `engine-api` gains the three values in the course. `engine` computes them where it puts the course
together. `ingest::n2k::course` takes the reference with the angles. The connection document and
`docs/connection.schema.json` gain the field.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module | Kind |
| --- | --- | --- |
| 1, 2 | `navcore::active_course::tests::magnetic`, `engine::inputs::tests::course_magnetic` | unit, property |
| 3 to 7 | `engine::inputs::course_output::tests` and `tests::gateway` | unit |
| 8 | `engine::inputs::connections_tests` | unit |
| 9 | `engine::inputs::documents::tests` | unit |
| 10 | `crates/ingest/tests/encode_roundtrip.rs`, `n2k::course::tests` | unit, property |

## Out of scope

- A true or magnetic display setting: #545.
- A test with a real pilot and gateway: #541.
- Compass deviation: #15.
- Sending the variation to the boat's networks, for a pilot that converts true bearings and has no variation
  of its own. `course_bearings = "magnetic"` does not help its RMB.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Magnetic is the default.** Alternative: true, which needs no variation and is what is sent today.
   Trade-off: most small boats steer by a magnetic compass, and a pilot that reads a true bearing as
   magnetic is off by the variation (over 10° in much of the world); a boat with a gyrocompass whose pilot
   ignores the reference has the same error the other way and must set `"true"`. Recommendation: magnetic.
   Cost if wrong: one default.
2. **Stop, rather than fall back to true, with no variation.** Alternative: send true, marked `T`.
   Trade-off: a pilot that ignores the mark would turn by the variation without warning. With the built-in
   model this is rare: before the first position and date, before 2015, or near a magnetic pole.
   Recommendation: stop. Cost if wrong: one branch.
3. **One PGN 129284 in the chosen reference, not two.** Alternative: send both, as Yacht Devices' gateway
   does by default. Trade-off: two messages need no setting for NMEA 2000, but a device that reads both
   would see the bearing jump between them every second, and it doubles the bus load of a fast packet.
   Recommendation: one. Cost if wrong: a third value of the setting.
4. **Per connection, not a setting of the engine.** It belongs to the pilot on that wire, as `course_output`
   does (SPEC-0147). A later display setting (#545) is separate, so a skipper can read true and steer
   magnetic.

## Sources

[TimeZero autopilot troubleshooting](https://userguide.mytimezero.com/tz-professional/Autopilot_Troubleshooting.htm),
[Yacht Devices YDNG-03 manual](https://www.yachtd.com/downloads/ydng03.pdf) (sections VI.9 and on
autopilot control), [a Raymarine report](https://www.meltemus.com/index.php/en/forum/qtvlm-application/646-qtvlm-and-raymarine-autopilot).
Read 2026-12-27.
