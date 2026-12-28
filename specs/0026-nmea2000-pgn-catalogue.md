# SPEC-0026: NMEA 2000: the PGN catalogue from the vendored canboat database

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026 (option 4)

## User story

As the code that reads NMEA 2000 messages, I want a table of every PGN the vendored definitions know,
built from those definitions by a script and not typed by hand, so that I can tell whether a PGN is a
fast packet (the assembler of SPEC-0024 needs it), what it is called and how long it is, and so that
the decoders of #81 start from the same data.

## Coverage goal

Part of #81. This spec does the first layer of ADR-0026, option 4: the definitions are pinned and
vendored, a script in `tools/` generates Rust from them, the generated source is checked in, and a
test fails when it differs from what the script makes. What is generated here is the **catalogue**:
one row per message definition (646 rows for 346 PGN numbers in canboat 10.1.0): number, id, description,
how it is sent (single frame, fast packet, ISO transport), priority and length. The **fields** of each
PGN (bit positions, units, resolutions, lookups) and their decoding are the next spec (SPEC-0027): tracked
on #81.

## Acceptance criteria

### Data and generator

1. canboat 10.1.0's `docs/canboat.json` and `LICENSE` are in `third-party-data/canboat/canboat-10.1.0/`,
   pinned by URL (tag `v10.1.0`) and SHA-256 in `third-party-data/sources.json`, with a folder README
   that gives the source, the terms and the open legal question (ADR-0026 "Open").
   `fetch_third_party_data.py verify` passes.
