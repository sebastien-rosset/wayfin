# SPEC-0178: NMEA 2000: manufacturer messages in the recordings

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026 (decisions 3 and 5)

## User story

As someone whose instruments send their own messages, I want the project to read those whose meaning it
can stand behind, so that my software gets named values instead of bytes.

## Coverage goal

Issue #490 lists the manufacturer messages that the recordings in `third-party-data/nmea2000/` hold
with no definition. This spec adds those with a source we may use. The others are recorded on the issue,
each with the reason.

## Acceptance criteria

Each definition is in `data/nmea2000/supplement.json` (SPEC-0057). Bytes are counted from 0.

1. **65311, Raymarine (1851): magnetic variation.** Bytes 3 and 4 are the variation, signed, 0.0001 rad a
   count, east positive; 0x7FFF, 0x7FFE and 0x7FFD are not available, out of range and reserved.
2. **65384, Raymarine: keep-alive.** The six bytes after the maker are zero and carry no value.
3. **65305, Simrad (1857), report 0x1D: pilot mode change.** Byte 2 is the device model and byte 4 a value
   whose meaning is not known (the recordings hold 0x81, and once 0x01; the reference also has 0x80).
4. **126720, Raymarine, proprietary id 0xF0, command 0x81, SeaTalk datagram 0x9C: heading and rudder.** Byte 5
   is the datagram's `U1`: the two low bits of `U` are the heading quadrant (90° each), its third bit is one
   degree and its fourth is one degree and says the ship turns right. The six low bits of byte 6 are the
   heading in steps of 2°. Byte 7 is the rudder position in degrees, signed, positive to starboard. The
   compass heading is the sum of the four heading parts.
5. **130851, Simrad, command type 2, event 26: change course reply.** The fields of canboat's reply of command
   type 10 with the same event.
6. Each definition that carries a value has a typed message (SPEC-0137).
7. Fields with known names use canboat's tables of names (SPEC-0057, criterion 3).

## Sources

| Message | Kind | Source |
| --- | --- | --- |
| 65311 | capture | <https://github.com/SignalK/signalk-server/blob/57e9dc5058a5/samples/aava-n2k.data> and <https://github.com/OpenSkipper/SampleLogs/blob/60a7eb103d10/>, recordings in `third-party-data/nmea2000/`: in the Signal K sample (+0.1414 rad) and the OpenSkipper one (-0.1740 rad), bytes 3 and 4 equal the variation that the same device sends in PGN 127250. The not-available codes are assumed to follow 127250: no recording holds one |
| 65384 | public reference | <https://github.com/SignalK/signalk-autopilot/blob/master/src/raymarinen2k.ts> (Apache-2.0), which names these bytes a keep-alive |
| 65305 | public reference | <https://github.com/johansolve/signalk-navico-autopilot-bridge/blob/main/PROTOCOL-REFERENCE.md> (MIT), which marks it as inferred, not captured from the maker's pilot |
| 126720 | public reference | Thomas Knauf, SeaTalk Technical Reference, datagram 9C, <https://www.plaisance-pratique.com/IMG/pdf/Thomas_Knauf_SeaTalk_Technical_Reference.pdf> |
| 130851 | capture | <https://github.com/canboat/canboat/blob/c94a019a4e03/samples/maneuvers.raw> (Apache-2.0): the same length, maker, event and field positions as canboat's reply of command type 10, with a direction of 2 or 3 and an angle of 1° |

## Tests

| Criterion | Test (`crates/ingest/tests/n2k_maker_messages.rs`) | Kind |
| --- | --- | --- |
| 1 | `raymarine_magnetic_variation_is_read_in_radians` | unit |
| 2, 3 | `raymarine_keep_alive_and_simrad_mode_change_are_named` | unit |
| 4 | `seatalk_heading_and_rudder_are_read` | unit |
| 5 | `simrad_change_course_reply_of_command_type_2_is_read` | unit |
| 6 | `each_has_a_typed_message_when_it_carries_a_value` | unit |
| 7 | `tools/tests/test_gen_pgn_supplement.py::LookupTests` | unit |

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- The messages of #490 with no source: recorded on the issue.
- Taking these values into the data store. None of them feeds a path today, and 127250 already carries
  the variation and 127245 the rudder.
