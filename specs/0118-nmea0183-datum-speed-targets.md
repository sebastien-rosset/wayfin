# SPEC-0118: NMEA 0183: datum, ground and water speed, radar targets (DTM, VBW, TTM, TLL, TLB)

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper with a radar, a dual-axis log and a GNSS receiver, I want what they send about the datum of
their positions, my speed in both directions and the targets the radar tracks to be read, so that the
application can show it and warn about it.

## Coverage goal

Part of #80. These five sentences were on neither its list nor in any spec. The store and the screens are
separate work (Out of scope).

## Acceptance criteria

1. **Given** a DTM of eight fields, **then** the local datum code, its subdivision, the latitude and
   longitude offsets (given in minutes of arc, read as signed angles, north and east positive), the
   altitude offset in metres and the reference datum code are read, each absent when empty.
2. **Given** a DTM of two fields (`W84,C`, as a Saab R4 sends), **then** the local datum and subdivision
   are read and everything else is absent. Any other number of fields is `FieldCount`.
3. **Given** a DTM offset that is negative, above the limit (90 degrees of latitude, 180 of longitude) or
   without its `N`/`S` or `E`/`W` letter, **then** the sentence is rejected.
4. **Given** a VBW of six or ten fields, **then** the speeds along and across the hull, through the water
   and over the ground, and with ten fields the two across the stern, are read in metres per second,
   ahead and starboard positive.
5. **Given** a VBW speed whose status is not `A`, **then** it is absent. A status other than `A`, `V` or
   empty is `InvalidIndicator`.
6. **Given** a TTM of 13 to 15 fields, **then** the target number, distance (metres), bearing and whether
   it is true or relative to the bow, speed (metres per second), course and its reference, distance and
   time to the closest point of approach (metres; seconds, negative once it has passed), name, status
   (lost, acquiring, tracking), reference-target flag, time and acquisition (automatic, manual, reported)
   are read.
7. **Given** a TTM, **then** its unit letter (`K` km and km/h, `N` nautical miles and knots, `S` statute
   miles and mph) converts the distances and the speed. Without it those three are absent; another letter
   is `InvalidUnit`.
8. **Given** a TTM bearing or course without its `T` or `R`, **then** that angle is absent.
9. **Given** a TLL of nine fields, **then** the target number, position, name, time, status and
   reference-target flag are read. Half a position is no position.
10. **Given** a TLB, **then** each pair of target number and label is read in order. A pair with both
    fields empty is left out. An odd number of fields is `FieldCount`.
11. **Given** a target number written `2.0`, **then** it is 2. A number above 1023 is `OutOfRange`. A negative
    TTM distance, speed or CPA distance is `OutOfRange` too.
12. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all five.
13. **Given** the recordings of `third-party-data/gpsd`, **then** every DTM in them decodes.

## Decisions

1. **The two-field DTM is accepted.** A Saab R4 AIS receiver sends it, 12 times in gpsd's recording. It
   names the datum, which is what a consumer needs. Cost if wrong: its `C` is read as a subdivision.
2. **Datum codes are text, not interpreted**, as for PGN 129044 (SPEC-0039, Decision 4).
3. **A relative bearing stays relative.** Turning it into a true one needs a heading with its own age;
   that belongs to the consumer.
4. **A lost target keeps its values.** The status says it is lost; the decoder does not guess whether the
   sender's last values are still worth showing.
5. **Target numbers go to 1023.** The FURUNO manual cited by go-nmea gives 1 to 1023 for TLB; older
   references give two digits.
6. **Nothing fills the store.** See Out of scope.
7. **A trailing `.0` on a target number is accepted.** go-nmea's TLB examples write `2.0`. Another fraction
   is rejected.

## Design

No UI. `nmea0183::parse` gains `Dtm`, `Vbw`, `Ttm`, `Tll`, `Tlb` and their field types.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::` unless a path is given) | Kind |
| --- | --- | --- |
| 1, 2 | `dtm_reads_the_datum_and_its_offsets`, `dtm_of_two_fields_names_the_datum` | unit |
| 3 | `dtm_rejects_an_offset_it_cannot_trust` | unit |
| 4, 5 | `vbw_speeds_are_metres_per_second_and_signed`, `vbw_speed_without_a_valid_status_is_absent` | unit |
| 6, 7 | `ttm_reads_a_tracked_target`, `ttm_units_convert_distances_and_speed` | unit |
| 8 | `ttm_angle_without_a_reference_is_absent` | unit |
| 9 | `tll_reads_the_target_position` | unit |
| 10 | `tlb_reads_every_pair` | unit |
| 11 | `target_numbers_stop_at_1023`, `tlb_reads_every_pair`, `ttm_rejects_negative_amounts` | unit |
| 12 | the existing table tests over `SUPPORTED` | unit |
| 13 | `tests/recordings.rs::recorded_sentences_decode_or_are_rejected_for_a_known_reason` | integration |

## Out of scope

- A datum other than WGS84 must warn or stop the positions of that source: #444.
- Speed across the hull and radar targets in the store, and targets on the screen: #445.

## Sources

Public references only (ADR-0026). No GPL code was read.

- go-nmea 1.11.0 (MIT): `dtm.go`, `ttm.go`, `tll.go`, `tlb.go`, `vbw.go` and their example sentences.
- pynmea2 1.19.0 (MIT): the field lists of DTM, TTM, TLL and VBW.
- gpsd's recorded logs (BSD-2-Clause, committed): the DTM of the Saab R4.
