# SPEC-0005: NMEA 0183 sentences to typed measurements

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023

## User story

As the navigation state, I want each valid NMEA 0183 sentence from a GPS, compass or depth sounder
decoded into typed values in SI units, with every absent or invalid field kept as absent,
so that a bad or empty field can never turn into a position, a speed or a depth on the chart.

As a maintainer, I want the decoder to be pure and to accept any bytes without panicking, so that
a noisy serial line, a bad log file or a hostile network peer cannot crash the engine.

## Coverage goal

The goal is broad support of NMEA 0183: every sentence a boat can send, not a chosen few. The six
sentences below are the first increment of the tracking issue #80, which lists the rest and stays
open until each sentence is supported or has a recorded reason why not. This spec therefore builds
the decoder so that adding a sentence is a small, uniform change: one table of supported sentence
types that the dispatcher and the tests both read (criterion 15), shared field decoders (position,
time, angle, speed, depth, with the unit rules of criteria 3 to 9), and one test and one fuzz case
per sentence. Nothing here is a reason to stop at six.

## Scope

A pure function in the `ingest` core crate: `parse(sentence) -> Result<Sentence, ParseError>`. It
first applies the framing and checksum check of SPEC-0002, then decodes the fields. No I/O, no
clock, no state. The caller (SPEC-0006) timestamps the result when it arrives; the time inside a
sentence is data, never used for freshness.

Supported sentences, with any two-letter talker identifier (`GP`, `GN`, `GL`, `GA`, `HE`, `II`, `SD`...):

| Sentence | Gives |
| --- | --- |
| RMC | status, UTC time and date, position, speed over ground, course over ground (true), magnetic variation |
| GGA | UTC time, position, fix quality, satellites in use, HDOP, antenna altitude above mean sea level, geoid separation, age of the corrections and reference station |
| VTG | course over ground (true and magnetic), speed over ground, mode |
| HDT | heading (true) |
| DPT | depth below the transducer and the transducer offset |
| DBT | depth below the transducer |

Output types use `geodesy::Position` for positions and `geodesy::Angle` for angles; speeds, depths
and altitudes are metres or metres per second (ADR-0013: SI inside, conversion only in heads).

## Acceptance criteria

Each criterion applies to a sentence that passed SPEC-0002 (framing and checksum). Examples use
the usual `$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W` and
`$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,` test sentences.

1. **Given** a valid RMC with status `A`, **when** parsed, **then** the position is 48° 07.038′ N,
   11° 31.000′ E (48.1173°, 11.516667°), speed over ground 22.4 kn is 11.5236 m/s (1 kn is
   exactly 1852/3600 m/s), course 84.4° true, time 12:35:19 UTC, date 23 March 1994 and variation
   3.1° west, kept signed with east positive (so −3.1°).
2. **Given** an RMC with status `V` (void), **then** it is returned as void, carrying no position,
   speed or course, whatever its fields contain.
3. **Given** latitude and longitude fields, **when** parsed, **then** the hemisphere letters set the
   sign (`S` and `W` negative); degrees and decimal minutes are combined without losing more than
   1e-9°; minutes of 60 or more, a latitude beyond 90°, a longitude beyond 180°, a missing or
   unknown hemisphere letter, or a non-numeric field are rejected with the matching error.
4. **Given** an empty field (consecutive commas), **then** the value is absent, never zero: an empty
   course is `None`, not north; an empty speed is `None`, not stationary; an empty position field
   makes the position absent.
5. **Given** a GGA, **then** the quality indicator is decoded (0 no fix, 1 GPS, 2 differential,
   4 RTK fixed, 5 RTK float, 6 estimated, 7 manual, 8 simulation; any other value is kept as
   `Other(n)`); with quality 0 the position is absent and its fields are not read; satellites, HDOP, altitude and geoid
   separation are decoded with their units checked (`M` only; any other unit is an error).
