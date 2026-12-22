# SPEC-0042: NMEA 2000: fields of variable-length strings in the generic decoder

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026 (option 4)

## User story

As the code that turns NMEA 2000 messages into navigation data, I want the PGNs that carry text of variable
length (the installation notes of a device, the names of waypoints and routes, the alert texts, the identity
of an engine, the AIS texts) to be read into named values like every other PGN, so that the typed decoders of
#81 for the route and waypoint list (129285), the configuration information (126998) and the engine
parameters (127498) are short mappings, and a text that is cut, mis-framed or in an unknown encoding is
reported as unreadable instead of as nonsense.

## Coverage goal

Part of #81, and the first part of #160. SPEC-0027 generated the fields of the 536 definitions whose fields
all have a fixed bit length. Of the 96 it left out, 71 differ only in having fields of type `STRING_LAU` or
`STRING_LZ`: a string that starts with its own length. This spec generates and decodes 70 of them, so 606 of
the 632 definitions are readable. What stays out, with its reason in the header of `fields.rs`: the
key/value family (`DYNAMIC_FIELD_*`, `FIELD_INDEX`, `VARIABLE`), conditions, lengths held in another field,
and the one string definition whose repeating set is not last (130571, `libraryDataGroup`). They remain
#160, now narrower. No typed decoder is
added here.

## Acceptance criteria

1. **The generator** (`tools/gen_pgn_tables.py`) includes a definition when each of its fields is fixed or
   is a string of one of the two types, and the layout checks it already makes hold for the fixed fields. It
   writes `FieldKind::StringLau` and `FieldKind::StringLz`. The strings have `bit_length: 0`. The fields before the first string keep
   their `bit_offset`; for the first string and the fields after it `bit_offset` is 0 and means nothing
   (the position depends on the payload). `--check` passes, the header counts the definitions left out and
   gives each one's reason, and the same input gives the same output.
2. **`decode` reads a variable definition from the front with a cursor.** The fields are read in order; a
   fixed field takes its bit length from the cursor; a string takes what its length byte says. A repeating
   set in a variable definition is read repetition by repetition from the cursor; a repetition that does not
   fit in the payload is not returned, and the number of repetitions is bounded as before (the count field
   when there is one, the payload, and `MAX_REPEATS`). A repetition that does not move the cursor ends the
   set.
3. **`STRING_LAU`** (length byte, control byte, characters). The length byte counts itself and the control
   byte, so an empty string is 2. Control 1 gives characters of one byte; control 0 gives UTF-16 units of
   two bytes, little-endian; any other control byte gives `Value::Unknown` for that field and the reading
   goes on after the string, since the length is known. A length below 2 gives `Value::Unknown`, and the
   fields after it are `Value::Unknown` (the cursor cannot move: Decision 4). A string that ends past the
   payload gives `Value::Unknown` and so do the fields after it.
4. **`STRING_LZ`** (length byte, characters, one zero byte). The length byte counts the characters and
   neither itself nor the zero. Fewer bytes than it says gives `Value::Unknown` and so do the fields after
   it. A payload that ends right after the characters, with no zero byte, is accepted (Decision 5); any
   value of the byte that follows is skipped.
5. **Text.** For both kinds and for `STRING_FIX`: the padding of the end (zero, all-ones and `@`, as SPEC-0027
   strips it) is removed, the rest is decoded as UTF-8 when the bytes are well formed UTF-8 and as ISO 8859-1
   otherwise (as the database describes, Decision 3); UTF-16 is decoded as UTF-16, and a lone surrogate
   becomes U+FFFD. Spaces are characters. An empty text is `Value::Text("")`.
6. **A string that is not at a byte boundary** (the fields before it do not add up to whole bytes) gives
   `Value::Unknown` and so do the fields after it.
7. Nothing panics, whatever the payload: every read is bounded by the payload, the cursor only moves forward,
   and a repeating set cannot loop.
8. **The fixed definitions read exactly as before**: every test of SPEC-0027 passes unchanged, except the
   ones named under Tests.
9. The `n2k_decode` fuzz target covers the variable definitions: it decodes every definition's number with
   arbitrary payloads, and checks that every `Value::Text` is valid UTF-8 (a `String`) and that the number
   of fields stays within the bound.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A definition is variable when it has a string field, and nothing else says so.** After the first string
   `bit_offset` is 0, and `Definition::is_variable()` tells a reader that the offsets of the definition do
   not mean anything past that point. Now: the decoder walks the fields with a cursor and uses `bit_length`
   alone. Alternative: a stored flag in every row, or the database's offsets (the first string's, then
   none). Trade-off: a stored flag is one more thing that can disagree with the fields; a derived one cannot.
   Recommendation: derived. Cost if wrong: regenerate with a flag.
