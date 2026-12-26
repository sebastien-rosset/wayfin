# SPEC-0159: More NMEA 2000 values in the store

- **Charter job:** Monitor
- **Issue:** #492 (step 7 of SPEC-0137, part of #497)
- **Decision records:** ADR-0013
- **Builds on:** SPEC-0064 (NMEA 2000 to the store), SPEC-0092 (engines, tanks, batteries), SPEC-0137

## User story

As the crew, I want the current, the leeway, the cabin and fridge temperatures, the shore power, the
charger and the switches that my boat already sends to show up like any other value.

## What is stored

Paths and units are Signal K's. `{n}` is the instance the message names. Without one, an instance path
gets nothing. Each value is live only for its path's timeout.

| PGN | Field | Path |
|---|---|---|
| 129291 | set, reference true or magnetic | `environment.current.setTrue`, `.setMagnetic` |
| 129291 | drift | `environment.current.drift` |
| 128000 | leeway angle | `navigation.leewayAngle` |
| 127252 | heave | `environment.heave` |
| 130312, 130316 | engine room, main cabin, refrigeration, heating, freezer temperature | `environment.inside.engineRoom.temperature`, `.mainCabin.`, `.refrigerator.`, `.heating.`, `.freezer.` |
| 130312, 130316 | apparent wind chill, theoretical wind chill, heat index | `environment.outside.apparentWindChillTemperature`, `.theoreticalWindChillTemperature`, `.heatIndexTemperature` |
| 130312, 130316 | inside temperature | `environment.inside.{n}.temperature` |
| 130312, 130316 | live well, bait well temperature | `tanks.liveWell.{n}.temperature`, `tanks.baitWell.{n}.temperature` |
| 130312, 130316 | exhaust gas temperature | `propulsion.engine{n}.exhaustTemperature` |
| 130313 | inside humidity | `environment.inside.{n}.relativeHumidity` |
| 127503, 127504 | voltage, current, frequency, real and reactive power, power factor of a line | `electrical.ac.in{n}.phase.{A,B,C}.<name>`, `electrical.ac.out{n}.…` |
| 127507 | operating state of a charger | `electrical.chargers.{n}.chargingMode` |
| 127509 | operating state of an inverter | `electrical.inverters.{n}.inverterMode` |
| 127501 | whether circuit `{i}` of a bank is on (1) or off (0) | `electrical.switches.bank.{n}.{i}.state` |

Wind chill and heat index are computed; the current is computed (SPEC-0139).

Instances: 0 to 15 for tanks, engines, inside sensors, chargers and inverters; 0 to 3 for AC inputs and
outputs; 0 to 7 for switch banks.

## What is not stored, and why

| Messages | Why |
|---|---|
| Settings and configuration (battery, charger, inverter, AGS, engine static, device and product information) | They say how a device is set up, not what is measured. A store value goes stale in seconds; these are sent on request. |
| Commands, requests, group functions, acknowledgements | Requests are not statements (ADR-0035). |
| Records: AIS, routes, waypoints, alerts, DSC calls, radio, weather stations, satellites in view | Records, not values of a path (#507). |
| Tracked radar targets (128520) | Where targets live is #445. |
| Makers' own messages | A value only once the model has a place for it (ADR-0035). |
| Thrusters, electric drive, energy storage, generator and utility AC of J1939, AC phase messages with a connection number, converter and DC voltage status | Signal K has no path that fits without guessing which device or bus is meant, and no recording shows them. |
| Heading and track control (127237), commanded rudder | What an autopilot holds belongs with its state, which the engine does not model yet (#74). |
| Direction data (130577), vessel speed components, acceleration | Repeats 129026, 127250 and 129291 with no quality of its own, or has no Signal K path. |
| Trip fuel, shaft seal temperature, pressures other than the atmosphere | No Signal K path says what they are of. |
| Acceptability and waveform of AC, breaker sizes, enabled flags | A setting or a judgement with no Signal K path. |

## Acceptance criteria

1. **Given** each row above with its field present, **then** the path gets the value in SI units from a
   source that ends with the PGN, with the instance when there is one.
2. **Given** an absent field, an unknown reference, source or state, or a missing or too large instance,
   **then** there is no entry for it. A current with an unknown reference has a drift and no set.
3. **Given** an AC line with no line number, **then** that line gives nothing.
4. **Given** a switch that says neither off nor on, **then** that circuit gives nothing.
5. **Given** any new path, **then** it has a contract (R6 of SPEC-0138), and a value outside it is refused.
6. Sentences and assigned transducers that fill the same path rank as in SPEC-0092.
7. What the recordings told the store before this change they still tell it, value for value; only new
   paths are added (`tests/n2k_recording_updates.txt`).
8. No payload panics (the mapper's existing sweeps).

## Decisions

Ordered by cost of changing later.

1. **AC inputs and outputs are `electrical.ac.in{n}` and `.out{n}`.** `n2k-signalk` files an output under
   `electrical.inverters.{n}`, which is wrong for a generator or a distribution panel. Cost if wrong: the
   paths are renamed.
2. **A line's voltage is `voltage`**, as `n2k-signalk` writes it. The message does not say line to neutral
   or line to line, and Signal K's own names say which. Cost if wrong: the path is renamed.
3. **Instance limits of 4 AC and 8 switch banks.** The store holds 1024 keys (SPEC-0082). The limits give
   at most 144 AC and 224 switch keys. Alternative: 16 of each, up to 1024 on their own. Cost if wrong: a
   ninth switch bank is not shown.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `ingest` `mapping::n2k::tests::more` | unit |
| 5 | `ingest/tests/contracts.rs`, `navcore` `contract/tests.rs` | unit |
| 6 | `ingest` `mapping::n2k::tests::more` | unit |
| 7 | `ingest/tests/n2k_recordings.rs` | characterisation |

## Changes to existing tests

The new rows change three locks, only by adding: the table digest of `n2k_store_behaviour.rs` (the first
60 rows still give the old digest), the lines of `n2k_store_behaviour.txt` for 127252, 127501, 127503,
127504, 127507, 127509, 128000, 129291, 130312, 130313 and 130316, and the entry counts of
`n2k_recordings.rs`.

## Out of scope

Records as statements (#507), radar targets (#445), autopilot state (#74).

## Sources

The vendored canboat 9.2.0 database; path names from the Signal K schema 1.8.6 and `n2k-signalk` 4.7.0
(Apache-2.0). No code was copied and no NMEA standard was read.
