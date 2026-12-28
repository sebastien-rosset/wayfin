# S-57 object class and attribute tables (GDAL)

The catalogue that `tools/s57-status.py` counts support against: every S-57 object class and
attribute with its number and acronym. Never edit these files.

| Folder | Entry in `sources.json` | Source | Terms |
| --- | --- | --- | --- |
| `gdal-3.13.4/` | `gdal-s57-catalogue` | GDAL v3.13.4, `ogr/ogrsf_frmts/s57/data/`, fetched 2026-12-28 | MIT (`LICENSE.TXT`) |

These are GDAL's transcription, not the standard. On 2026-12-28 they were compared with IHO S-57
[Appendix A chapter 1](https://iho.int/uploads/user/pubs/standards/s-57/31ApAch1.pdf) and
[chapter 2](https://iho.int/uploads/user/pubs/standards/s-57/31ApAch2.pdf), edition 3.1: each of the
181 object classes and 196 attributes that have a code there is in these tables with the same number
and acronym. The tables also hold codes that edition 3.1 lacks (classes 161 to 163, inland ENC,
military layers). Appendix A also names 46 classes and 11 attributes without a code; they are not in
the tables and not in the report.
