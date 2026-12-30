# SPEC-0179: The quality of a fix and the boat's values in GPX tracks

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0032, ADR-0013, ADR-0014, ADR-0027, ADR-0030
- **Issues:** #477, #386
- **Builds on:** SPEC-0166 (the saved track), SPEC-0167 (values with the track), SPEC-0063 (the fix
  follows the position), SPEC-0031, SPEC-0064

## User story

As a sailor who takes a track to another tool, I want each point to say how good its position was, so that
I can tell a poor fix from a manoeuvre.

## What is kept

Two values that receivers send and the engine reads, but does not keep today:

| Path | From | Value | Age limit | Rank |
| --- | --- | --- | --- | --- |
| `navigation.gnss.verticalDilution` | GSA VDOP, with a fix mode of 2 or 3 | the number | 10 s | 1 |
| `navigation.gnss.verticalDilution` | PGN 129539 VDOP | the number | 10 s | 1 |
| `navigation.gnss.fixDimension` | GSA fix mode | `2D` for 2, `3D` for 3 | 10 s | 1 |
| `navigation.gnss.fixDimension` | PGN 129539 actual mode | `2D`, `3D` | 10 s | 1 |

A GSA with a fix mode of 1 or none gives no valid data on both, as its other dilutions do. A 129539 whose
actual mode is 1D or "automatic" gives no valid data on `fixDimension`, and one without the field gives
nothing. Both paths follow the position (SPEC-0063).

## What a GPX track says

`export` writes these elements into each `trkpt` of a track that the boat made, in the order of GPX 1.1,
with `time` in its place among them. A value is the one that the boat's value came from, in the moment with
the point's time (SPEC-0167).

| GPX | From | Written as |
| --- | --- | --- |
| `ele` | `navigation.gnss.antennaAltitude` | metres |
| `magvar` | `navigation.magneticVariation` | degrees, 0 up to 360, west as 360 less the value |
| `geoidheight` | `navigation.gnss.geoidalSeparation` | metres |
| `fix` | `methodQuality`, `fixDimension` | the table below |
| `sat` | `navigation.gnss.satellites` | a whole number |
| `hdop`, `vdop`, `pdop` | `horizontalDilution`, `verticalDilution`, `positionDilution` | the number |
| `ageofdgpsdata` | `navigation.gnss.differentialAge` | seconds |
| `dgpsid` | `navigation.gnss.differentialReference` | a whole number, 0 to 1023 |

| `methodQuality` | `fix` |
| --- | --- |
| `no GPS` | `none` |
| `GNSS Fix` | `2d` or `3d` as `fixDimension` says; left out when it says nothing |
| `DGNSS fix`, `RTK fixed integer`, `RTK float` | `dgps` |
| `Precise GNSS` | `pps` |
| any other word | left out |

An element with no value in that moment is left out. So is a value that GPX cannot hold: not finite, a
count that is not whole or is below 0, or a station above 1023. Nothing is written as zero in place of a
missing value, or taken from another moment.

## The boat's values

GPX 1.1 has no element for the boat's motion, depth and wind, so they go in the point's `extensions`,
from the same moment and the same selected sources as the elements above. Garmin's
`TrackPointExtension` v2 is used for what it holds, since other tools read it; the rest are elements of
our namespace `urn:x-marine:gpx:1`.

| Element | From | Written as |
| --- | --- | --- |
| `gpxtpx:atemp` | `environment.outside.temperature` | degrees Celsius, to 0.1 |
| `gpxtpx:wtemp` | `environment.water.temperature` | degrees Celsius, to 0.1 |
| `gpxtpx:depth` | `environment.depth.belowTransducer` | metres below the transducer, to 0.01 |
| `gpxtpx:speed` | `navigation.speedOverGround` | m/s, to 0.01 |
| `gpxtpx:course` | `navigation.courseOverGroundTrue` | degrees true, 0 up to 360, to 0.1 |
| `x:speedThroughWater` | `navigation.speedThroughWater` | m/s, to 0.01 |
| `x:headingTrue`, `x:headingMagnetic` | `navigation.headingTrue`, `headingMagnetic` | degrees, 0 up to 360, to 0.1 |
| `x:apparentWindSpeed`, `x:trueWindSpeed` | `environment.wind.speedApparent`, `speedTrue` | m/s, to 0.01 |
| `x:apparentWindAngle`, `x:trueWindAngle` | `environment.wind.angleApparent`, `angleTrueWater` | degrees off the bow, -180 to 180, positive to starboard, to 0.1 |
| `x:crossTrackError` | `navigation.courseRhumbline.crossTrackError` (a course another device sends) | metres, positive to starboard of the track, to 0.01 |

A value that is missing, not finite, or a negative speed or depth is left out, and a point with none has
no `extensions`.

