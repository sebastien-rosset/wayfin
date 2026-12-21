# ADR-0016: History store, raw recording and high-rate data

- **Status:** Accepted
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

Navcore holds the latest value of each path. Several needs go beyond that: replay of a passage
through a newer engine (#14, and the main way the engine is tested), stripcharts (#14), wind
statistics for layline bounds (#13), calibration from logged data (#15), learned polars (#9),
and wave estimation from 10 to 20 Hz motion data (#16). High-rate motion data must not slow the
normal data path or blow the memory budget on a Raspberry Pi.

## Options

1. **Log decoded values only**, at whatever rate they arrive. Simple, but replay cannot exercise
   the parsers, and a decoding bug corrupts history permanently.
2. **Log raw input and keep a tiered history of decoded values**, with high-rate streams on a
   separate path. More components, but every later need is a query.

## Decision

Option 2.

- **Recording.** A recording is an append-only, compressed, segmented file holding everything
  needed to replay a session deterministically:
  - every input (NMEA 0183 sentence, NMEA 2000 frame, Signal K delta) as received, with a
    monotonic receive timestamp and its connection id;
  - a UTC anchor: the system clock against the monotonic clock at start and whenever either is
    corrected, so sun position, tides and the "now" clock replay exactly;
  - user and settings inputs: route activation, acknowledgements, manual conditions (crew mode,
    visibility), changes to settings sets;
  - the versions of chart, environment and performance data in use, as they change.

  Replaying a recording through the engine is deterministic and is how integration tests feed
  the engine.
- **Value history.** Calibrated and derived values of the own boat are kept at full rate for a
  recent window and downsampled (min, max, mean per bucket, and last value) beyond it. Raw values
  are not kept in the value history; they can always be recovered from the recording
  (ADR-0013). Window lengths and bucket sizes come from the device profile (ADR-0009).
- **Scope.** The value history holds the boats' own live data. Observations from external
  stations (buoys, ships, shore) are environment data in the environment store (ADR-0007).
- **High-rate streams.** Paths declared high-rate (motion, attitude, accelerations) go to ring
  buffers read by windowed derived values; only their derived outputs enter the normal data
  store.
- **Windowed derived values.** A derived value may be defined over a time window of one or more
  paths (for example wind oscillation range over 10 minutes). It runs on the same engine for live
  data and for replay.
- **Queries.** `range(path, source, from, to, resolution)` serves stripcharts, analysis and
  learning, with gaps returned as gaps, never interpolated silently.

## Consequences

- Integration tests use recordings; recordings from real boats become regression fixtures.
- High-rate processing (wave estimation) is testable offline on recorded data.
- Storage format and segment size need a spec before the dock alpha gate.

## Open

- Budgets for recording size and history windows per device profile, to be added to
  `goals/budgets.toml` by a maintainer.

## Revisit when

Recording at full rate exceeds the storage budget on the smallest supported device.
