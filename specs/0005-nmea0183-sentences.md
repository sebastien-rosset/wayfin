# SPEC-0005: NMEA 0183 sentences to typed measurements

- **Status:** Approved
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
| GGA | UTC time, position, fix quality, satellites in use, HDOP, antenna altitude above mean sea level, geoid separation |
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
   `Other(n)`); with quality 0 the position is absent; satellites, HDOP, altitude and geoid
   separation are decoded with their units checked (`M` only; any other unit is an error).
6. **Given** a VTG, **then** true and magnetic course and speed are decoded; speed comes from the
   knots field when present, else from the km/h field (1 km/h is exactly 1/3.6 m/s); when both are
   present and differ by more than 0.1 kn, the sentence is rejected as inconsistent; a mode
   indicator `N` (data not valid) returns it as void.
7. **Given** an HDT, **then** the heading is in [0, 2π) rad; a value of 360.0° is normalised to 0.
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

## Design

No UI. Results are checked as data.

## Budgets

`testing.mutation_score_min_core` (0.70) applies to `ingest`, and the nightly mutation job already
runs on it. No performance budget; parsing is not on any measured path yet.

## Tests

Unit tests next to the module in `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is
a new cargo-fuzz package (ADR-0023).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest::nmea0183::parse::tests::rmc_example` | unit |
| 2 | `rmc_void_carries_no_values` | unit |
| 3 | `position_signs_and_precision`, `position_rejects_bad_minutes_range_and_hemisphere` | unit / property |
| 4 | `empty_fields_are_absent_not_zero` | unit |
| 5 | `gga_quality_and_units`, `gga_no_fix_has_no_position` | unit |
| 6 | `vtg_speed_source_and_consistency`, `vtg_mode_n_is_void` | unit |
| 7 | `hdt_range_and_360` | unit |
| 8 | `dpt_offset`, `dbt_unit_preference`, `negative_depth_rejected` | unit |
| 9 | `out_of_range_and_non_finite_numbers_rejected` | unit / property |
| 10 | `unsupported_and_proprietary_sentences` | unit |
| 11 | `talker_independent` | unit |
| 12 | `field_count_and_extensions` | unit |
| 13 | `never_panics_on_short_inputs`, `never_panics_on_arbitrary_fields`, `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | exhaustive / property / fuzz |
| 14 | `rmc_date_two_digit_year`, `rmc_impossible_date_rejected` | unit |
| 15 | `every_supported_sentence_has_examples` | unit |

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
