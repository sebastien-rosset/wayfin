# ADR-0016: History store, raw recording and high-rate data

- **Date:** 2026-12-20; recordings made configurable (format and detail) 2026-12-24; summaries kept in the track database 2026-12-27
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

- **Voyage data recorder.** What is recorded is the user's choice (ADR-0029): which connections, in
  what detail and format, and how much disk it may use. Several recordings can run at once, for
  example everything for the last week on one connection and on another what an exchange form holds.
  - **Lossless** keeps every input as received.
    - The **full recording** (below) is the project's own form and the only one that promises a
      deterministic replay.
    - **Exchange forms** (a `candump` log for NMEA 2000, timed sentences for NMEA 0183) are what
      other tools read. They hold one kind of input and only its data and time. Where a gateway gives
      whole NMEA 2000 messages and no frames, the frames written are rebuilt: the message is the one
      received, the frames are not.
  - **Summarized** values, taken from the store at an interval and not from the inputs, are not a
    recording file: they are the track values of ADR-0032, in SQLite. They are far smaller and cannot
    be replayed through the parsers.
  - Recording never delays the input path: what cannot be written in time is dropped, counted and
    shown to the crew, as is a recording that stops.
- **Full recording.** A recording is an append-only, compressed, segmented file holding everything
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
- A user who keeps only track values or exchange forms cannot replay the session exactly.
- High-rate processing (wave estimation) is testable offline on recorded data.
- Storage format and segment size need a spec before the dock alpha gate. Exchange forms and
  track values are specified first and do not wait for it.

## Open

- Budgets for recording size and history windows per device profile, to be added to
  `goals/budgets.toml` by a maintainer.

## Revisit when

Recording at full rate exceeds the storage budget on the smallest supported device.
