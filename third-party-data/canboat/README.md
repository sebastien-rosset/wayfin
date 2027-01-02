# canboat PGN database (NMEA 2000)

The definitions of NMEA 2000 messages (PGNs): which fields a message has, where they sit, their units,
resolutions and lookup tables. The generator `tools/gen_pgn_tables.py` reads it and writes the Rust
tables in `crates/ingest/src/n2k/` (ADR-0026, option 4). Nothing else reads this folder.

Never edit these files. What canboat lacks or has wrong goes in the project's supplement,
`data/nmea2000/supplement.json` (SPEC-0057).

| Folder | Entry in `sources.json` | What | Source |
| --- | --- | --- | --- |
| `canboat-10.2.0/` | `canboat-pgn-database` | `canboat.json` (the database as JSON, schema 2.9.0, 655 entries for 348 PGN numbers) and `LICENSE` (the project's notice) | https://github.com/canboat/canboat, tag `v10.2.0`, commit `9b9a9ae135649e9e75f165968d7df2cbd6689d84`, files `docs/canboat.json` and `LICENSE`, fetched 2027-01-02 |

**Terms.** The repository is licensed Apache-2.0 (its `LICENSE` file is the licence notice; the licence
text is at https://www.apache.org/licenses/LICENSE-2.0), which is compatible with MPL-2.0 when the
notice is kept: the generated source carries it. The project's README says the NMEA 2000 database is
copyrighted by NMEA and was built by observing networks and from public sources, and it states no separate
licence for the database. **That claim is not settled; a legal view is needed before this repository is
made public (issue #40, ADR-0026 "Open").** Until then the data and what is generated from it stay in
this private repository.

**Pinned.** canboat's own README advises pinning a release, because versions change definitions. Update
with a new tag in a pull request of its own: change the entry in `sources.json` (URL and SHA-256), the
folder name and this file, run `python3 tools/fetch_third_party_data.py fetch canboat-pgn-database`, then
`python3 tools/gen_pgn_tables.py` and review the diff of the generated tables.
