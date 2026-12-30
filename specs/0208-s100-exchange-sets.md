# SPEC-0208: S-101 exchange sets

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0023, ADR-0033
- **Issues:** #817 (tracker #715). Builds on SPEC-0187, SPEC-0198, SPEC-0201 and SPEC-0207.

## User story

As a skipper whose hydrographic office publishes S-101 charts, I want to add its exchange sets and
updates as I add S-57 ones.

## What this is

The compiler takes an S-100 exchange set, found by its `CATALOG.XML` in the folder or in its
`S100_ROOT`, wherever it takes an S-57 one. `add_set` of SPEC-0198 therefore does too, and its
outcomes, its behind marks and the store are the same. A combined set, with `ENC_ROOT` and
`S100_ROOT`, has both compiled.

## Sources

IHO [S-100 edition 5.2.0](https://iho.int/uploads/user/pubs/standards/s-100/S-100_5.2.0_Final_Clean.pdf),
Part 17 (the exchange catalogue), and the IHO S-101 test exchange sets. For ZIP64, PKWARE's
[APPNOTE](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT), sections 4.3.14, 4.3.15 and
4.5.3.

## Reading the catalogue

Of each dataset: its file, product, issue date, whether it is compressed or protected, and whether
its purpose is cancellation. Of each support file: its file. Signatures are read as SPEC-0213 says. A flag that is
not plainly false is true. A document type declaration refuses the catalogue.

## Cells

- A dataset of S-101 is a cell, named by its file without the extension, with its updates.
- A file that the catalogue marks as compressed is a ZIP archive of that one file, under DEFLATE
  (S-100 Part 15, clause 15-5.2), and is unpacked and then read like any other.
- Another product, an encrypted base cell, a compressed one that does not unpack, or a cancellation
  without a date is refused, with the reason.
- An encrypted update, or one that does not unpack, counts as missing, so the cell is behind.
- A cancellation listed in the catalogue, with or without a file, removes the cell issued up to that
  day, as an S-57 cancellation does, whatever else the set says of the cell. A cancellation update
  file removes only the cell it names.
- A protected support file, or one that does not unpack, is not kept.
- Support files that features name are kept with the cell.

## Acceptance criteria

1. **Given** a catalogue, **then** its datasets and support files are read as above.
2. **Given** a catalogue that is cut, has a document type, is not a catalogue or is too large,
   **then** it is refused; **given** any bytes, **then** there is no panic.
3. **Given** a set of base cells and updates, or of updates for stored cells, **then** the store holds
   each as updated.
4. **Given** a cell that cannot be read for a reason above, **then** it is refused with that reason
   and the stored one is marked behind.
5. **Given** an update that cannot be read, **then** the cell is added and behind.
6. **Given** a cancellation, **then** the cell is removed.
7. **Given** the IHO test exchange sets, **then** every dataset is added and can be queried.
8. **Given** compressed cells, updates and support files, **then** they are added as uncompressed
   ones are.
9. **Given** an archive that is not one file under DEFLATE or stored, that is encrypted, cut short or
   wrong by its checksum, or that unpacks to more than the file may be, **then** it does not unpack,
   and no more than that is held. Any bytes: no panic.
10. **Given** updates of a cell that together come to more than a file may be, **then** each that
    would take them over it counts as missing.
11. **Given** an archive in the ZIP64 form, as `zip -fz` writes one, **then** it unpacks as any other;
    **given** a ZIP64 record or field that it points to and lacks, or that is out of range, **then**
    it does not unpack.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **One operation for both kinds of set.** Alternative: a separate `add` for S-100. A client would
   have to know which it has. Recommended; if wrong, an operation is added to `engine-api`.
2. **Signatures** are checked as SPEC-0213 says.
3. **Other products are reported as refused**, not passed over, so that nothing is left out silently.
   A set that mixes products is reported as partly failed. Recommended; if wrong, the other
   products get their own outcome.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 2 | `chart-compiler::s100::catalogue::tests`; fuzz `s100_catalogue` | unit, fuzz |
| 3 to 6 | `chart-compiler::compile::tests::s100` | unit, on sets built in the test |
| 7 | `crates/chart-compiler/tests/s101.rs` | integration |
| 8 | `chart-compiler::compile::tests::s100` | unit, on sets built in the test |
| 9, 11 | `chart-compiler::s100::archive::tests`; fuzz `s100_archive` | unit, fuzz |

## Out of scope

- Digital signatures: SPEC-0213. Encrypted datasets: #714.
- Other S-100 products.
