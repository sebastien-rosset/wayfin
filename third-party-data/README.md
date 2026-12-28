# Third-party data for development and tests

**This repository is private.** The folders here hold chart data, portrayal catalogues and
symbols that other organisations publish under their own terms. They are **not** covered by the
repository's MPL-2.0 licence, and some of those terms do not allow redistribution.

**Before this repository is made public (or any of its contents is released), revisit this folder**
(issue #40): for each source below, either get permission, replace the files with a script that
fetches them, or remove them, and remove them from the git history too (not only from the latest
commit). Release bundles never include this folder.

| Folder | What | Terms | Status |
| --- | --- | --- | --- |
| `iho/` | S-101 portrayal catalogue, S-52 Annex A:100 presentation library, symbols | IHO copyright notice: written permission needed; cost-recovery distribution for general information only (issue #25, ADR-0011) | permission not requested yet; kept private on purpose |
| `noaa/` | US ENCs and tide data for SPEC-0003 R1 to R5 | US government publication; terms summarised in `noaa/README.md`; revisit before going public (issue #40) | committed snapshot, refreshed by the workflow |
| `canboat/` | The NMEA 2000 PGN database (canboat 10.1.0), source of the generated PGN tables (ADR-0026) | Apache-2.0 repository; NMEA claims copyright on the database content, no separate licence stated; see `canboat/README.md` (issue #40, ADR-0026 "Open") | pinned file, fetched by `tools/fetch_third_party_data.py` |
| `nmea2000/` | Public NMEA 2000 recordings from five projects, run through the decoders | Apache-2.0, MIT, and CC BY-SA 3.0 (OpenSkipper); see `nmea2000/README.md` | pinned commits, fetched by `tools/fetch_third_party_data.py` |
| `gpsd/` | Recorded NMEA 0183 and AIS logs from gpsd, run through the decoders | BSD-2-Clause; see `gpsd/README.md` | pinned commit, fetched by `tools/fetch_third_party_data.py` |
| `gdal-s57/` | S-57 object class and attribute tables | MIT; see `gdal-s57/README.md` | pinned release, fetched by `tools/fetch_third_party_data.py` |

## Rules

- Each folder has a `README.md` saying where the files came from, the date, the edition or
  version, and the terms; keep it up to date when you add or replace files.
- Nothing in here is edited by hand. Replace a file only with a newer copy from the source.
- Files stay under 50 MB each (GitHub refuses 100 MB). Larger data goes through Git LFS, decided
  when needed, or stays outside the repository and is fetched.
- Code never depends on this folder directly: it takes a path (the portrayal engine reads
  catalogues from a path, ADR-0011), so the data can move without code changes.
- Tests that need data in a folder that is empty skip, saying which file is missing; they do not
  fail, so a fresh clone still builds and tests.

## Reproducing and updating the data

`sources.json` pins every folder that comes from a git repository or a download: URL, tag, exact
commit and a SHA-256 of the folder's names and bytes. `tools/fetch_third_party_data.py` uses it:

```sh
python3 tools/fetch_third_party_data.py verify            # offline: folders match the manifest
python3 tools/fetch_third_party_data.py fetch [id ...]    # recreate a folder from its pinned commit
python3 tools/fetch_third_party_data.py update ID --ref REF   # move a git source to a newer tag
python3 tools/fetch_third_party_data.py snapshot [--dry-run]  # refresh NOAA snapshots (the workflow does this)
```

A fetch is deterministic: it downloads the pinned commit and fails if the result does not match the
hash. An update is never silent. It rewrites the manifest and the folder, and the diff is reviewed
in a pull request, together with the edition and date in the folder's README. Files under
`third-party-data/` are stored byte for byte (`.gitattributes`), so the hashes hold on every
platform.

**Snapshots** (NOAA) change under us every week, so they have no fixed commit to pin. The workflow
`third-party-data.yml` downloads the current files, keeps the cells for the route areas and pushes the
result as a branch for review; `verify` then checks the committed folder like any other, and
`snapshot --dry-run` reports what would be selected without writing anything. `fetch` never touches
a snapshot. See `noaa/README.md`.
