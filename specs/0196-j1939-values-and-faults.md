# SPEC-0196: J1939 engine values and fault codes

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0027, ADR-0035
- **Issue:** #736
- **Builds on:** SPEC-0176 (J1939 messages), SPEC-0092 (engines in the store), SPEC-0112 (engine warnings),
  SPEC-0192 (fault codes over several frames)

## User story

As a skipper whose engine speaks J1939, directly or through a gateway, I want its speed, temperatures,
pressures and hours in the same places as any engine's, and its fault codes to raise alerts, so that an
overheating engine is not silent because of the protocol it speaks.

## Values

The paths are those of SPEC-0092 and SPEC-0159, in SI units, from a source that ends with the PGN.

| PGN | Field | Path under `propulsion.engine{n}` |
|---|---|---|
| 61443 | load at current speed | `.engineLoad` |
| 61444 | speed; actual torque | `.revolutions`; `.engineTorque` |
| 61445 | current gear: below 0, 0, above 0 | `.transmission.gear`: `Reverse`, `Neutral`, `Forward` |
| 65253 | total hours | `.runTime` |
| 65257 | trip fuel | `.fuel.used` (m³, since the engine's own reset) |
| 65262 | coolant temperature; oil temperature | `.temperature`; `.oilTemperature` |
| 65263 | oil, fuel delivery and coolant pressure | `.oilPressure`; `.fuel.pressure`; `.coolantPressure` |
| 65266 | fuel rate | `.fuel.rate` |
| 65270 | boost pressure; intake manifold and exhaust gas temperature | `.boostPressure`; `.intakeManifoldTemperature`; `.exhaustTemperature` |
| 65271 | charging system potential | `.alternatorVoltage` |
| 65272 | transmission oil pressure; temperature | `.transmission.oilPressure`; `.transmission.oilTemperature` |

**Which engine.** A J1939 message names no engine. `{n}` is the instance that the same device gives for
its engine or transmission in NMEA 2000 (127488, 127489, 127493); without one, or when it has given two
different ones (one gateway for two engines), 1 for the source addresses
1 (engine 2) and 4 (transmission 2), and 0 for every other.

**Not stored:**

| Values | Why |
|---|---|
| total fuel used (65257), fuel economy (65266) | `fuel.used` is since a reset, which the total never has; economy is distance per volume by the engine's own idea of distance, which a boat's engine has not |
| fuel level and filter pressures (65276), battery potential and currents (65271) | the message names no tank or battery; a guessed one would overwrite what NMEA 2000 127505 and 127508 say of it |
| ambient conditions, cab and air inlet temperatures (65269, 65270) | measured at the engine or in a vehicle's cab: not the outside air or any cabin of a boat |
| idle and ECU hours, oil temperature 2 and 3, filter pressures, aftertreatment | no path of the store says them, and nothing reads them |
| previously active codes (65227) | they are not wrong now, so they are no alert, and no client asks for an engine's history |

## Fault codes

PGN 65226 lists every code that is active. Each is one alert.

- Kind `engine.fault`, or `transmission.fault` for the addresses 3 and 4; subject `engine{n}`; origin the
  sending device and the code (SPN and failure mode).
- Priority `alarm` while the message's red stop lamp is on, `warning` otherwise.
- Text: the name of the SPN where the database has one, with `SPN n, FMI f`. A code of the older layout
  has no readable SPN: `Unknown code, FMI f`.
- A code that a later message of the same device no longer lists is ended. A device that sends no 65226 for
  30 s leaves its alerts *unknown*, never ended (as SPEC-0112). A renamed device likewise.
- When a device's codes are now of another engine, those under the first are ended.
- At most 32 codes of one device are taken, as for other devices' alerts (SPEC-0111), so that one faulty
  device cannot fill the list. SPN 0 with FMI 0 is "no fault". All ones is padding.
- A message with no readable code and no "no fault" (cut short, or nothing available) is ignored.

## Acceptance criteria

1. **Given** each row of the table with its field present, **then** the path has the value; an absent or
   refused field gives nothing.
2. **Given** a device that has stated an instance, **then** its J1939 values and codes go to that engine;
   without one, the rule by address.
3. **Given** a 65226 with codes, **then** one alert for each, with priority and text by the rules above.
4. **Given** the same message again, nothing new; a code that is gone ends only its alert.
5. **Given** no faults (SPN 0, FMI 0) after codes, **then** all of that device's codes end. **Given** a
   message cut short or with nothing available, **then** nothing changes.
6. **Given** 30 s of silence, or a renamed device, **then** its codes are unknown.
7. **Given** 40 codes, **then** 32 alerts.
8. **Given** a fault broadcast over several frames on a gateway connection, **then** the alerts appear in
   the engine, and a client reads the values of the table from the store.
9. **Never panics** (fuzz targets `receive_n2k`).

SPEC-0176 criterion 11 (no J1939 value reaches the store) is replaced by this spec.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Which engine a J1939 message is of.** The rule above. Alternative: a setting for each connection, or
   store nothing without a stated instance. A gateway takes any address, so the second would lose a single
   engine's values. Cost if wrong: on a twin with two J1939 buses that state no instance and use other
   addresses than 1, both engines are `engine0` and the store shows the first heard. Alerts still come from
   both.
2. **Every J1939 device that lists faults is taken for an engine's.** Other controllers (an instrument
   panel) send the same message. Alternative: only addresses 0 and 1, which drops a gateway's codes.
   Recommendation: take all; the text names the fault. Cost if wrong: a panel's fault is filed under an
   engine.
3. **The red stop lamp makes an alarm, anything else a warning.** The message has lamps for the whole
   list, not for each code, so one red lamp raises every code listed. Alternative: a table of failure modes,
   which no public source gives. Cost if wrong: a minor code sounds with a grave one.
4. **Silence does not end a fault.** Some engines stop sending 65226 once nothing is wrong instead of
   saying so. Their codes then stay as unknown until a person acknowledges them.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 2 | `ingest` `mapping::n2k::tests::j1939` | unit |
| 3 to 7 | `navcore::engine_warnings::tests` | unit |
| 3, 8 | `engine` `inputs::tests::j1939` | unit |
| 9 | `crates/ingest/fuzz/fuzz_targets/receive_n2k.rs` | fuzz |

## Out of scope

- The J1939 values listed as not stored, for the reasons given there.
- Clearing codes: nothing is sent to an engine.

## Sources

- canboat 10.1.0 J1939 database (Apache-2.0): the fields, lamp values and SPN names.
- The `j1939` crate's address table (https://docs.rs/crate/j1939/latest/source/src/sa.rs): engine 1 and 2
  are addresses 0 and 1, transmission 1 and 2 are 3 and 4. No SAE text was read or copied.
