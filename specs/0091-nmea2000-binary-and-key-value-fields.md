# SPEC-0091: NMEA 2000: binary fields of variable length and key/value fields in the generic decoder

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026 (option 4)

## User story

As a sailor whose instruments send proprietary key/value messages (B&G, Simrad, Navico, Mercury, Victron),
AIS binary messages or media library lists, I want the engine to read their fields, so that what my boat
sends can be shown, logged and mapped instead of being kept as raw bytes.

## Coverage goal

The second part of #160. SPEC-0042 left 26 definitions of canboat 9.2.0 and the supplement out. This spec
reads 19 of them: binary fields whose length is in another field, the key/value family, and the one
repeating set with a field after it, and since #332 the Fusion SiriusXM presets list (130820). The six definitions of PGN 126208 (group functions) name a field of
another PGN and take its type from there; they stay out and are tracked in #329.

## Acceptance criteria

1. **The generator** includes a definition that has: a `BINARY` field whose `BitLengthField` is the field
   just before it and counts bits by its name, or is the SiriusXM presets list, whose count is of bytes (any other
   is left out); `DYNAMIC_FIELD_KEY`, `DYNAMIC_FIELD_LENGTH` and
   `DYNAMIC_FIELD_VALUE` fields; or a repeating set followed by fields, when the definition has a string and a
   count field. A value field needs a key field or a length field before it,
   and a key field needs the database's table of types (`LookupFieldTypeEnumeration`); anything else is a
   generator error. `--check` passes and the header
   of `fields.rs` lists what is still left out.
2. **A binary field with its length before it** holds that many **bits** (for the SiriusXM presets, that many **bytes**), rounded up to whole bytes, and the
   cursor moves past them. A count that is not available, that does not fit in the payload, or that stands
   where the field does not start on a byte gives `Value::Unknown`, and so do the fields after it.
3. **A key field** reads as `Value::Code` and `Decoded::name` gives the key's name from the database's table.
4. **A value field** is read as the type that the key's table gives: a number or duration with its
   resolution, sign and unit (converted to SI as other quantities are), a lookup or bit lookup with its
   names, an ISO name as bytes. The field of the result carries the key's name and that type.
5. **The width of a value** is the record's length field less the bytes of the fields between the length and
   the value; without a length field it is the width the key's table gives; with neither, it is the rest of
   the payload.
6. **Values that mean "no value"** follow canboat's rule for the width that is read, since the tables give
   none: for a number, duration or lookup of 2 bits or more the largest value is not available; of 4 bits or
   more the next one down is out of range; of 8 bits or more the one below that is reserved. A signed number
   counts from its largest positive value.
7. **What cannot be typed is kept as bytes**: a key that the table does not have, a record without a key
   field (the Navico object dump and data-type directory, whose data types have no table), or a number wider
   than 64 bits, gives `Value::Bytes` of the value's width. A width of zero gives `Value::Unknown`.
8. **A record that is cut** by the end of the payload is not returned when it repeats; outside a repeating
   set its value is `Value::Unknown`.
9. **Fields after a repeating set** are read after the repetitions that the count field announces. When the
   count is not available, or a repetition does not fit, the fields after the set are `Value::Unknown`.
10. Nothing panics, whatever the payload; the fuzz target `n2k_decode` reaches every definition.

## Budgets

None.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `tools/tests/test_gen_pgn_tables.py::VariableFieldTests` | unit |
| 2 | `n2k::pgn::decode::tests::a_binary_field_takes_its_length_in_bits_from_the_field_before` | unit |
| 3, 4, 5 | `n2k::pgn::decode::tests::a_key_value_record_is_read_as_its_key_says` | unit |
| 5 | `n2k::pgn::decode::tests::a_value_without_a_length_field_takes_the_width_of_its_key` | unit |
| 6 | `n2k::pgn::decode::tests::a_value_at_the_top_of_its_width_is_not_a_reading` | unit |
| 7 | `n2k::pgn::decode::tests::an_unknown_key_keeps_the_bytes` | unit |
| 8 | `n2k::pgn::decode::tests::a_record_that_is_cut_is_not_returned` | unit |
| 5 | `n2k::pgn::decode::tests::a_record_is_read_at_the_width_its_length_says`, `a_record_length_covers_the_fields_between_it_and_the_value` | unit |
| 6 | `n2k::pgn::decode::tests::a_value_at_the_top_of_64_bits_is_not_a_reading` | unit |
| 7 | `n2k::pgn::decode::tests::a_value_too_wide_for_a_number_is_bytes_and_an_empty_one_is_unknown` | unit |
| 9 | `n2k::pgn::decode::tests::fields_after_a_repeating_set_follow_the_counted_repetitions` | unit |
| 10 | `crates/ingest/fuzz/fuzz_targets/n2k_decode.rs` | fuzz |

The tests of SPEC-0027 and SPEC-0042 that say which definitions are left out change with this spec.

## Out of scope

- PGN 126208, group functions: read by SPEC-0093.
- Turning any of these values into navigation data, and writing them.

The SiriusXM count: canboat 10.1.0 describes the field as "Count / 4 presets stored", and its recording
`fusion-tuner-presets.raw` has a count of 4 with four bytes, one preset, after it.
