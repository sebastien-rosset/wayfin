# SPEC-0058: The remaining AIS messages

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0026

## User story

As the engine listening to an AIS receiver, I want every message type the recommendation had before
its latest revision to decode, so that acknowledgements, interrogations, base station commands and
beacon texts are read and none is silently only a header.

## Coverage goal

Finishes #147 for types 1 to 27 (SPEC-0019 and SPEC-0023 have the others). Type 28 (SPEC-0061) and
the application payloads of the binary messages (#230) are not part of it.

## Acceptance criteria

Lengths are the shortest accepted; a shorter message is `TooShort`. Values are as sent unless a unit
is given.

1. **Types 7 and 13** (70 bits): `Acknowledge` lists each station and sequence number, up to four,
   for the places the message holds in full. A place with MMSI 0 is left out.
2. **Type 15** (88 bits): `Interrogation` lists up to three requests: two of the first station, one of a
   second. A request for message type 0 is left out.
3. **Type 16** (96 bits): `AssignmentCommand` lists one or two stations with slot offset and increment.
4. **Type 20** (70 bits): `LinkManagement` lists up to four reservations (offset, slots, time-out,
   increment). A block of 0 slots is left out.
5. **Type 22** (145 bits): `ChannelManagement` gives both channels, the transmit mode, the power, both
   bandwidth flags, the transition zone, and either two station MMSIs (addressed flag set) or an area.
   SPEC-0071, criterion 6, corrects the meaning of the power bit.
6. **Type 23** (154 bits): `GroupAssignment` gives the area, station type, ship type, transmit mode,
   interval code and quiet time.
7. An area is two corners in tenths of a minute. It is `None` when a corner is not a position.
8. **Types 25 and 26** (40 and 60 bits): `SlotBinary` gives the destination when addressed, the area
   code and function when structured, the data bits, and for type 26 the last 20 bits as the
   communication state. An addressed message has two spare bits after the destination. A message too
   short for the fields its flags announce is `TooShort`. SPEC-0071, criterion 9, takes the four spare
   bits before the communication state out of the data.
9. **Beacon texts.** `SafetyBroadcast::beacon_state()` is `Active` or `Test` when the text is exactly
   the one for the MMSI's kind of device: `SART`, `MOB` or `EPIRB`, then `ACTIVE` or `TEST`. It replaces
   `sart_state()` of SPEC-0023 criterion 10. SPEC-0071, criteria 3 and 4, adds the texts of the 2026 revision.
10. **Types 0 and 29 to 63** are `Other { header }`. (Type 28 was too, until SPEC-0061.)
11. **Recordings.** Over the recordings of `third-party-data/gpsd`, which now include gpsd's AIS
    sample, every type from 1 to 27 except 11 occurs and none is `Other`. No recording has a type 11.

## Decisions

1. **Spare bits of types 25 and 26.** The public sources differ: the US Coast Guard pages, citing
   ITU-R M.1371-5, and gpsd put two spare bits after the destination; pyais and libais read the next
   field at once. This follows the first. Cost if wrong: the application identifier and data of an
   addressed message are shifted by two bits. (ITU-R M.1371-6 confirms the two bits, SPEC-0071.)
2. **Unused places are left out**, as criteria 1 to 4 say, so a list holds only real entries.
3. **`beacon_state` only reports.** Nothing raises an alarm from it (SPEC-0023).
4. **Changed existing tests.** The list of `Other` types and the length example that used type 7
   change with criterion 10; the test of `sart_state` is renamed and now covers MOB and EPIRB.

## Design

No UI. `nmea0183::ais` gains a variant of `AisMessage` for each layout.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ais::tests::acknowledgements_types_7_and_13` | unit |
| 2 | `ais::tests::interrogation_type_15` | unit |
| 3 | `ais::tests::assignment_type_16` | unit |
| 4 | `ais::tests::link_management_type_20` | unit |
| 5, 7 | `ais::tests::channel_management_type_22` | unit |
| 6 | `ais::tests::group_assignment_type_23` | unit |
| 8 | `ais::tests::slot_binary_types_25_and_26`, `remaining_types_too_short` | unit |
| 9 | `ais::tests::beacon_state_needs_the_text_of_the_mmsi_s_kind_of_device` | unit |
| 10 | `ais::tests::other_types_are_only_headers` | unit |
| 11 | `tests/recordings.rs::every_message_type_of_the_recommendation_is_decoded` | integration |

## Out of scope

- Application payloads of types 6, 8, 25 and 26: #230.
- Type 28: SPEC-0061.

## Sources

Public references only (ADR-0026). Real sentences in the tests are from gpsd's `test/sample.aivdm`
(BSD-2-Clause, committed).

- gpsd's AIVDM reference: layouts of types 7, 13, 15, 16, 20, 22, 23, 25 and 26.
- pyais and libais (public decoders), read to compare the layouts.
- US Coast Guard navigation center pages on types 25 and 26.
- ITU-R M.1371-5, free download from itu.int: the type 14 texts of AIS-SART, MOB and EPIRB devices.
