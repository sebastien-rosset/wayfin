# SPEC-0035: NMEA 2000: typed decoders for temperature, humidity and pressure

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state and the monitoring views, I want the air and water
temperature, the humidity and the pressure that a weather station, a sensor module or an engine
sends over NMEA 2000 as plain values in SI, each with the place it was measured, so that a
barometer, a sea temperature or a cabin temperature is shown as that and nothing else, and a
reading that is missing or impossible is never shown as a number.

## Coverage goal

Part of #81, second group. SPEC-0028 turned nine navigation PGNs into typed values; this spec does the
same for the six environment PGNs of #81:

| PGN | Name | Value |
|---|---|---|
| 130310 | environmental parameters (obsolete) | `EnvironmentObsolete` |
| 130311 | environmental parameters | `Environment` |
| 130312 | temperature | `Temperature` |
| 130313 | humidity | `Humidity` |
| 130314 | actual pressure | `Pressure` |
| 130316 | temperature, extended range | `TemperatureExtended` |

The power and propulsion PGNs (batteries, tanks, engines) are the next group (SPEC-0036). The time of a
message is `Message.time` (SPEC-0024) and is not part of these values.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the six numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **130311.** `Environment { temperature_source, temperature, humidity_source, humidity, pressure }`:
   temperature in kelvin, `humidity` a ratio in [0, 1], `pressure` the atmospheric pressure in pascal.
3. **130310.** `EnvironmentObsolete { water_temperature, air_temperature, pressure }`: kelvin, kelvin, pascal.
4. **130312.** `Temperature { instance, source, actual, set }`: kelvin; `set` is the temperature the
   sender is set to hold (a thermostat), absent when the device has none.
5. **130313.** `Humidity { instance, source, actual, set }`: ratios in [0, 1].
6. **130314.** `Pressure { instance, source, pressure }`: pascal.
7. **130316.** `TemperatureExtended { instance, source, temperature, set }`: kelvin; the temperature has the
   finer step (0.001 K) of this PGN.
8. **Sources.** `TemperatureSource` names the 16 codes of the database's `TEMPERATURE_SOURCE` (sea,
   outside, inside, engine room, main cabin, live well, bait well, refrigeration, heating system, dew point,
   apparent wind chill, theoretical wind chill, heat index, freezer, exhaust gas, shaft seal),
   `HumiditySource` the two of `HUMIDITY_SOURCE` (inside, outside) and `PressureSource` the nine of
   `PRESSURE_SOURCE` (atmospheric, water, steam, compressed air, hydraulic, filter, altimeter setting, oil,
   fuel). A code not in the table, and an unknown one, is `None`.
9. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing
   from a short payload, is `None`; never zero, never the last value. `instance` is the byte as sent, `None`
   when unknown.
10. **A humidity outside 0 to 100 percent is absent** (Decision 2); a rounding error of at most 1e-9 at the
    limits is pulled back to the limit.
11. **A reading is not decided by its source.** A value is kept whatever its source; a consumer that wants the
    sea temperature asks for `source == Some(TemperatureSource::Sea)` (Decision 3).
12. Values are checked against the vendored definitions: each test builds the payload from the database's bit
    layout (`pgn::definitions`), not from a second copy of it.
13. The `n2k_typed` fuzz target covers the six numbers: every number it returns is finite, and every
    humidity is in [0, 1].

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The source is a named enum for these PGNs, although SPEC-0028 Decision 5 left lookups as codes.** A
   temperature without its source is not usable: 283 K could be the sea, the cabin or an exhaust. Now: three
   enums with the database's names. Alternative: keep codes until #161. Trade-off: codes push the table to every
   consumer and a wrong copy of it is a wrong reading shown as right; the enums cost three small matches.
   Recommendation: enums. Cost if wrong: a variant renamed.
2. **A humidity outside [0, 1] is absent, not clamped.** The raw field is signed and 16 bits at 0.004 percent
   reaches 131 percent. Alternative: clamp to 100 percent. Trade-off: a clamped value hides a sender fault as
   a plausible reading; absent shows it is not usable, as for the angles of SPEC-0028 Decision 2.
   Recommendation: absent. Cost if wrong: one `clamp`.
3. **No range check on temperatures and pressures beyond the field's own.** A temperature field is unsigned
   kelvin and an exhaust or a heating system can be hot; a pressure of 130314 is signed because a vacuum or a
   gauge reading can be negative. Alternative: refuse below 0 K or a negative pressure. Trade-off: a limit
   chosen here would be a guess about every device; nothing in the database gives one. Recommendation: none.
   Cost if wrong: a limit added later, per source.
4. **One struct per PGN, with the source beside the value.** Alternative: one `Reading { source, value }`. Trade-off:
   130311 carries three readings with two sources in one message, and the instance and `set` value are not in
   every PGN; separate structs keep the message's shape, a common type can be written over them in the
   sentence-to-store mapping (#121). Recommendation: structs. Cost if wrong: a mapping layer.
5. **Six PGNs in one pull request.** The repository's rule is one spec item per pull request; the six share the
   helpers and one table of sources, as the nine of SPEC-0028 did. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::environment`, re-exported from `ingest::n2k::typed`: the six structs, the three
enums and one function per PGN. The helpers of SPEC-0028 (`number`, `code`) are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/environment/tests.rs`: for each PGN a payload built with `pgn::definitions` and checked in SI; every
code of the three lookups; unknown, out of range, reserved and short payloads; the humidity limits (just inside,
just outside, the rounding slack); a loop over every PGN number for panics (the one of SPEC-0028 covers these).

## Out of scope

- Batteries, tanks and engines: SPEC-0036.
- Names for the other lookups of the database: #161.
- Mapping into the store, with the time and the source: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the six PGNs and the lookup tables
`TEMPERATURE_SOURCE`, `HUMIDITY_SOURCE` and `PRESSURE_SOURCE` (legal question in SPEC-0026 Decision 6). No NMEA
standard was read or copied.