6. **Given** a VTG, **then** true and magnetic course and speed are decoded; speed comes from the
   knots field when present, else from the km/h field (1 km/h is exactly 1/3.6 m/s); when both are
   present and differ by more than 0.1 kn, the sentence is rejected as inconsistent; a mode
   indicator `N` (data not valid) returns it as void (the other modes: SPEC-0008).
7. **Given** an HDT, **then** the heading is in [0, 2π) rad; a value of 360.0° is normalised to 0,
   and so is a course of 360.0° in RMC and VTG.
8. **Given** a DPT, **then** depth below the transducer and the offset are decoded in metres;
   **given** a DBT, **then** the metres field is used, else feet (exactly 0.3048 m) or fathoms
   (exactly 1.8288 m); a negative depth is rejected.
9. **Given** a speed below zero, a course or heading outside [0, 360], a non-finite number
   (`nan`, `inf`) or a number with an exponent, **then** the sentence is rejected with the matching
   error; no field is ever clamped to a valid value.
10. **Given** a valid sentence of a type not in the table, or a proprietary sentence (`$P...`),
    **then** `parse` returns `Unsupported` with the talker and sentence type, not an error, so the
    caller can count what it ignores.
11. **Given** the same sentence with any of the supported talker identifiers, **then** the decoded
    values are identical and the talker is reported.
12. **Given** a sentence with too few or too many fields for its type, **then** it is rejected;
    **given** extra fields appended by a newer NMEA version where the standard allows them (for
    example the mode and navigation-status fields at the end of RMC), **then** they are ignored.
13. **Given** any ASCII input up to 80 characters whose checksum is correct, including fields
    filled with arbitrary printable characters, **then** `parse` returns without panicking
    (exhaustive over short inputs, property test over longer ones, and a fuzz target).
14. **Given** the two-digit year of an RMC date, **then** years 80 to 99 are 1980 to 1999 and years
    00 to 79 are 2000 to 2079 (the GPS epoch); an impossible date (30 February, month 13) is
    rejected.

15. **Given** the table of supported sentence types, **then** a test checks that every entry has at
    least one valid example, one example per documented absent-field case and one rejected example
    in the test corpus, and that `parse` handles every entry; adding a sentence to the table without
    tests fails the build.

16. **Given** an RMC whose status is anything but `A` (`V`, empty, lower-case or unknown), **then**
    it is void, as in criterion 2: data is used only when the sender says it is valid. (An RMC with
    status `A` and a mode that is not valid is also void: SPEC-0008.)
17. **Given** a GGA quality indicator or satellite count that is not a whole number (a sign, a
    fraction, an exponent), **then** it is rejected as not a number; **given** one above 255, **then**
    it is rejected as out of range, never saturated; **given** a negative HDOP or a magnetic
    variation outside 0 to 180° or without an `E` or `W`, **then** the sentence is rejected.
18. **Given** a unit or reference letter (GGA `M`; VTG `T`, `M`, `N`, `K`; HDT `T`; DBT `f`, `M`,
    `F`), **then** a letter that is present must be the expected one, and a missing letter is an
    error only when the value it belongs to is present. A void VTG is not read.
19. **Given** a time field, **then** it is `hhmmss` with an optional fraction of digits, the hour
    below 24 and the minute and second below 60, and no exponent or sign; **given** an address,
    **then** it is upper-case letters and digits, at least five characters for a standard sentence
    (a two-letter talker and a type) and `P` and a manufacturer code of at least three characters for
    a proprietary one. Otherwise the sentence is rejected (`InvalidTime`, `InvalidAddress`).

### From recorded output (#225)

Seen in gpsd's test logs (`third-party-data/gpsd/`); these amend the criteria above.

- **RMC variation `999.9`** means the receiver does not know it: the variation is absent and the rest
  of the sentence stands.
