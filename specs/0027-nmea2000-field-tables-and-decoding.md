# SPEC-0027: NMEA 2000: field tables and generic decoding of fixed-layout PGNs

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026 (option 4)

## User story

As the code that turns NMEA 2000 messages into navigation data, I want every PGN whose layout the
vendored definitions give in fixed bit positions to be readable into named, scaled values, with
"not available" and "out of range" kept apart from real numbers, so that the typed decoders of #81
(position, heading, depth, wind, engines...) are short mappings from named values and do not each
re-implement bit extraction.

## Coverage goal

Part of #81. SPEC-0026 generated the catalogue (one row per definition). This spec generates the
**fields** of the definitions that have a fixed layout and decodes them generically:

- 536 of the 632 definitions (299 of 346 PGN numbers, 4,212 fields) have fields of fixed bit length and
  a plain type: `NUMBER`, `LOOKUP`, `RESERVED`, `SPARE`, `BINARY`, `STRING_FIX`, `TIME`, `DATE`,
  `MMSI`, `DURATION`, `FLOAT`, `PGN`, `ADDRESS`, `BITLOOKUP`, `ISO_NAME`, `DECIMAL`, `INDIRECT_LOOKUP` (kept as its number; its name depends on another field and is #161).
- The other 96 definitions (variable-length strings, the key/value family,
  conditions, lengths held in another field) are not decoded here: #160. They stay in the catalogue, and
  `decode` says so (criterion 12) and does not guess.
- Names for lookup values are #161; here a lookup is its number.

Typed decoders (a `Position` from 129025, and so on) are the next specs, in groups, on #81.

## Acceptance criteria

### Generator

1. `tools/gen_pgn_tables.py` also writes `crates/ingest/src/n2k/pgn/fields.rs` (generated, with the
   notice of SPEC-0026 criterion 3), and `--check` covers both files. The output is the same for the same
   input.
2. For each definition with a fixed layout it writes one `FieldInfo` per field, in the database's order:
   `id`, `name`, `kind` (the field type), `bit_offset` and `bit_length` (counted from the first bit of the
   payload, little-endian bit order as in the database's `BitOffset`), `signed`, `resolution`,
   `offset` (the database's `Offset`, often 0), `unit` (`&'static str`, empty when none), `match_value`
   (the value a field must have for this definition to be the right one, from the database's `Match`),
   and `unknown`, `out_of_range`, `reserved` (the database's `UnknownValue`, `OutOfRangeValue` and
   `ReservedValue` when it gives them: in practice for `NUMBER`, `DURATION`, `TIME`, `DATE` and `MMSI`
   fields of two bits or more; lookups have none).
3. A definition is **left out** when it has no fields, when one of its fields has a type the generator knows
   it cannot read yet (#160: the strings of variable length, the key/value family), a variable length, a
   condition, or when its repeating set is not last or it has a second one that is not inside it (SPEC-0177). The generator lists every
   definition it left out, by number, id and reason, in a comment at the top of the file, so the gap is
   visible in review. It **fails**, naming the PGN and field, on a field type it has never heard of (a new
   release is looked at, not guessed at), a bit length of 0, a field that does not follow the previous one
   (a gap or an overlap), one that would end past the definition's fixed length, a resolution that is
   not a finite positive number, and a special value that does not fit in 63 bits.
4. Repeating field sets (21 of the 536 definitions) are written as `Repeat { start_field, size, count_field }`
   (1-based field orders, as the database gives them, `count_field` absent when it gives none). In every
   fixed-layout definition the set is the last `size` fields; a definition where it is not, or that has a
   second set that is not inside the first (SPEC-0177), is left out of the table with the reason (criterion 3).

### Reading (`ingest::n2k::pgn`)

5. `definitions(pgn)` returns the fixed-layout definitions with that number, sorted by number and in the
   database's order within one (several for the manufacturer-specific numbers; the match fields tell them apart); `Definition { pgn, id, fields: &[FieldInfo], repeat: Option<Repeat> }`. A definition's
   `id` is the same as its row in the catalogue.
6. `read_bits(payload, bit_offset, bit_length, signed) -> Option<i128>` extracts the bits (bit 0 is the
   least significant bit of byte 0; the value is little-endian) as an unsigned or two's-complement signed
   integer, for lengths 1 to 64 at any offset. It is `None` when the field runs past the end of the payload,
   or the length is 0 or over 64 (never a panic, never a read past the slice).
7. `Value<'a>` is what a reader of the data uses: `Number(f64)` (raw x resolution + offset, in the
   database's unit; for `NUMBER`, `DURATION`, `TIME`, `DATE` and `FLOAT` fields, the last read as an IEEE
   float of 32 or 64 bits, a non-finite float being `OutOfRange`), `Code(u64)` (a number that names
   something and is not a quantity: `LOOKUP`, `BITLOOKUP`, `MMSI`, `PGN`, `ADDRESS`, `DECIMAL`, `INDIRECT_LOOKUP`, and any
   other field of 1 to 64 bits that is not byte-aligned), `Bytes(&[u8])` (`BINARY` and `ISO_NAME` that are
   byte-aligned), `Text(String)` (`STRING_FIX`, with trailing `0xFF`, `@` and NUL padding removed and invalid
   UTF-8 replaced), `Unknown`, `OutOfRange`, `Reserved`. A field is `Unknown`, `OutOfRange` or `Reserved`
   when its raw value equals the field's `unknown`, `out_of_range` or `reserved` value; a field that is
   missing from a short payload is `Unknown`. A quantity field wider than 52 bits is a `Number` when its
   resolution is not 1 (129029's 64-bit latitude counts in 1e-16 degrees) and a `Code` when it counts in ones (Decision 2).
8. `RESERVED` and `SPARE` fields are not values: `decode` skips them.
9. `to_si(unit) -> Option<(f64, &'static str)>` is the one table that converts the database's unit to SI:
   `deg` and `semi-circle` to `rad`, `semi-circle/s` to `rad/s`, `%` to `ratio`, `L` to `m3`, `L/h` to `m3/s`,
   `km/h` to `m/s`, `kWh` to `J`, `Ah` to `C`, `rpm` to `rad/s`; units that are already SI (`m`, `s`, `rad`, `rad/s`, `V`, `A`, `K`, `Pa`, `m/s`,
   `W`, `Hz`, `T`, and the dimensionless `dB`, `VA`, `VAR`, `Cos Phi`, `ppm`, `ppt`, `m/m`, `s/s`, `sqrt(m)`, `d`) map to
   themselves with factor 1. A test lists every unit used by the table and fails for one the function does not know
   (so a new database release is looked at). `Decoded` carries the unit it reports after conversion.
10. `decode(pgn, payload) -> Option<Decoded>` picks the first definition of the number whose `match_value` fields
    all equal the payload's (for example the group function code of 126208; its acknowledge form is the only one
    with a fixed layout, and SPEC-0093 reads the others), reads each field and returns
    `Decoded { definition, fields: Vec<DecodedField> }`; a `DecodedField` has `info`, `repetition` (0 outside a repeating set,
    the index of the repetition inside it), `value` and `unit`. A payload shorter than the definition's `min_length` (or
    `length`) is decoded as far as it goes, with the missing fields `Unknown`, because senders cut trailing
    fields; a longer one is decoded and the extra bytes ignored.
11. Repeating sets are expanded: repetition k reads the set's fields at their offsets plus k times the set's
    width in bits. The number of repetitions is the count field's value, or, when there is no count field, as
    many as fit in the payload; it is never more than the payload holds and never more than `MAX_REPEATS`
    (Decision 4). A count of `Unknown` means as many as fit.
12. `decode` returns `None` for a number with no fixed-layout definition, and when no definition of the number matches
    (the reader can tell the cases apart with `definitions` and `lookup`).

### Safety

13. `decode` never panics on any payload (a fuzz target `n2k_decode` feeds arbitrary PGN numbers and
    payloads, and runs `decode` on the lot).
14. No stale value shown as live: `decode` takes no time and keeps no state. The message's own time stays on
    `Message.time` (SPEC-0024).
15. Known values, built by hand from the vendored data: 129025 with latitude 37.6 deg and longitude
    -122.5 deg decodes to those values within the resolution (1e-7 deg) and reports `rad` after conversion;
    a 127250 heading of 1.0 rad with an unknown deviation (`0x7FFF`) keeps the deviation `Unknown`; 128267
    depth in 0.01 m; 130306 wind speed in 0.01 m/s; 60928 address claim gives the 21-bit unique number, the
    11-bit manufacturer code as `Code` and the instance bits that straddle bytes.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Generated data, one `FieldInfo` per field in a static table.** The generated `fields.rs` has about 4,200
   field rows at roughly 220 bytes of source each: about 1.1 MB of source, and a few hundred KB in the
   binary. Alternative: a compact binary blob or a `build.rs` generating at compile time. Trade-off: a blob is
   smaller but cannot be reviewed in a diff; `build.rs` makes the build depend on the vendored data. The
   checked-in file is reviewable whole, and `--check` keeps it honest. Recommendation: checked-in
   source. Cost if wrong: change the generator's output, nothing else.
2. **Quantities are `f64`, scaled by the database's resolution.** Alternative: keep integers and a scale
   factor, apply it in the typed decoders. Trade-off: one place to get scaling wrong (and tested once) against exact integers for
   fields where `f64` loses bits (64-bit counters and the ISO name, which are kept as `Code` or bytes). The
   only wide scaled fields are 129029's latitude, longitude and altitude, where `f64` keeps 1e-15 degrees.
   Recommendation: `f64` for scaled fields of any width and for fields counted in ones up to 52 bits,
   `Code`/`Bytes` beyond. Cost if wrong: a typed decoder asks for the raw integer, which `read_bits` still gives.
3. **Short payloads decode as far as they go.** Senders cut trailing fields; a decoder that refused them
   would drop real data. Alternative: reject any payload shorter than the definition. Trade-off: no wrong
   reads either way (a missing field is `Unknown`), but rejecting loses valid short messages. Recommendation:
   decode, with `Unknown`. Cost if wrong: one comparison.
4. **`MAX_REPEATS` is 255.** It is the largest count the count fields hold (8-bit), and payloads are at most 223
   bytes (SPEC-0024), so no real message repeats more than 223 times with one byte each. Capping at 255 keeps
   allocation bounded for hostile input and loses nothing. As the definitions grow the cap stays correct because
   it follows the payload limit, not a table size.
5. **Everything not fixed-layout is deferred, listed and visible** (#160, #161), not decoded approximately.
   Alternative: decode what can be read and skip the rest field by field. Trade-off: more PGNs covered sooner against
   half-decoded messages that look complete. Recommendation: whole definitions only; the header comment of
   `fields.rs` lists what is left. Cost if wrong: a later PR widens the generator.
6. **The unit table is explicit and small.** Alternative: trust the database's `PhysicalQuantity` and convert
   by quantity. Trade-off: the quantity names are fine-grained and some are missing from fields that have a unit.
   Recommendation: one table keyed by the unit string, test per unit, and a visible fallback (criterion 9).
   Cost if wrong: one more row.

## Design

No UI. API in `ingest::n2k::pgn` (`definitions`, `read_bits`, `to_si`, `decode`, `Value`, `Decoded`, `FieldInfo`);
`fields.rs` is generated and private apart from `FieldInfo` and the table.

## Budgets

None of `goals/budgets.toml` applies. Source of `fields.rs` is about 1.1 MB (Decision 1); decoding one message is a
few microseconds (to be measured with the green phase and reported in the PR).

## Tests

`n2k/pgn/tests.rs` and `n2k/pgn/decode/tests.rs` (bit extraction at every offset and length 1 to 64 against a reference written in
the test, the special values, scaling, units, matching, repeats, short payloads, the known values of criterion 15);
`tools/tests/test_gen_pgn_tables.py` (the generator on a small database, errors of criterion 3, and the
check of the checked-in file against the vendored data); fuzz target `n2k_decode`.

## Out of scope

Each item links to a deferred issue.

- Variable-length strings, key/value fields, indirect lookups, conditions: #160.
- Names for lookup values: #161.
- Typed decoders (position, heading, depth, wind, ...): #81, next specs, in groups.
- Wiring decoded PGNs into the data store: #121 (design) and the typed decoders.

## Sources

The database itself (canboat 9.2.0; legal question in SPEC-0026 Decision 6). The bit order and the
special values (unknown, out of range, reserved): the database's own `FieldTypes` descriptions. No NMEA
standard was read or copied.
