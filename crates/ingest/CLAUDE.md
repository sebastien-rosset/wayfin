# ingest

NMEA 0183, NMEA 2000 and Signal K input and output.

- All input is untrusted: return errors, never panic; every parser gets a fuzz target.
- Output to NMEA 2000 and to autopilots is off by default and guarded by a watchdog.
- Worked example of the workflow: `src/nmea0183.rs` with `specs/0002-nmea0183-checksum.md`.
