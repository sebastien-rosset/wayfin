# NOAA data (United States)

Used by SPEC-0003 cases R1 to R3, R4b and R5 (San Francisco Bay, the Golden Gate, Drakes Bay, the
San Juan Islands, the Swinomish Channel, Deception Pass, Anacortes to Everett).

**Nothing from NOAA is committed here.** The data is downloaded when it is needed, by
`python3 tools/fetch_third_party_data.py fetch --live-only`, into `third-party-data/.cache/` (ignored
by git). The GitHub workflow `third-party-data.yml` does the same on a runner every night, and keeps
the result as a build artifact for the nightly tests. Reasons:

- NOAA's user agreement allows redistribution but discourages copying the charts to another server
  for further distribution, and asks that anyone reaching the copy sees the agreement and the NOAA
  website is referenced. Not keeping a copy in this repository avoids that question.
- NOAA publishes new editions every week and is rescheming its ENC cells, so a committed copy would
  be stale within days and cell names change. The tests read clearances and tides from the data
  (SPEC-0003 criteria 25 and 26), so they do not depend on one edition.

| Entry in `sources.json` | What | Source |
| --- | --- | --- |
| `noaa-enc-wa` | All NOAA ENC cells for Washington (S-57, about 40 MB) | `charts.noaa.gov/ENCs/WA_ENCs.zip` |
| `noaa-enc-ca` | All NOAA ENC cells for California (S-57, about 50 MB) | `charts.noaa.gov/ENCs/CA_ENCs.zip` |
| `noaa-tides` | Tidal datums and hourly tide predictions for 2027 at Everett (9447659), Anacortes (9448794), Friday Harbor (9449880), San Francisco (9414290) and Point Reyes (9415020) | NOAA CO-OPS (`api.tidesandcurrents.noaa.gov`) |

Each fetched folder has a `FETCHED.json`: the URL, SHA-256, size and `Last-Modified` of every file,
and the fetch time. Quote it in any test result that depends on this data. Station numbers come from
NOAA's station pages; if one is wrong or retired, the fetch fails loudly.

Cite as: Office of Coast Survey (2001), NOAA Electronic Navigational Charts (ENC),
doi:10.25923/jyyk-j845. Terms: https://charts.noaa.gov/ENCs/ENC_Agreement.shtml (checked
2026-12-20; paraphrased above, read it before relying on the summary). Redistributed copies are not
official NOAA ENCs and are not for navigation.
