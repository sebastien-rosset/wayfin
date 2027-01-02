# SPEC-0257: tide stations worldwide from Open Waters

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0038
- **Issues:** #1139 (tracker #988).

## User story

As a skipper or racer away from US waters, I want tide stations there, so that I have heights with no
connection.

## What this is

Open Waters publishes a database of tide stations as one file (`.tcdb`, FlatBuffers), mostly from
TICON-4. A person asks for an area, from that database: the engine fetches its current release, or
reads a file the person has, and keeps the stations of the area in the store of SPEC-0256.

Kept: tide stations with constants of their own that the database itself accepts, whose licence
allows commercial use. Left out: NOAA's (SPEC-0256 fetches them from NOAA), current stations,
subordinate stations and stations without constants.

Each kept station says its datum (the database's chart datum for it, often LAT) and the credit its
licence requires. Constituents beyond SPEC-0255's are predicted from the lines the file defines
(Doodson numbers, a phase and the constituents whose nodal corrections they take). The nodal
corrections are Schureman's for every station, though a source may name another set (#1145).

## Acceptance criteria

1. **Given** a database file and an area, **then** the stations of the area that the rules above keep
   are stored, each with its datum and attribution, and predicted above that datum.
2. **Given** a station's constituent beyond SPEC-0255's 37, **then** it is part of the prediction, by
   the file's definition.
3. **Given** the constants of the Seattle gauge from TICON-4, **then** heights agree with NOAA's
   predictions for Seattle within 10 cm.
4. **Given** bytes that are not such a file, one that ends early, one with far more entries than a
   database, or one of a newer format, **then** it is refused and nothing is kept. The reader never panics, and has a fuzz target.
5. **Given** the download, **then** the current beta release is read from the npm registry, whose
   package holds the file; the caller is told and may stop it.
6. **Given** the tool, **then** `tide download ... --source openwaters` and `tide import FILE` do the
   above, and `tide stations` and `tide at` say the datum and the credit.

7. **Given** a download of an area whose release the registry still lists as the one last imported
   for that area, **then** only the list of releases is fetched and the answer says that nothing is
   new. Removing any station forgets what was imported.
8. **Given** a download that names no source, **then** NOAA's stations of the area are fetched
   (SPEC-0256), and the database's too where NOAA has no tide station there: NOAA lists current
   stations in Canadian waters, which give no heights. The database holds none of NOAA's stations,
   so the two never give one station twice.

## Tests

`crates/engine/src/tides/testdata` (two real stations).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3 | `engine::tides::tests::stations_of_an_open_waters_file_are_kept_and_predicted` | integration |
| 4 | `engine::tides::tests::a_file_that_is_not_the_database_is_refused`, fuzz `tcdb_tides` | integration, fuzz |
| 5, 7 | `engine::tides::tests::the_database_is_downloaded_from_the_registry` | integration |
| 6 | `cli/tests/tide.rs::a_database_file_is_imported_and_read` | integration |
| 8 | `engine::tides::tests::with_no_source_named_noaa_is_used_where_it_has_stations_and_the_database_elsewhere` | integration |
| 2 | `envstore/tests/tides.rs::a_defined_line_is_predicted_as_the_one_it_names` | integration |
| 2, 4 | `engine::tides::openwaters::tests::a_line_made_of_lines_adds_their_arguments_and_takes_their_corrections` | unit |

## Out of scope

- Foreman's and IHO's nodal corrections (Kartverket's 33 stations name Foreman's): #1145.
- Non-commercial stations, CHS stations (they hold no constants) and subordinate stations: #1342.
- Both sources at once for an area that NOAA covers in part: name `openwaters` for the rest.
