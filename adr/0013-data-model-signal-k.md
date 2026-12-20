# ADR-0013: Internal data model

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

Live data uses Signal K paths and SI units internally. Every value carries its source, timestamp
and quality. Each path may have several sources with a priority order and staleness timeout;
failover raises a caution. The engine is a Signal K client and serves v2 Course and Resources
endpoints. Conversion to display units happens only in heads.

## Additions (2026-12-20)

- **Vessel contexts.** Every value belongs to a vessel context, as in Signal K; `self` is one of
  them. Nothing in navcore assumes a single boat, so other boats' telemetry and targets fit the
  same model (#17, #19).
- **Sensor geometry.** Each sensor has a mounting position on the boat. Navcore can give the
  position of any reference point (bow, stern, centre of gravity) from antenna offsets and
  heading, at the sensor's full rate (#12).
- **Raw, calibrated and derived.** A value is raw (as received), calibrated (after an explicit,
  versioned calibration stage) or derived (computed from other values). Raw values are always
  kept and visible, and calibrated values record the calibration version (#15).
- **Sparse targets.** Targets from low-rate sources (satellite race trackers) keep per-source
  accuracy and age. Extrapolated positions are marked as extrapolated and never shown as live
  (#19).
- **Derived outputs.** Any derived value can be mapped to an output (NMEA 2000, NMEA 0183,
  Signal K) through one path with a watchdog and rate limits (#18).
