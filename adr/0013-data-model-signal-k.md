# ADR-0013: Internal data model

- **Date:** 2026-12-20; output rules extended 2026-12-22 to let the engine relay measured values;
  records added 2026-12-23; AI clients under the user's policy 2026-12-23 (ADR-0003); relaying AIS and DSC added 2026-12-26; a watchdog timer for each output 2026-12-28; messages of several engine values 2026-12-30

## Decision

Live data uses Signal K paths and SI units internally. Every value carries its source, timestamp
and quality. Each path may have several sources with a priority order and staleness timeout;
failover raises a caution. The engine is a Signal K client and serves v2 Course and Resources
endpoints. Conversion to display units happens only in heads.

## Additions (2026-12-20)

- **Vessel contexts.** Every value belongs to a vessel context, as in Signal K; `self` is one of
  them. Nothing in navcore assumes a single boat, so other boats' telemetry and targets fit the
  same model (#17, #19).
- **Records.** What only makes sense as a whole is one record in the store, not a path for each field:
  an AIS target (SPEC-0066), or the leg that another device says it is steering. Its parts
  must not be mixed from different messages, and thousands of targets with a path for each field would break the budget
  of a publish. A record keeps SI units, and the source, the time and the staleness of what it holds, with a quality
  where a source can be doubted; its fields name their Signal K paths, so it can be served as Signal K. It is not a
  value of a path, so rule 6 below says which records may be relayed, and how.
- **Sensor geometry.** Each sensor has a mounting position on the boat. Navcore can give the
  position of any reference point (bow, stern, centre of gravity) from antenna offsets and
  heading, at the sensor's full rate (#12).
- **Raw, calibrated and derived.** A value is raw (as decoded from the input), calibrated (after
  an explicit, versioned calibration stage) or derived (computed from other values). The latest
  raw value of each path stays visible next to the calibrated one, and every input is recorded as
  received (ADR-0016), so raw data can always be recovered. Calibrated values record the
  calibration version (#15). A calibration is a proposal the user accepts, never applied
  automatically.
- **Sparse targets.** Targets from low-rate sources (satellite race trackers) keep per-source
  accuracy and fix time. Their age is always shown; extrapolated positions are marked as
  extrapolated and never shown as live (#19).

### Outputs to the boat's networks (#18)

Values the engine sends on NMEA 2000, NMEA 0183 or Signal K can reach helm displays and the
autopilot, so they follow these rules:

1. **Only two kinds of value** may be output: values computed by engine code from sensor data,
   routes and the performance model, and measured values relayed from an input (rule 6). Values
   produced by AI models, language models or plugins are never output, and neither is anything
   derived from them. A route or a setting that a client made active under the user's policy
   (ADR-0003) is not such a value: what engine code computes from it may be output.
2. **Autopilot-relevant outputs** (heading, wind, cross-track error, bearing and distance to
   waypoint, the active leg: APB, RMB and their NMEA 2000 equivalents) are off by default, need
   explicit enablement per output, by the user or a client the policy grants it (ADR-0003), and each is
   watched by the autopilot output watchdog with a timer of its own, so that one output that still sends
   never hides another that has stopped.
3. **Own identity.** Outputs use the engine's own source address and device identity, never one
   that impersonates a sensor.
   A gateway that takes whole NMEA 2000 messages, or that converts the engine's sentences to them, puts
   them on the bus under the gateway's own address and identity. That is allowed: it is the device that
   transmits, and it impersonates no sensor. The engine marks nothing as its own in that case, so input
   from that gateway's address that repeats what the engine sent is the engine's own and is never used or
   relayed. Where the engine joins the bus itself, it claims its own address.
4. **Stale inputs stop outputs.** When an input to an output goes stale, the output stops; the
   last value is never repeated. A stopped output raises a caution.
5. Rate limits apply per output. Vendor-specific messages plug in behind the same path and the
   same rules.
6. **Relaying** (converting a measured value from one network or protocol to another) follows
   rules 1 to 5 and also these:
   - **Opt-in.** Off by default, and enabled by the user for each output and each kind of data.
   - **Only live values.** A value is relayed only while it is the selected value of its path,
     fresh and of good quality. Estimated, manual, simulated, suspect and stale values are not.
   - **No loops.** A value is never sent back to the connection or bus it came from, and input that
     carries the engine's own identity is never relayed.
   - **Age is kept.** A value is sent at most once for each report received, never repeated on a
     timer and never later than its staleness timeout.
   - **Autopilot-relevant data** (rule 2) stays under rule 2 when it is relayed.
   - **Messages of several values.** An engine's data goes out as messages that each carry values that
     arrive apart. Such a message is sent when one of its values is new, and carries the others while
     they are fresh: a value may so be sent again until it goes stale, but never later. A value that the
     device itself works out (engine load, torque, fuel rate) counts as its report, not as an estimate
     of the engine's.

   Relaying covers values the engine has decoded into a path, and the two records below. Forwarding
   raw sentences or messages it does not decode is not covered and needs a change to this record.
7. **Relaying records** follows rules 1 to 6, with these in place of what only fits a single value.
   The engine writes a message of its own from what it decoded, and sends nothing it did not receive.
   - **AIS reports of other stations** may be converted between NMEA 0183, NMEA 2000 and Signal K.
     The station's identity and data are kept. Each report is sent at most once, and only while it
     is fresh: no extrapolated or predicted position, and no target repeated on a timer. Reports of
     the own vessel are not relayed.
   - **DSC calls that were received** may be converted between NMEA 0183 and NMEA 2000, once for
     each time the radio reports them. The engine never composes a call, never sends one to a radio
     and never repeats one by itself.
   - What the other protocol cannot carry is left out, never filled in. A call or report that would
     be misread without it is not sent.
   - **Routes, waypoints and courses of another device are not relayed.** A display or an autopilot
     could follow them. A route reaches the boat's networks only when the user imports it and makes
     it active, and then as the engine's own course.
