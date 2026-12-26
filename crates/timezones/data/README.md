# The built-in time zone file

`zones.tzf` is built by `tools/build_zone_file.py` (SPEC-0155) from:

- timezone-boundary-builder 2026f, `timezones-with-oceans.geojson.zip`
  (sha256 838b3c9161e09ee944edb64cc4d9e4d2eb3ad0a3ec3d8d6a1520a5f8f6e21ac9);
- the `tzdata` 2026.6 wheel of PyPI, IANA release 2026f
  (sha256 0a10eec6e13ef16b627fabed9a5f2ba61a62b1c67f327305f4e7e412a70b4aec).

## Licence of the zone map

The zone outlines in `zones.tzf` are a database derived from
[timezone-boundary-builder](https://github.com/evansiroky/timezone-boundary-builder), made from
OpenStreetMap data, (c) OpenStreetMap contributors. They are made available under the
[Open Database License (ODbL) 1.0](https://opendatacommons.org/licenses/odbl/1-0/), not under the
licence of the program. The zone rules are from the IANA time zone database (public domain).
