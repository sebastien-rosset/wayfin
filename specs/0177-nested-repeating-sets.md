# SPEC-0177: repeating sets inside repeating sets

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026, ADR-0023
- **Issue:** #681
- **Builds on:** SPEC-0027 (field tables), SPEC-0128 (generated messages), SPEC-0149 (writing payloads)

## User story

As a developer of a client of the library, I want the database table dumps a B&G processor broadcasts to
be read as their tables and records, so that the correction tables on the boat's network are not opaque
bytes.

## Coverage goal

The six definitions of canboat 10.1.0 with a repeating set inside another:
`navicoUdbDatabaseTableDump11` to `15` and `18` (PGN 130822). Each dump is a list of tables. A table is a
count followed by that many records, and a record is a length byte and a 32-bit number. A client reads
them through `ingest::n2k::pgn::decode` and the generated messages, and writes them with
`ingest::n2k::pgn::encode`. Nothing reaches the data store.

## Acceptance criteria

1. **Generated.** A definition whose second repeating set names the first as its parent has a field table
   and a message, and is no longer listed as left out. The generator fails when the inner set is not the
   end of the outer one, or when it has no count field before it in the outer set. The two independent
   sets of a group function (PGN 126208) are read as before.
2. **Reading.** `decode` gives every table in order. A field of a table has the table's index in
   `repetition`; a field of a record also has the record's index in that table in `inner`. `inner` is 0
   for every other field.
3. **A cut payload.** A record cut by the end of the payload is not returned, and nothing after it is
   read. The records before it and their table's count are returned, so a count can be larger than the
   number of records. A count that is cut, or says "not available", ends the walk and is not returned.
4. **Limits.** At most `MAX_REPEATS` tables, and `MAX_REPEATS` records in a table. A table with more
   records than that ends the walk after them, because where the next table starts is not read.
5. **Messages.** Each of the six messages holds its tables, and each table its count and records.
6. **Writing.** `encode` takes values with `repetition` and `inner`, and writes payloads that decode to
   them. A table's count is the number of its records; it need not be given, and any other count is
   refused. A table or a record left out between two others is refused.
7. **Recordings.** Every table dump in the public recordings decodes, and the values of a recorded table
   are the ones its bytes state.
8. **Never panics.** The `n2k_decode` and `n2k_typed` fuzz targets reach the six definitions with any
   payload.
9. **Nothing else changes.** Every other definition decodes and is written as before.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **How a field says where it is.** A second index, `inner`, beside `repetition`. Alternative: a list of
   indices of any depth. Trade-off: the list allocates for every field of every message, and canboat has
   one level of nesting. Recommendation: the second index. If wrong: change two public structs.
2. **Writing as well as reading.** Nothing in the project sends a table dump. Alternative: `encode`
   refuses these six as unsupported, about 40 lines less. Recommendation: write them, so that every
   definition that is read can still be written (SPEC-0149 criterion 1).
3. **A cut table keeps its records.** 9 of the 126 tables in the public recordings are cut by the sender.
   Alternative: drop a cut table whole. Recommendation: keep the whole records; the count shows that some
   are missing.
4. **The length byte of a record is not judged.** canboat states a 32-bit number after it, and all 1125
   recorded records say 4. Alternative: stop at any other length. Recommendation: read as canboat says.
   If wrong: a device with another record length would be read as wrong numbers, which reach no store.

## Design

No UI. A `Repeat` can hold one inner set. The reader walks a payload with such a definition table by
table.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `tools/tests/test_gen_pgn_nested.py` | unit |
| 2, 3, 4, 7 | `crates/ingest/tests/nested_sets.rs` | unit, replay |
| 5, 6 | `crates/ingest/tests/nested_sets.rs`, `n2k::pgn::encode::tests` | unit |
| 8 | `crates/ingest/fuzz/fuzz_targets/n2k_decode.rs`, `n2k_typed.rs` | fuzz |
| 9 | the existing behaviour locks | replay |

## Out of scope

- What the tables mean, and any use of them: #492.
- A third level of nesting: canboat has none, and the generator fails on one.

## Sources

- canboat 10.1.0, `docs/canboat.json` (Apache-2.0): the layout of the six definitions.
- The public recordings in `third-party-data/nmea2000/`: the record lengths and cut tables.
