# Reference data for SPEC-0004

Reference values for the geodesy acceptance tests (`../reference.rs`), produced by GeographicLib
(ADR-0022). Do not edit the CSV files by hand: change `generate.py` and regenerate.

## Tools and versions

| Tool | Version | Used for |
| --- | --- | --- |
| `GeodSolve` | GeographicLib 2.3 | geodesic inverse and direct |
| `RhumbSolve` | GeographicLib 2.3 | rhumb line inverse and direct, points along rhumb lines |
| Python `geographiclib` | 2.1 | points along geodesics, perpendicular offsets and the intercept iteration for legs (GeodSolve has no intercept) |
| Python | 3.13 | runs `generate.py` |

The script checks the GeographicLib versions and stops if they differ. Random cases use
`random.Random` with the fixed seed `20261220` (geodesics), `20261221` (rhumb lines) and
`20261222` (legs). Running the script twice gives byte-identical files.

## Regenerate

```sh
pip install geographiclib==2.1        # GeodSolve and RhumbSolve 2.3 must be on PATH
python3 crates/geodesy/tests/data/generate.py
```

The exact tool commands are (one query per input line, all lines of a file in one run):

```sh
GeodSolve -i -p 10    # lat1 lon1 lat2 lon2 -> azi1 azi2 s12
GeodSolve -p 10       # lat1 lon1 azi1 s12  -> lat2 lon2 azi2
RhumbSolve -i -p 10   # lat1 lon1 lat2 lon2 -> azi12 s12 S12
RhumbSolve -p 10      # lat1 lon1 azi12 s12 -> lat2 lon2 S12
```

`-p 10` prints lengths to 1e-10 m and angles to 1e-15 degrees. The default series algorithms
are used (not `-E`); for WGS84 they are accurate to about 15 nm. Input positions are written with
12 decimals of a degree (about 0.1 µm), so the tests read exactly the same numbers the tools read.

## Files

All angles are in degrees and all lengths in metres, as GeographicLib reads and writes them; the
tests convert them into the crate's unit types. Lines starting with `#` are comments; the first
other line is the header.

| File | Rows | Criterion | Columns |
| --- | --- | --- | --- |
| `geodesic_inverse.csv` | 824 | 1 | `case,lat1,lon1,lat2,lon2,azi1,azi2,s12` |
| `geodesic_direct.csv` | 824 | 2 | `case,lat1,lon1,azi1,s12,lat2,lon2,azi2` |
| `rhumb_line_inverse.csv` | 363 | 3 | `case,lat1,lon1,lat2,lon2,azi12,s12` |
| `rhumb_line_direct.csv` | 363 | 3 | `case,lat1,lon1,azi12,s12,lat2,lon2,source` |
| `legs.csv` | 450 | 7, 8 | `case,kind,lat1,lon1,lat2,lon2,plat,plon,cross_track,along_track,segment_distance,closest_lat,closest_lon` |

### Geodesic cases (`geodesic_inverse.csv`, `geodesic_direct.csv`)

- `random` (400): both points uniform on the sphere.
- `short` (100): 1 cm to 10 m apart.
- `long` (100): 10,000 km to 20,000 km along the initial geodesic (the inverse may then find a
  shorter one).
- `antipodal` (60): exactly antipodal (10), within 1 km of the antipode (25) and 1.2 km to 50 km
  from it (25); one in six starts on the equator.
- `equatorial` (40): both on the equator, 12 with a longitude difference of 179.4° to 179.99°,
  where the shortest geodesic leaves the equator and goes over a pole.
- `meridional` (40): same meridian, and meridians 180° apart (over a pole).
- `polar` (50): starting or ending exactly at a pole, both near the same pole, near a pole to
  anywhere, the same pole given with two longitudes (distance 0), pole to pole.
- `antimeridian` (30): crossing ±180°, five starting exactly on 180°.
- `coincident` (4): identical points.

`geodesic_direct.csv` solves the direct problem from each inverse row's start with the reference
`azi1` and `s12`, exactly as printed in `geodesic_inverse.csv`.

### Rhumb line cases (`rhumb_line_inverse.csv`, `rhumb_line_direct.csv`)

- `random` (200), `short` (20, 100 m to 10 km), `parallel` (40, five on the equator),
  `meridian` (40), `antimeridian` (40, five starting on 180°), `pole_end` (20, ending exactly at
  a pole), `coincident` (3, not at a pole).
- `rhumb_line_direct.csv` solves the direct problem from each inverse row's start with the
  reference course and distance. For `pole_end` rows RhumbSolve reports no longitude at the pole
  (the line winds round it infinitely often), so the expected end is the pole from the inverse
  row; `source` says which applies. Direct problems starting at a pole are not in the set (the
  start longitude does not determine the meridian); see the edge-case tests.

### Leg cases (`legs.csv`)

Each row has a leg (`geodesic` or `rhumb_line`, up to 1,000 km) and a test position up to 100 km
from it. Cases for each kind: `random` (120), `short` (30, 10 m to 1 km, positions within half a
leg length), `antimeridian` (30), `meridian` (10), `parallel` (10: the equator for geodesics, any
parallel for rhumb lines), `pole_end` (10, ending exactly at a pole), `zero_length` (10, one at a
pole, one with the position on the point); and `polar` (10, geodesics passing near a pole).

How each value is produced:

1. Leg ends: start at random, end from GeodSolve's algorithm (Python) or RhumbSolve direct,
   rounded to 12 decimals. The leg's azimuth or course and length are then recomputed from the
   rounded end points.
2. Test position: a foot X0 at along-track distance t (from −25 % to 125 % of the length, so
   that some feet fall outside the segment), then a geodesic of signed length d leaving X0 at a
   right angle to starboard (negative d goes to port).
3. `cross_track` and `along_track`: the **intercept method**, run from the leg's start and
   independent of step 2. X moves along the extended leg (geodesic line in Python
   geographiclib, `RhumbSolve` for rhumb lines) until the geodesic from X to the position is
   perpendicular to the leg; the step is the spherical along-track of the position seen from X,
   repeated until it is below 1 nm. `along_track` is the signed distance from the start to X;
   `cross_track` is the length from X to the position, positive when the position is to
   starboard of the direction of travel. The script stops unless the result agrees with t and d
   to 1 µm.
4. `segment_distance` and `closest_lat`, `closest_lon`: when 0 ≤ `along_track` ≤ length, the
   absolute cross-track and X; otherwise the geodesic distance to the nearer end point and that
   end point. The script checks the value against 201 points sampled along the segment.
5. Zero-length legs: `cross_track` and `segment_distance` are the geodesic distance from the
   point to the position, `along_track` is 0 and the closest point is the leg's point (SPEC-0004
   criterion 6).

The script stops unless every leg is at most 1,000 km long and every position at most 100 km
from it (criterion 7).

For a rhumb line leg, the perpendicular is still a geodesic (the shortest way from the position to
the leg), and along-track is measured along the rhumb line.