2. `tools/gen_pgn_tables.py` reads that file and writes `crates/ingest/src/n2k/pgn/catalogue.rs`;
   `--check` writes nothing and fails when the file on disk differs from what it would write. The
   output is the same for the same input (sorted by PGN, then in the database's order; no dates).
3. The generated file begins with a notice: generated, not to be edited, the database's name, version and
   SHA-256, and the Apache-2.0 notice that canboat's `LICENSE` asks to be kept.
4. The generator skips the eight **fallback** definitions (they describe a range of numbers, not a
   PGN), fails if one is missing or its type differs from the range table of criterion 8, and fails
   on a definition type it does not know (so a new canboat release is looked at, not guessed at).
5. A test fails when the checked-in file differs from the generator's output for the vendored data
   (`tools/tests`, run by `mise run check`).

### Catalogue (`ingest::n2k::pgn`)

6. `entries()` lists every row, sorted by PGN; `lookup(pgn)` gives the rows with that number (several for
   the manufacturer-specific numbers and for 126208's seven group functions), or none.
   `DATABASE_VERSION` is `"10.1.0"`.
7. A row has `pgn`, `id`, `description`, `transmission` (`Single`, `Fast` or `Iso`), `priority`,
   `length` (fixed bytes) and `min_length` (when the length varies), and `complete` (the database says the
   definition has every field). Values are as in the database: 129025 is `positionRapidUpdate`,
   "Position, Rapid Update", single frame, priority 2, 8 bytes; 129029 is `gnssPositionData`, fast packet,
   priority 3, at least 43 bytes.
8. `transmission(pgn)` is the row's when the number has rows, and otherwise comes from the number's
   range: 59392 to 65535 (`0xE800` to `0xFFFF`: ISO and proprietary single-frame ranges) is `Single`;
   126208 to 126975 and 130816 to 131071 are `Fast`; 126976 to 130815 (standardised numbers, single
   or fast one by one) and everything outside those are unknown, `None`.
9. `is_fast(pgn)` is true exactly when `transmission(pgn)` is `Some(Fast)`; an unknown number is
   not fast (Decision 2). It has the signature the assembler and the reader take (`fn(u32) -> bool`).
10. **Consistency of the data** (tests on the generated table): every row's PGN is at most `0x3FFFF`; the
    PGNs of addressed groups (PDU format below 240) have a zero low byte; every `Fast` row is
    126208 or above; no row is a fallback; the table has no row without an `id` or a `description`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Catalogue now, fields in the next spec.** Alternative: generate the full field tables here. Trade-off:
   the fields are ~5,200 definitions with units, ranges, lookups and 13 field types, and they need a
   decoder to be tested at all; the catalogue is 632 rows that fix the assembler's open input today and can
   be reviewed whole. Recommendation: catalogue first. Cost if wrong: none; the generator grows.
2. **An unknown number is not a fast packet.** Numbers from 126976 to 130815 not in the table could be
   either; the others are known by range. Alternative: treat them as fast. Trade-off: a wrong "fast"
   makes the assembler hold a single frame waiting for a counter that never comes and reject it as
   invalid; a wrong "not fast" delivers the first frame of a fast packet as a short message that no decoder
   reads, since there is no definition for it. Neither can be decoded; "not fast" loses less and costs no
   memory. Recommendation: not fast. Cost if wrong: one `unwrap_or`.
3. **The ranges are written by hand, and the generator checks them against canboat's fallbacks.** The
   ranges follow the structure of the identifier (SPEC-0024) and the reserved ranges the database's
   eight fallback rows name. Alternative: generate them from the fallback rows' ids, which are
   concatenated hex numbers (`0x1ed000x1ee00`) that cannot be split without guessing. Recommendation:
   hand-written, with the check of criterion 4. Cost if wrong: a table edit.
4. **The generated file is checked in and formatted by the script, not by `rustfmt`** (`#[rustfmt::skip]`
   on the table), so `cargo fmt --check` cannot disagree with `--check`. Alternative: run `rustfmt` in the
   generator. Trade-off: needs `rustfmt` in every environment that runs the tool tests. Recommendation: skip
   attribute and a simple fixed layout. Cost if wrong: one line.
5. **`Iso` is its own transmission kind.** PGN 65240 (ISO commanded address) is sent with the ISO 11783
   transport protocol (the database's type `ISO`), not as a fast packet, and the assembler cannot join
   it. Alternative: call it `Single`. Trade-off: that would make the reader deliver its frames as
   messages of 8 bytes. Recommendation: its own kind, not assembled, listed on #82. Cost if wrong: an enum arm.
6. **The legal question stays open and is flagged here too.** ADR-0026 records that canboat's README says
   NMEA holds the copyright on the database it was built from, and states no licence for the database. The
   repository is private; the folder README and `third-party-data/README.md` say it must be settled before
   it is public (#40). I did not weaken the rule by treating the Apache-2.0 repository licence as the
   answer. What happens if no one answers: the work continues and the data can be replaced or removed
   before release (the generator and the tables go with it).
7. **canboat 9.2.0, the latest release when this was written** (the tag list on 2026-12-21). Alternative: the
   development head. Trade-off: the project says definitions change between versions; a tag is what
   it advises pinning. Recommendation: the tag, updated in a pull request of its own. Cost if wrong: a
   regeneration and a review of its diff.

## Design

No UI. The hand-written API is `ingest::n2k::pgn`; the table is `ingest::n2k::pgn::catalogue`
(generated, not public). The generator is `tools/gen_pgn_tables.py`.

## Budgets

None of `goals/budgets.toml` applies. The generated table is about 632 rows of static data.

## Tests

`n2k/pgn/tests.rs` (the API, with values read from the vendored file by hand for ten PGNs, and the data
consistency checks) and `tools/tests/test_gen_pgn_tables.py` (the generator on a small database, and
the check of the checked-in file against the vendored data).

## Out of scope

Each item links to a deferred issue; none is dropped.

- The fields, their decoding and the typed decoders of each PGN: #81 (SPEC-0027 and after).
- The ISO transport protocol's reassembly: #82.
- A legal view on the database: ADR-0026 "Open" and #40.

## Sources

The database itself (canboat 9.2.0, Apache-2.0 repository; NMEA's claim recorded in Decision 6). The
ranges: the identifier layout of SPEC-0024 and the fallback rows of the database.