- **RMC with the variation direction left out.** A receiver sends a zero variation and then the mode
  letter, one field short (`...,181207,0,A`). With 11 fields, a variation of zero and a mode letter
  other than `E` in the direction's place (`E` there is east, the usual end of an older RMC), the letter is the mode (a mode that is not live voids the sentence) and
  the variation is absent. A non-zero variation with a wrong direction is still rejected.
- **The last two fields of a GGA** (SPEC-0068): the age of the corrections, not negative, and the station, 0 to 4095.
  One that is anything else is absent and never rejects the sentence.
- **GGA with 13 or 15 fields.** 13 leaves out the station. A fifteenth field, the receiver's own, is
  not read.

## Design

No UI. Results are checked as data.

## Budgets

`testing.mutation_score_min.ingest` (0.85) applies to `ingest`, and the nightly mutation job already
runs on it. No performance budget; parsing is not on any measured path yet.

## Tests

Unit tests next to the module in `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is
a new cargo-fuzz package (ADR-0023).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest::nmea0183::parse::tests::rmc_example` | unit |
| 2 | `rmc_void_carries_no_values` | unit |
| 3 | `position_signs_and_precision`, `position_rejects_bad_minutes_range_and_hemisphere`, `coordinate_digits_must_be_digits` | unit / property |
| 4 | `empty_fields_are_absent_not_zero`, `a_negative_zero_is_read_as_zero` | unit |
| 5 | `gga_quality_and_units`, `gga_no_fix_has_no_position` | unit |
| 6 | `vtg_speed_source_and_consistency`, `vtg_mode_n_is_void` | unit |
| 7 | `hdt_range_and_360`, `a_course_of_360_degrees_is_normalised_to_zero` | unit |
| 8 | `dpt_offset`, `dbt_unit_preference`, `negative_depth_rejected` | unit |
| 9 | `out_of_range_and_non_finite_numbers_rejected` | unit / property |
| 10 | `unsupported_and_proprietary_sentences` | unit |
| 11 | `talker_independent` | unit |
| 12 | `field_count_and_extensions` | unit |
| 13 | `never_panics_on_short_bodies`, `never_panics_on_any_short_field`, `never_panics_on_any_field_layout`, `never_panics_on_arbitrary_fields`, `never_panics_on_any_text`, `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | exhaustive / property / fuzz |
| 14 | `rmc_date_two_digit_year`, `rmc_impossible_date_rejected`, `days_in_each_month_and_leap_years` | unit |
| 15 | `every_supported_sentence_has_examples`, `field_probes_cover_every_supported_sentence` | unit |
| 16 | `rmc_status_other_than_a_is_void` | unit |
| 17 | `gga_whole_number_fields_and_hdop`, `magnetic_variation_is_zero_to_180_with_a_hemisphere`, `gga_no_fix_does_not_read_the_position_fields` | unit |
| 18 | `gga_unit_letter_is_checked_even_when_the_value_is_empty`, `unit_letters_are_checked_when_the_value_is_present` | unit |
| 19 | `rmc_impossible_time_rejected`, `time_is_plain_digits`, `time_accepts_its_last_valid_value`, `short_addresses_are_rejected`, `addresses_are_upper_case_letters_and_digits`, `proprietary_addresses_need_a_manufacturer_code` | unit |

## Out of scope

Each item is tracked as a GitHub issue; none is dropped.

- All other NMEA 0183 sentences (GLL, HDG, HDM, MWV, MWD, VHW, XDR, ZDA, APB, RMB and the rest of
  the standard): #80.
- Where the definitions come from, for 0183 and 2000: #68.
- Anything stateful (arrival timestamps, staleness, source priority and failover, plausibility
  across sentences, merging sentences into one fix): #69 (SPEC-0006).
- Transports, line framing from a byte stream and baud-rate detection: #71.
- Tag blocks and multi-sentence messages: #72.
- AIS: #73.
- Output sentences (ADR-0013 output rules): #74.
- NMEA 2000, its PGNs and its transports: #81 and #82. Signal K: #70.
