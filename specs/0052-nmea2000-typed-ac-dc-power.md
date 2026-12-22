# SPEC-0052: NMEA 2000: typed decoders for AC and DC power

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew what the boat's electrical system is doing, I want the voltage, current,
frequency and power that chargers, inverters, generators and shore power report as plain values in SI units, so
that a panel can show each line, and a value the sender does not have is never shown as zero.

## Coverage goal

Part of #81, fifteenth group.

| PGN | Name | Value |
|---|---|---|
| 127503 | AC input status (fast packet) | `AcInputStatus` |
| 127504 | AC output status (fast packet) | `AcOutputStatus` |
| 127744, 127745, 127746 | AC power and current, phases A, B, C | `AcPower` |
| 127747, 127748, 127749 | AC voltage and frequency, phases A, B, C | `AcVoltage` |
| 127750 | Converter status | `ConverterStatus` |
| 127751 | DC voltage and current | `DcVoltageCurrent` |

Values read from the bus only: nothing switches, starts or stops anything, and nothing raises an alarm.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the ten numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **127503.** `AcInputStatus { instance, line_count, lines }`, `line_count` as sent, one `AcInputLine { line,
   acceptability, voltage, current, frequency, breaker_size, real_power, reactive_power, power_factor }` for each
   repetition in the payload, in order, no more than the sender's count (SPEC-0027 Decision 4). `line` an `AcLine`
   (0, 1, 2 for lines 1 to 3), `acceptability` an `Acceptability` (0 bad level, 1 bad frequency, 2 being
   qualified, 3 good), volts, amperes, hertz, watts, reactive volt-amperes, and `power_factor` from -1 to 1.
3. **127504.** `AcOutputStatus { instance, line_count, lines }`, as 127503 with `waveform` a `Waveform` (0 sine,
   1 modified sine) instead of `acceptability`.
4. **127744 to 127746.** `AcPower { phase, sid, connection, rms_current, power }`: `phase` `A`, `B` or `C` from the
   number; `power` watts, signed as sent.
5. **127747 to 127749.** `AcVoltage { phase, sid, connection, line_to_neutral, line_to_line, frequency }`.
6. **127750.** `ConverterStatus { sid, connection, state, temperature, overload, low_dc_voltage, ripple }`: `state`
   a `ConverterState` (the eleven codes of `CONVERTER_STATE`), the four conditions a `ConverterCondition` (0 good,
   1 warning, 2 error).
7. **127751.** `DcVoltageCurrent { sid, connection, voltage, current }`: volts; amperes, signed as sent.
8. **Absent stays absent.** A field that is unknown, out of range or reserved, outside its lookup table, outside
   the power factor's range, or missing from a short payload, is `None`; never zero.
9. Tests build payloads from the vendored definitions (`pgn::definitions`).
10. The `n2k_typed` fuzz target covers the ten numbers: every number is finite, a power factor is within ±1 and a
    list is no longer than the payload.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The three phases are one type with a `phase` field**, not six types. Alternative: a type per PGN. Trade-off:
   a consumer matches one variant and reads the phase; six types repeat the same five fields. Recommendation: one.
   Cost if wrong: an API break in a type with no users yet.
2. **Power is signed as sent and its direction is not interpreted.** The database gives a signed 32-bit number
   and does not say which sign is consumption. Alternative: assume positive is consumption. Trade-off: a wrong
   assumption shows a battery charging as discharging. Recommendation: as sent until a captured log settles it.
   Cost if wrong: a documented convention.
3. **A power factor outside ±1 is absent.** The 8-bit field can hold ±1.27. Alternative: keep it. Trade-off:
   an impossible number on a panel. Recommendation: absent. Cost if wrong: a sender's odd value is not shown.
4. **The six phase PGNs and 127750 and 127751 are typed although the database marks them incomplete** (their
   interval is what is missing), as for the alerts (SPEC-0050 Decision 1). Cost if wrong: a layout change.
5. **Ten PGNs in one pull request**, one family of electrical measurements. Cost if wrong: split it.

## Design

No UI. `ingest::n2k::typed::electrical`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/electrical/tests.rs`: every PGN, every code of the lookups and beyond them, special values, the
repeated lines with zero, one and several repetitions and a cut payload, limits, a loop for panics.

## Changes to existing tests

`typed/power/tests.rs`, `each_pgn_gives_its_own_variant`: the neighbour list named 127504, which is typed now; it
takes 127510 (charger configuration, still untyped) in its place.

## Out of scope

- Chargers, inverters and switch banks (127500 to 127502, 127507 to 127514): later items of #81.
- The meaning of the sign of power (Decision 2).

## Sources

The vendored canboat 9.2.0 database: the field layouts of the ten PGNs and the lookup tables `AC_LINE`, `LINE`,
`ACCEPTABILITY`, `WAVEFORM`, `CONVERTER_STATE` and `GOOD_WARNING_ERROR` (legal question in SPEC-0026 Decision 6).
No NMEA standard was read or copied.
