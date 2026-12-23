# SPEC-0067: AIS types 1 to 27 as the 2026 revision has them

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0026

## User story

As a skipper, I want AIS messages to be read as the recommendation in force says, so that a new distress beacon, buoy or
ship type is understood and nothing is misread because its meaning changed.

## Coverage goal

ITU-R M.1371-6 (February 2026) replaced the revision that types 1 to 27 follow (SPEC-0019, 0023, 0058). Every table of these
types was compared with the decoder (#237). Each difference is a criterion here or in the list of what is not decoded.

## Acceptance criteria

1. **Types 4, 5, 11, 19 and 21:** position fixing device 9 is BeiDou, 12 an integrated PNT system, 13 inertial navigation and
   14 terrestrial radio navigation. 10 and 11 stay reserved.
2. **Types 1, 2, 3 and 18:** the transmit power bit gives `low_power`.
3. **Type 14.** The text of a beacon is its device (`SART`, `MOB`, `EPIRB`), then `ACTIVE`, `TEST`, `OFF` or (not for a SART) `CANCEL`, then
   nothing or a space and three characters without a space (the start of its identity). `beacon_state` gives the four
   states. Any other text gives none.
4. **Type 14 from an EPIRB:** a text of 15 or 23 hexadecimal digits is its Cospas-Sarsat identity, `epirb_hex_id`.
5. **Type 21:** the eight status bits are given as sent. A name extension that starts with `@@@` is the aid's label and not a part
   of its name. Any other extension continues a name of 20 characters, and follows a shorter one after a space, because it is
   then the aid's designator (`LB1`).
6. **Type 22:** the power bit is 0 for high power and 1 for low.
7. **Type 24 part B:** the position fixing device and the VDES capability are given when the message has their bits.
8. **Type 24 part B from an auxiliary craft** (`98` MMSI): the 30 size bits are the MMSI of the mother ship when they are the
   MMSI of a ship, unless the call sign is `A` and six digits that are not its last six. Otherwise they are the craft's own
   dimensions.
9. **Type 26:** the four spare bits before the communication state are not part of the data. They are taken off only when the data
   would otherwise end four bits after a whole byte.
10. **Ship types:** `ship_type_name` names the codes of Table 51. Reserved codes, 0, and 100 and above have no name.
11. **Given** the recordings, **then** the numbers of decoded and rejected messages do not change.
12. **Type 27:** the latency bit gives `current_position`: 0 now means that the position was less than 5 seconds old, where it
    meant a current GNSS position.
13. **Type 21:** the off-position flag is described for both kinds of aid: a floating aid is adrift, and a fixed aid suspects a
    GNSS anomaly.

## Compared, and not decoded

| Table | What | Why |
| --- | --- | --- |
| 46, 47, 57, 68, 81 | communication state | only for a station that chooses slots to transmit in |
| 46 | navigation status 9 and 10, now without a meaning | Decision 6 |
| 48 | when to send which status | a rule for the sender |
| 49 | request to send type 27 near a base station | only for a transmitting station |
| 50 | AIS version 3 is this revision | the number is given as sent |
| 50, 69, 77 | ship types 100 to 199, for regional use, and 200 to 255, reserved | read as 0, as before: nothing says which region |
| 67 | header of the differential corrections of type 17 | the data is given as sent; no user of corrections exists |
| 68 | the DSC flag is no longer for new equipment | given as sent |
| 50, 69 | IMO number or flag state number | the number is given as sent; its range tells |
| 71 | meaning of the status bits of an aid | defined by IALA, not in this text; given as sent |
| 73 | transmit and receive modes other than 0 are gone | given as sent; recordings have 1 |
| 73 | bandwidth and transition zone are "always" 0 | senders in the recordings set them; given as sent |
| 75 | reporting interval codes | given as sent; only for a station that is told to use them |

The remaining tables (52 to 56, 58 to 66, 70, 72, 74, 76, 78 to 80 and 82) agree with the decoder. The two spare bits after the
destination of types 25 and 26 (SPEC-0058, Decision 1) are confirmed by Tables 79 and 81.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **Criterion 6 corrects an error, and its test.** SPEC-0058 took the opposite meaning from a public description, and the test
   expected it. Table 73 says "0 = high (default), 1 = low". Nothing uses the field yet. Cost if wrong: one condition.
2. **Two readings of an auxiliary craft's size** (criterion 8). The new text no longer puts the mother ship there, but older
   devices do, and both are on the air. Read as dimensions, the MMSI of a ship has a bow at 95 m or more, so only a very large
   towed craft without the call sign of the rule is misread. Alternative: always the new reading, which shows an old lifeboat
   as hundreds of metres long. Recommendation: as written. Cost if wrong: one condition.
3. **Any three characters without a space are accepted after a beacon's text** (criterion 3). They are defined in another
   recommendation. Alternative: check them, and miss a real distress when a maker does it differently. `SART ACTIVE NOW`,
   which a test rejected, is therefore active. Cost if wrong: one condition.
4. **A space before the designator of a short name** (criterion 5). Alternative: a field of its own, but nothing in the message
   tells a designator from the end of a name. A test that expected `SHORTMORE` now expects `SHORT MORE`. Cost if wrong: one
   condition.
5. **Four spare bits are recognised by the length** (criterion 9). Alternative: always take four bits off, which loses data from a
   sender that leaves them out. Cost if wrong: four zero bits more or less at the end of the data.
6. **Navigation status 9 and 10 keep the names of their old meaning,** because ships in service still send them. Alternative:
   show them as reserved, and lose that. Cost if wrong: two names.
7. **Names of ship types are shortened**, and the categories X, Y, Z and OS are kept because the crew cannot look them up from
   a word. Alternative: the full text, too long for a list. Cost if wrong: words in one list.

## Tests

| Criterion | Test (path::name), in `nmea0183::ais::tests` | Kind |
| --- | --- | --- |
| 1 | `epfd_values` | unit |
| 2 | `class_a_every_field`, `class_b_every_field` | unit |
| 3 | `beacon_texts_of_the_latest_revision`, `beacon_state_needs_the_text_of_the_mmsi_s_kind_of_device` | unit |
| 4 | `epirb_identity` | unit |
| 5 | `aid_to_navigation_every_field`, `aid_to_navigation_label`, `aid_to_navigation_name_extension` | unit |
| 6 | `channel_management_type_22` | unit, real sentences |
| 7 | `class_b_static_part_b`, `class_b_static_fixing_device_and_vdes` | unit |
| 8 | `class_b_static_auxiliary_craft_with_its_own_dimensions`, `class_b_static_auxiliary_craft_names_its_mother_ship` | unit |
| 9 | `slot_binary_types_25_and_26`, `slot_binary_type_26_without_spare_bits_keeps_its_data` | unit |
| 10 | `ship_type_names` | unit |
| 11 | `tests/recordings.rs` | recorded data |
| 12 | the type 27 tests | unit |
| 13 | `aid_to_navigation_every_field` (the value; the meaning is in the documentation) | unit |

The fuzz target `ais_decode` covers the new branches.

## Out of scope

- Application data of the binary messages: #230.
- The same new device codes in NMEA 2000: its database does not name them (SPEC-0046, Decision 2).

## Sources

ITU-R M.1371-6 (02/2026), Annex 7 and section A1-2.1.5, a free download from itu.int. The names in criterion 10 are its Table 51,
shortened.
