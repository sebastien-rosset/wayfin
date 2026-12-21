# NOAA data (United States)

Used by SPEC-0003 cases R1 to R3, R4b and R5 (San Francisco Bay, the Golden Gate, Drakes Bay, the
San Juan Islands, the Swinomish Channel, Deception Pass, Anacortes to Everett).

The data is committed as a **dated snapshot**, so the project builds and tests offline. A GitHub
workflow makes the snapshot, because NOAA's servers are not reachable from every environment
(`.github/workflows/third-party-data.yml`, run it by hand with "Run workflow"; it pushes a branch to
review). Only the cells for the route areas are kept, chosen by bounding box from NOAA's own product
catalogue, because NOAA is renaming its ENC cells and a fixed list of names would break. A size limit
in `sources.json` (`max_bytes`) stops a box change from pulling in a whole state.

| Folder | Entry in `sources.json` | What | Source |
| --- | --- | --- | --- |
| `enc-wa/` | `noaa-enc-wa` | ENC cells touching the Anacortes to Everett and San Juan Islands boxes | `charts.noaa.gov/ENCs/` (catalogue `WA_ENCProdCat_19115.xml`) |
| `enc-ca/` | `noaa-enc-ca` | ENC cells touching the San Francisco Bay to Drakes Bay box | `charts.noaa.gov/ENCs/` (catalogue `CA_ENCProdCat_19115.xml`) |
| `tides/` | `noaa-tides` | Tidal datums and 2027 tide predictions (hourly, except Anacortes: high and low waters) for Everett 9447659, Anacortes 9448794, Friday Harbor 9449880, San Francisco 9414290 and Point Reyes 9415020; Anacortes is a subordinate station with no datums of its own, so its prediction offsets (`tidepredoffsets`, reference station and height and time differences) are kept instead; datums for Sneeoosh Point 9448576 (Skagit Bay, the nearest station with datums to the Swinomish Channel; its control station is Friday Harbor) | NOAA CO-OPS, `api.tidesandcurrents.noaa.gov` |

Each folder has a `FETCHED.json`: when it was fetched and, for each cell, its name, edition, issue
date, size and SHA-256. Quote it in any test result that depends on this data. Station numbers come
from NOAA's station pages; if one is wrong or retired the snapshot fails loudly.

Until the first snapshot is made the folders do not exist, and `verify` says so without failing.

**Refreshing:** run the workflow, review the diff (new editions, new cells), commit. The tests read
clearances and tides from the data (SPEC-0003 criteria 25 and 26), so a newer edition should not
break them; if it does, that is the finding.

**Terms** (https://charts.noaa.gov/ENCs/ENC_Agreement.shtml, read 2026-12-20; this is a summary, not
legal advice): NOAA allows free use and redistribution of the ENC files. Copies are not official
NOAA ENCs and are not for navigation. Storing them on another server for further distribution is
discouraged, and then the agreement must be shown to everyone who reaches the files and the NOAA
website must be referenced. This repository is private and the snapshot is test data, which is why
it is kept here; **revisit before the repository goes public (issue #40).** Cite as: Office of Coast
Survey (2001), NOAA Electronic Navigational Charts (ENC), doi:10.25923/jyyk-j845.
