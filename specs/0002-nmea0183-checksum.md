# SPEC-0002: NMEA 0183 framing and checksum validation

- **Status:** Implemented (worked example of the test-first workflow)
- **Charter job:** Navigate
- **Decision records:** ADR-0013

## User story

As the ingest layer, I want to reject corrupt or malformed NMEA 0183 sentences before parsing,
so that bad data from a noisy serial line never reaches the navigation state.

## Acceptance criteria

1. **Given** a `$` sentence with a correct checksum, **when** validated, **then** its body is returned.
2. **Given** a `!` (AIS) sentence with a correct checksum, **then** it is accepted.
3. **Given** a trailing `<CR><LF>`, **then** it is ignored.
4. **Given** lower-case checksum digits, **then** they are accepted.
5. **Given** a wrong checksum, **then** it is rejected, reporting computed and transmitted values.
6. **Given** a missing start character, missing `*`, or checksum not exactly two hex digits, **then** it is rejected with the matching error.
7. **Given** more than 80 characters before `<CR><LF>`, **then** it is rejected as too long.
8. **Given** non-ASCII bytes, **then** it is rejected.
9. **Given** any short or empty input, **then** validation returns without panicking.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `ingest::nmea0183::tests::accepts_valid_parametric_sentence` | unit |
| 2 | `accepts_valid_encapsulated_ais_sentence` | unit |
| 3 | `tolerates_trailing_crlf` | unit |
| 4 | `accepts_lowercase_checksum_digits` | unit |
| 5 | `rejects_checksum_mismatch_and_reports_both_values` | unit |
| 6 | `rejects_missing_start_character`, `rejects_missing_checksum`, `rejects_malformed_checksum_digits` | unit |
| 7 | `accepts_sentence_at_maximum_length`, `rejects_overlong_sentence` | unit (boundary) |
| 8 | `rejects_non_ascii_input` | unit |
| 9 | `never_panics_on_short_or_empty_input`, `checksum_round_trips_for_any_printable_body` | unit / exhaustive |

Fuzz target to add with the fuzzing harness (week 3 to 4).

## Out of scope

Parsing sentence fields; tag blocks; multi-sentence AIS reassembly.
