# ECMWF answers, cut down

From ECMWF's open data on Google Cloud (CC BY 4.0, www.ecmwf.int), run 2026-12-30 12 UTC, IFS and AIFS,
forecast hours 0, 6 and 12. The index lines are as recorded, but for `_offset` and `_length`. Each field
keeps its recorded identification and product sections; its grid is cut to 46°N to 50°N, 127°W to 121°W,
and its values are made up (`base + rows from the south + columns`), repacked with simple packing. The cloud and precipitation fields were added the same way on 2027-01-01
(SPEC-0305), at the end of each file and index. The cloud layers and the type (snow) were added likewise on
2027-01-02 (SPEC-0355).
