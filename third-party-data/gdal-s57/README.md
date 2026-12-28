# S-57 object class and attribute tables (GDAL)

The catalogue that `tools/s57-status.py` counts support against: every S-57 object class and
attribute with its number and acronym. Never edit these files.

| Folder | Entry in `sources.json` | Source | Terms |
| --- | --- | --- | --- |
| `gdal-3.13.4/` | `gdal-s57-catalogue` | GDAL v3.13.4, `ogr/ogrsf_frmts/s57/data/`, fetched 2026-12-28 | MIT (`LICENSE.TXT`) |

These are GDAL's transcription, not the standard. It has 180 codes below 500 (edition 3.1's
classes and a few later ones) and further codes from 500 up (inland ENC and additional military layers). It
has not been checked against IHO S-57 Appendix A.