## Acceptance criteria

1. **Given** a GSA with a fix mode of 3, **then** `verticalDilution` is its VDOP and `fixDimension` is `3D`;
   with 2, `2D`; with 1 or none, both are no valid data.
2. **Given** a PGN 129539, **then** `verticalDilution` is its VDOP and `fixDimension` follows its actual
   mode as above.
3. **Given** two receivers, **then** both new paths come from the one that the position comes from.
4. **Given** a track point whose moment has every value of the first table of the section above, **when**
   the track is exported, **then** its `trkpt` has every element, in the order of GPX 1.1, with the values
   converted as said.
5. **Given** a moment that lacks a value, or a point with no moment or no time, **then** its element is
   left out, and the points beside it change nothing.
6. **Given** each word of `methodQuality`, with each `fixDimension` and without one, **then** `fix` is as
   the table says.
7. **Given** values from a source that was not selected, **then** they are not written.
8. **Given** a track that the boat did not make, **then** its points have only position and time, even
   when the boat kept values at the same instants.
9. **Given** a value that GPX cannot hold, **then** it is left out, and the document is valid.
10. **Given** no `values.db`, or one that cannot be read for any reason, **then** the track is exported with positions and
    times.
11. **Given** a part of a track (`--from`, `--to`), **then** its points have the same elements.
12. **Given** a moment with every value of the table of the boat's values, **then** the point's
    `extensions` has each, Garmin's first and in its order, converted as said.
13. **Given** a moment with some of them, **then** only those are written, and with none the point has no
    `extensions`. A value of a source that was not selected is not written.
14. **Given** a value that cannot be written (not finite, a negative speed or depth), **then** it is left
    out and the document is valid.

## Budgets

No entry of `goals/budgets.toml` covers an export. Measured on 2026-12-28 on a 4-core x86 build machine,
a track of 100 000 points with 40 values at each takes 4.4 s and 25 MB to export (0.05 s and 7 MB
without values), from a values file that holds only those moments. Opening a values file checks the
whole of it, so a fuller file adds to that time, once for each export.

## Design

No UI.

## Out of scope

- Satellites in view and error figures: #255.
- Keeping these fields of an imported file: #396.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

The extensions:

- **Depth is below the transducer,** which every sounder gives. Garmin's schema does not say from where
  depth is measured, so another tool may take it as water depth, which is deeper by the transducer's own
  depth. Alternative: below the surface when known, which changes meaning from one boat to the next.
- **Cross-track error is only that of a course another device sends,** the one the engine keeps
  (SPEC-0167). The active course's own is not kept.
- **RTK fixed against float is not written.** It is a word of `methodQuality`, and no tool would read an
  element of ours for it.

The fix:

1. **Vertical dilution and 2D or 3D are kept**, as two new paths. Signal K has no path for either, so the
   names are ours, beside its `horizontalDilution`. Alternative: leave out `vdop`, and never write `2d` or
   `3d`; a plain GPS fix then has no `fix` element at all, which is most points of most boats. The cost is
   two more values a moment, about 54 bytes, or 0.16 MB a day at one every 30 s. Cost if wrong: two paths
   removed.
2. **Only a track the boat made gets them.** Alternative: match any track by time. A track added by a
   client at the same hours would then claim the quality of the boat's receiver. Cost if wrong: one
   condition.
3. **A values file that cannot be read does not stop the export.** The track is what was asked for; the
   engine already reports the file (SPEC-0167). Alternative: refuse the export, which holds the positions
   back until the file is repaired. Cost if wrong: one error passed on.
4. **A plain fix of unknown dimension has no `fix`.** Alternative: write `3d`, which is usual at sea and
   would be a claim no receiver made. Cost if wrong: one row of the table.
5. **No setting.** The elements are small and left out when unknown. A file grows from about 90 bytes a
   point to about 300 with the fix, and to about 1,000 with every one of the boat's values. Alternative:
   ask for them on each export. Cost if wrong: an option added.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `ingest::mapping::tests`, `ingest::mapping::n2k::tests` | unit |
| 3 | `ingest::mapping::tests::every_gnss_path_follows` | unit |
| 4, 6, 7, 9 | `route::gpx::tests::point_fix` | unit, property |
| 12 to 14 | `route::gpx::tests::point_values` | unit |
| 4, 5, 7, 8, 10, 11 | `crates/database/tests/gpx_fix.rs` | unit (temporary directory) |

## Sources

GPX 1.1 schema, `wptType` (element order, `fixType`, `degreesType`, `dgpsStationType`):
<https://www.topografix.com/GPX/1/1/>.

Garmin's `TrackPointExtension` v2 schema (element order and units):
<https://www8.garmin.com/xmlschemas/TrackPointExtensionv2.xsd>.
