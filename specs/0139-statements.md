# SPEC-0139: Statements, what a codec tells the engine

- **Charter job:** Navigate
- **Issue:** #504 (part of #497)
- **Decision records:** ADR-0035, ADR-0013
- **Builds on:** SPEC-0006 (store), SPEC-0137, SPEC-0138

## User story

As the crew, I want every value to say where it came from, when the sender says it is true and whether it
was measured or worked out, whichever protocol brought it, so that nothing computed or old passes for a
measurement.

## Scope

A first slice: the values the NMEA 0183 and NMEA 2000 mappings hand to the store. Records (AIS targets,
courses, alerts, calls, beacons, datum, engine status) keep their own types until #507.

## The type

`engine_api::Statement`:

| Part | Holds |
| --- | --- |
| subject | the vessel it is about |
| content | a value of a path with its quality, or "no valid data" for a path |
| source | who said it |
| basis | measured or computed |
| valid | the date and the time of day the message carries, each only if it does |

- **Valid** is the sender's claim and never a clock: freshness, order and failover stay on the receive time.
  A sentence gives its time and date fields; an NMEA 2000 message gives its date and time where the engine
  decodes them. Without either there is none.
- **Basis** is computed for what an instrument works out from other measurements: true wind (angle, speed,
  directions, speed over ground), current set and drift, dew point and magnetic variation; and for what the
  engine derives itself. Everything else is measured. What is estimated, simulated or typed in is still
  "no valid data" (SPEC-0138, R2).
- What the engine adds (origin, receive time, which statements are one observation) is not in the type: a
  codec cannot set it, and adding it changes no mapping. It comes with the store gate (#501).

The store keeps basis and valid with each sample, and a reading returns them. A reading of a value applied
without them says measured, with no time.

## Acceptance criteria

1. NMEA 0183 lines and NMEA 2000 gateway lines give statements. Each has the path, source, value or "no
   valid data" and quality that the mapping said before: both store locks are unchanged.
2. A statement from a message with a date and time carries them, and from one with only a time of day, only
   that. A message with neither gives none.
3. The computed paths above are computed, and every other path is measured. True wind that the engine works
   out is computed.
4. A reading returns the basis and valid of the sample it comes from, and both follow failover.
5. The store benchmark stays within `goals/budgets.toml`.

## Out of scope

- Records as statements (#507).
- The store gate and its contracts (#501), history and predictions (#505), writing and relaying (#495,
  #150, #312, #206).
