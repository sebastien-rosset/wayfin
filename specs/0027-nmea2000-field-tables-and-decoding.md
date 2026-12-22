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

- 531 of the 632 definitions (297 of 346 PGN numbers, 4,172 fields) have fields of fixed bit length and
  a plain type: `NUMBER`, `LOOKUP`, `RESERVED`, `SPARE`, `BINARY`, `STRING_FIX`, `TIME`, `DATE`,
  `MMSI`, `DURATION`, `FLOAT`, `PGN`, `ADDRESS`, `BITLOOKUP`, `ISO_NAME`, `DECIMAL`.
- The other 101 definitions (variable-length strings, the key/value family, indirect lookups,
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
   `offset` (the database's `Offset`, often 0), `unit` (`&'static str`, empty when none) and `match_value`
   (the value a field must have for this definition to be the right one, from the database's `Match`).
3. The generator fails, naming the PGN and field, on a field type it does not know, a bit length of 0 or
   one that would end past the definition's length, a field that overlaps the previous one, and a
   resolution that is not a finite positive number. It lists the definitions it left out, by number and
   reason, in a comment at the top of the file, so the gap is visible in review.
4. Repeating field sets (20 of the 531 definitions) are written with the first field and size of the set
   and the field that holds the count, as the database gives them.

### Reading (`ingest::n2k::pgn`)

5. `definitions(pgn)` returns the fixed-layout definitions with that number (several for the
   manufacturer-specific numbers and for 126208's group functions); `Definition { info: &PgnInfo, fields:
   &[FieldInfo], repeat: Option<Repeat> }`.
6. `read(field, payload) -> Raw` extracts the field's bits as an unsigned or two's-complement signed
   integer according to `signed`, for lengths 1 to 64, at any bit offset. A field that runs past the end of
   the payload is `Raw::Absent` (never a panic, never a read past the slice).
7. `Value` is what a reader of the data uses: `Number(f64)` (raw x resolution + offset, in the database's unit),
   `Lookup(u64)`, `Bytes(&[u8])` (BINARY, STRING_FIX, ISO_NAME kept as bytes), `Text(String)` (STRING_FIX with trailing 0xFF, `@` and NUL
   padding removed, invalid UTF-8 replaced), `Unknown`, `OutOfRange`, `Reserved`. A field is `Unknown`
   when its bits are the database's `UnknownValue` for fields of two bits or more, as the encoding rules
   of the database say; likewise `OutOfRange` and `Reserved` (the values just below). A one-bit field is
   never unknown.
8. `RESERVED` and `SPARE` fields are not values: `decode` skips them.
9. Units are converted to SI where the database's unit is not SI (degrees to radians, knots to metres per
   second, and so on) in one table in `pgn.rs`, with a test for each unit the fixed-layout fields use (the generator
   lists them). Values in a unit the table does not know stay in the database's unit and carry that unit's
   name, so nothing is silently wrong (`unit` on the result).
10. `decode(pgn, payload) -> Option<Decoded>` picks the definition whose `match_value` fields all equal the
    payload's (for example 126208's group function code), reads each field and returns `Decoded { info,
    fields: Vec<(&FieldInfo, Value)> }`. A payload shorter than the definition's `min_length` (or
    `length`) is decoded as far as it goes, with the missing fields `Unknown`, because senders cut trailing
    fields; a longer one is decoded and the extra bytes ignored.
11. Repeating sets are expanded: each repetition's fields appear in order, up to the count field's value and
    the payload's length, and never more than `MAX_REPEATS` (Decision 4).
12. `decode` returns `None` for a number with no definition and for a definition the generator left out
    (the reader can tell the two apart with `definitions` and `lookup`).

### Safety

13. `decode` never panics on any payload (a fuzz target `n2k_decode` feeds arbitrary PGN numbers and
    payloads, and runs `decode` on the lot).
14. No stale value shown as live: `decode` takes no time and keeps no state. The message's own time stays on
    `Message.time` (SPEC-0024).
15. Known values, read by hand from the vendored data: 129025 with latitude 37.6 deg and longitude
    -122.5 deg encodes and decodes within the resolution (1e-7 deg); a 127250 heading of 1.0 rad with the
    unknown deviation stays `Unknown`; 128267 depth in 0.01 m; 130306 wind speed in 0.01 m/s;
    60928 address claim has a 64-bit name that is kept as bytes.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Generated data, one `FieldInfo` per field in a static table.** The generated `fields.rs` has about 4,200
   field rows at roughly 170 bytes of source each: about 700 KB of source, and a few hundred KB in the
   binary. Alternative: a compact binary blob or a `build.rs` generating at compile time. Trade-off: a blob is
   smaller but cannot be reviewed in a diff; `build.rs` makes the build depend on the vendored data. The
   checked-in file is reviewable whole, and `--check` keeps it honest. Recommendation: checked-in
   source. Cost if wrong: change the generator's output, nothing else.
2. **Values are `f64`, scaled by the database's resolution.** Alternative: keep integers and a scale
   factor, apply it in the typed decoders. Trade-off: one place to get scaling wrong (and tested once) against exact integers for
   fields where `f64` loses bits (64-bit numbers above 2^53: only counters and the ISO name, which are kept
   as integers and bytes, not as `Number`). Recommendation: `f64` for fields up to 52 bits, `Lookup`/`Bytes`
   beyond. Cost if wrong: a typed decoder asks for the raw integer, which `read` still gives.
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

No UI. API in `ingest::n2k::pgn` (`definitions`, `read`, `decode`, `Value`, `Decoded`, `FieldInfo`);
`fields.rs` is generated and private apart from `FieldInfo` and the table.

## Budgets

None of `goals/budgets.toml` applies. Source of `fields.rs` is about 700 KB (Decision 1); decoding one message is a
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
