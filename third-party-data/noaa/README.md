# NOAA data (United States)

Used by SPEC-0003 cases R1 to R5 (San Francisco Bay, the Golden Gate, Drakes Bay, the
San Juan Islands, the Swinomish Channel, Deception Pass, Anacortes to Everett).

`enc-ca-coast` holds the coastal cells from the Golden Gate to Santa Barbara, for passages wider
than 3° (SPEC-0233). It leaves out the cells that `enc-ca` already holds.

The data is committed as a **dated snapshot**, so the project builds and tests offline. A GitHub
workflow makes it, because NOAA's servers are not reachable from every environment
(`.github/workflows/third-party-data.yml`, monthly or with "Run workflow"; it opens a pull request
when a file changed). Only the cells for the route areas are kept, chosen by bounding box from NOAA's own product
catalogue, because NOAA is renaming its ENC cells and a fixed list of names would break. A size limit
in `sources.json` (`max_bytes`) stops a box change from pulling in a whole state.

| Folder | Entry in `sources.json` | What | Source |
| --- | --- | --- | --- |
| `enc-wa/` | `noaa-enc-wa` | ENC cells touching the Anacortes to Everett, San Juan Islands and Tacoma Narrows boxes | `charts.noaa.gov/ENCs/` (catalogue `WA_ENCProdCat_19115.xml`) |
| `enc-ca/` | `noaa-enc-ca` | ENC cells touching the San Francisco Bay to Drakes Bay box | `charts.noaa.gov/ENCs/` (catalogue `CA_ENCProdCat_19115.xml`) |
| `tides/` | `noaa-tides` | Tidal datums and 2027 tide predictions (hourly, except Anacortes: high and low waters) for Everett 9447659, Anacortes 9448794, Friday Harbor 9449880, San Francisco 9414290 and Point Reyes 9415020; Anacortes is a subordinate station with no datums of its own, so its prediction offsets (`tidepredoffsets`, reference station and height and time differences) are kept instead; datums for Sneeoosh Point 9448576 (Skagit Bay, the nearest station with datums to the Swinomish Channel; its control station is Friday Harbor) | NOAA CO-OPS, `api.tidesandcurrents.noaa.gov` |

Each folder has a `FETCHED.json`: when it was fetched and, for each cell, its name, edition, issue
date, size and SHA-256. Quote it in any test result that depends on this data. Station numbers come
from NOAA's station pages; if one is wrong or retired the snapshot fails loudly.

Until the first snapshot is made the folders do not exist, and `verify` says so without failing.

**Refreshing:** review the diff of the workflow's pull request (new editions, new cells) and merge it. The tests read
clearances and tides from the data (SPEC-0003 criteria 25 and 26), so a newer edition should not
break them; if it does, that is the finding.

**Terms** (https://charts.noaa.gov/ENCs/ENC_Agreement.shtml, read 2026-12-20; this is a summary, not
legal advice): NOAA allows free use and redistribution of the ENC files. Copies are not official
NOAA ENCs and are not for navigation. Storing them on another server for further distribution is
discouraged, and then the agreement must be shown to everyone who reaches the files and the NOAA
website must be referenced. This repository is private and the snapshot is test data, which is why
it is kept here; **revisit before the repository goes public (issue #40).** Cite as: Office of Coast
Survey (2001), NOAA Electronic Navigational Charts (ENC), doi:10.25923/jyyk-j845.

## Tide levels and datums (for bridges charted above mean high water)

- **Predictions are metres above MLLW** (`datum=MLLW` in `sources.json`). **Datums are metres on the
  station datum**, where MLLW is not zero: Everett's MLLW is -0.08 m and Friday Harbor's is 1.174 m. The
  height of mean high water above MLLW is therefore `MHW - MLLW` (Everett 3.114 m, Friday Harbor 2.167 m,
  Sneeoosh Point 3.108 m), never `MHW` alone. Mixing the two puts a bridge clearance wrong by up to 1.2 m.
- Checked against the data: the mean of each station's predicted high waters for 2027 is within 0.02 m
  of `MHW - MLLW` (Everett, Friday Harbor, San Francisco). `tools/tests/test_third_party_data_content.py`
  keeps that true.
- **For the Swinomish Channel** the range changes along the channel. Sneeoosh Point (Skagit Bay, south end)
  has Everett's range (about 3.1 m) although NOAA names Friday Harbor as its control station;
  Friday Harbor's range is about 1 m smaller. Anacortes (north end) has predictions but no datums of its
  own (it is a subordinate station of Port Townsend, 9444900) and its predicted highs average about 2.3 m
  above MLLW. Its mean high water above MLLW is the Port Townsend one times the 0.96 height ratio in
  `9448794-anacortes-wa-tidepredoffsets.json`: 0.96 x (3.414 - 1.025) = 2.29 m, which agrees with the
  predicted highs to 0.02 m. That is why Port Townsend's datums are in `tides/`. Which station gives the water level at which bridge is a choice for the R4 test, to be made
  in the R4 implementation; the data above only rules out using Friday Harbor's datums with Everett's
  predictions, or the reverse.
