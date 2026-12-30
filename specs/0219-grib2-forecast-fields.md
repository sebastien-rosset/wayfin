# SPEC-0219: GRIB2 forecast fields

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0046, ADR-0014, ADR-0023, ADR-0030
- **Issues:** #978 (tracker #988)

## User story

As a skipper, I want the engine to read the forecast files that the weather services publish, so that I
can use a forecast I already have, with no network.

## What this is

A decoder in `ingest` from the bytes of a GRIB2 file to **fields**. A field is one quantity on one grid
at one time, with what identifies it: originating centre, model (generating process), run time, ensemble
member (or none) and the valid time. A value that covers an interval, such as a largest gust, keeps the
interval's start and end. Storing and sampling fields is SPEC-0220.

## Quantities

GRIB2 discipline, category and number (code table 4.2). Values are in SI units, directions in radians.

| Quantity | Code | Level |
| --- | --- | --- |
| Wind, eastward and northward | 0/2/2 and 0/2/3 | 10 m above ground |
| Wind gust | 0/2/22 | surface or 10 m above ground |
| Pressure at mean sea level | 0/3/0 or 0/3/1 | mean sea level |
| Significant wave height, wind waves and swell together | 10/0/3 | water surface or mean sea level |
| Wave direction: primary or mean, each kept as its own | 10/0/10 or 10/0/14 | the same |
| Wave period: primary mean, mean or peak, each kept as its own | 10/0/11, 10/0/15 or 10/0/34 | the same |

## Grids

Regular latitude and longitude grids (template 3.0), in any scan order. A grid may start at any
longitude, cross the antimeridian or cover every longitude. Products at one time or over an interval,
with or without an ensemble member (templates 4.0, 4.1, 4.8, 4.11).

## Limits

| Limit | Value | Why |
| --- | --- | --- |
| Points in one field | 6,500,000 | a global 0.1° grid has 6,483,600 |
| Size of one file | 1 GiB | seven global 0.25° quantities over ten days are about 500 MB |

A file is decoded one field at a time: the memory in use does not grow with the number of fields.

## Acceptance criteria

Not implemented: #978

1. **Given** fields of NOAA GFS, GFS-Wave and ECMWF open data, **then** their values, missing points,
   positions, times and identity are those that ecCodes reads, within 0.00001 of the unit.
2. **Given** a field with complex packing (with or without spatial differencing), JPEG 2000, CCSDS,
   PNG or simple packing, **then** it is decoded.
3. **Given** a point that the file marks as missing, **then** it is missing in the field, never zero or
   another number.
4. **Given** any scan order, a grid that crosses the antimeridian or one that starts at 180°, **then**
   each value is at the position the file gives it.
5. **Given** wind components relative to the grid's axes, **then** on the grids above, whose axes are
   east and north, they are taken as they are. **Given** one component without the other for the same
   grid and time, **then** neither is returned, and the report says so.
6. **Given** a quantity, level, grid or product outside the above, **then** that field is skipped, the
   rest are read, and the report counts what was skipped and why.
7. **Given** a GRIB edition 1 file, or a file that is not GRIB, **then** it is refused and the reason
   says which.
8. **Given** a file that ends early, a message whose end is not where its length says, a section
   length that does not fit the message, a number of points over the limit or other than the grid's, or
   a file over the size limit, **then** the whole file is refused.
9. **Given** any bytes, **then** nothing panics, and no allocation is larger than what the limit of
   points needs (fuzz target).

## Budgets

No entry of `goals/budgets.toml` applies to decoding. The pull request records the time and peak memory
of decoding a global 0.25° field of each packing.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 9 | written first, in `ingest` | unit, property and fuzz |

The real fields are cut to a small area to keep the files small, and their source and licence are
recorded as for other third-party data.

## Out of scope

- GRIB1: #984. Lambert, polar stereographic and other projected grids: #982.
- Other quantities (rain, cloud, temperature, currents, sea temperature): added when a spec needs them,
  tracked in #988.