2. **The string fields have `bit_length: 0`.** The width is not in the table because it is not known before
   reading. A generic consumer that sums widths must test `is_variable()`. Alternative: the minimum width (16
   bits). Trade-off: a fake minimum misleads. Cost if wrong: one field.
3. **One text rule for every string, including `STRING_FIX`: UTF-8 when well formed, else ISO 8859-1.** The
   vendored database says devices differ (a Fusion sends UTF-8 under the "ASCII" control byte, a B&G sends
   Latin-1 under the same byte) and that the encoding follows from neither the type nor the control byte.
   Now: `STRING_FIX` replaced an invalid byte with U+FFFD, so the text lost the character. Alternative:
   keep U+FFFD for `STRING_FIX` and apply the rule to the new kinds only. Trade-off: two rules for the same
   kind of data. Recommendation: one rule. Cost if wrong: one function. This changes one existing test (see
   Tests).
4. **A length byte below 2 in a `STRING_LAU` ends the reading.** A count of 0 or 1 cannot hold the two bytes
   of its own header; the sender has framed the message wrongly, so nothing after it can be placed.
   Alternative: skip one byte and carry on. Trade-off: guessing the framing risks reading the next field from
   the wrong byte and showing a wrong number. Cost if wrong: a more lenient reader.
5. **A `STRING_LZ` without its zero byte is accepted when it is the end of the payload.** The database says
   the zero is part of the field; some senders may cut it (the database notes the two framings of
   `STRING_LAU`, with and without a trailing zero). Alternative: reject. Trade-off: rejecting hides a text a
   crew can read. Recommendation: accept. Cost if wrong: one comparison.
6. **The 70 definitions in one pull request.** One decoder change, one generated table; splitting would split
   the same code. Cost if wrong: none a reviewer cannot see.
7. **`Pa/hr` is converted to `Pa/s`.** The 70 definitions bring one unit the table did not know (130324
   `pressureTendencyRate`). Alternative: leave it unconverted and relax the rule that every unit of the table is
   known to `to_si`. Trade-off: that rule keeps SI inside the engine; relaxing it lets the next odd unit through
   unnoticed. Recommendation: convert (one table line). Cost if wrong: that line.

## Design

No UI. `FieldKind` gets `StringLau` and `StringLz`; `Definition` gets `is_variable()`; `decode` keeps its
signature; the cursor reader is a second function in `decode.rs` used when `is_variable()` is true. The text rule
is one private function.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`pgn/decode/tests.rs`: hand-built payloads for one definition of each shape (a string alone: 126998; a fixed
part and a string: 127498; a string and a fixed part after it; a repeating set with a string: 129285; a
`STRING_LZ`: 130820 fusionTrackName); both framings of `STRING_LAU`; control bytes 0, 1 and 2; a count of 0,
1, 2 and 3; a string that runs past the payload; a repetition cut in the middle; UTF-8, Latin-1 and UTF-16
text; the padding; a loop over every definition and every payload length for panics. `tools/tests/
test_gen_pgn_tables.py`: the new kinds, `variable`, and the header.

Existing tests that change, and why: `the_table_has_the_definitions_the_generator_reported` (the counts: 606 definitions, 337 numbers and 4,891 fields, not 536, 299 and 4,212); `a_number_without_a_fixed_layout_has_no_definition` (names 126998, which has
a layout now; it names 129792, which has none), and the same change in `a_number_without_a_definition_does_not_decode`; `units_convert_to_si` gains a case, `Pa/hr` (the one unit that only the string definitions use: 130324 mooredBuoyStationData's pressure tendency rate, converted to Pa/s so that `every_unit_the_table_uses_is_known_to_to_si` keeps its rule); the test that counts the repeating sets (39, not 21), the test that checks the offsets follow each other (it
stops at the first string, which has no width of its own); and the `STRING_FIX` test that expects U+FFFD (it
expects the Latin-1 character, Decision 3). In `tools/tests/test_gen_pgn_tables.py`, `test_a_variable_length_string_is_listed_with_its_type` is removed (its opposite is now the rule, and `StringFieldTests` tests it), and `test_every_type_that_waits_for_160_is_left_out` no longer lists the two string types, and the table of kinds gains them. None is weakened: each follows from the spec.

## Out of scope

- The typed decoders of 126998, 127498, 129285 and the AIS PGNs: later specs of #81.
- The key/value family, conditions and lengths held in another field: #160.
- Names for lookup values: #161.

## Sources

The vendored canboat 9.2.0 database: the descriptions of the field types `STRING_LAU`, `STRING_LZ` and
`STRING_FIX` (framing, control byte, encodings and the observed devices), and the field layouts of the 70
definitions (legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
