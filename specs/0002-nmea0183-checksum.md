# SPEC-0002: NMEA 0183 framing and checksum validation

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
7. **Given** up to 256 characters before `<CR><LF>`, **then** the sentence is accepted (the standard allows 80, and real senders exceed it, #119); **given** 257 or more, **then** it is rejected as too long, with its length.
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
| 7 | `accepts_sentence_at_maximum_length`, `rejects_overlong_sentence` (both with literal lengths 256 and 257), `accepts_sentences_longer_than_the_standard`, `a_fully_populated_sentence_decodes` | unit (boundary) |
| 8 | `rejects_non_ascii_input` | unit |
| 9 | `never_panics_on_short_or_empty_input`, `checksum_round_trips_for_any_printable_body` | unit / exhaustive |

Fuzz target to add with the fuzzing harness (week 3 to 4).

## Decisions

Added by the amendment for #119. If the maintainer does not answer, merging accepts them as written.

1. **The limit is 256 characters before the line end, up from 80.** Question: what should the framing
   accept? What it does now: rejects anything above 80. Alternatives: (a) keep 80, the standard (82
   with the line end), and count rejections; (b) 120; (c) strict by default, lenient by connection
   setting. Trade-off: I built the longest fully populated sentence of the table from its field
   layout, with the digits chips print: RMB 101 characters (two 15-character waypoint IDs, the
   longest ID one manufacturer's manual gives), MDA 97, GNS and BWC 92, GGA 90. These are my
   constructions, not captured logs, so 120 would leave about 19 percent margin over the longest and
   a longer waypoint name would be rejected again; 256 is more than twice the longest, leaves room for
   later sentences, and a buffer of 256 bytes per line is nothing. A longer limit does not weaken the
   checksum (an 8-bit check accepts a corrupted line with the same probability at any length), and the
   decoders never panic on any input (SPEC-0005, criterion 13). A connection setting (c) adds a
   choice most users will never find, for a limit nobody can argue is useful at 80. Recommendation:
   256. If wrong: a constant; a sender above 256 gets the same `TooLong` as today. As the code grows:
   a line assembler (#71) must bound its buffer by this constant, which then costs 256 bytes per
   connection.
2. **One limit for `$` and `!` sentences.** Alternative: raise it for `$` only and keep 80 for AIS
   (`!`). Trade-off: AIS sentences are fixed by the standard and I know of no sender that exceeds
   them, but I have no evidence either way and two limits are two rules to test. Recommendation: one.
3. **Tests carry the literal numbers (256 and 257).** The boundary tests used the constant, so a change
   to the constant moved the tests with it. They change so the limit cannot move without a test
   failing; criterion 7 names the two existing tests. This is a stronger assertion, not a weaker one.
   Existing decoder tests are unchanged.
4. **Nothing else changes.** A sentence longer than the standard is accepted without a trace; counting
   it is a deferred item (#137), not part of this change.

## Out of scope

Parsing sentence fields; tag blocks; multi-sentence AIS reassembly. Recording that a sentence exceeded
the standard length (a count per connection, data quality): #137.
