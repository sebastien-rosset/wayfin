# SPEC-0252: Relaying engine data from the engine's own bus to NMEA 2000

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013 (rules 1, 3, 4 and 6, the last as changed for this spec)
- **Issue:** #1100
- **Builds on:** SPEC-0160 (relaying), SPEC-0196 (J1939 engine values), SPEC-0251 (sending on a CAN
  interface)

## User story

As a skipper whose engine speaks J1939 and whose boat computer is wired to it, I want its speed,
temperatures and pressures on my chartplotter, without buying an engine gateway.

## Settings

A `socketcan` connection says that it is on an engine's own bus, and a connection to the boat's network
asks for the engine's values:

```toml
# can0.toml: the boat's NMEA 2000 network
kind = "socketcan"
interface = "can0"
relay = ["engine"]
```

```toml
# can1.toml: the engine
kind = "socketcan"
interface = "can1"
engine_bus = true
```

`engine_bus` promises that nothing of the boat's network is on that interface. The engine never writes to
such a connection. Another document for the same interface without it is a mistake in the settings.

## What is written

`engine` is a kind of `relay` for NMEA 2000 targets. Its values are those that J1939 messages (SPEC-0196)
of an engine bus connection gave the paths under `propulsion.engine{n}`, `n` 0 or 1.

| PGN | Fields | At most | Written when |
|---|---|---|---|
| 127488 | instance `n`, speed, boost pressure | 10 a second | a new speed is read |
| 127489 | instance `n`, oil pressure and temperature, temperature, alternator potential, fuel rate, total hours, coolant pressure, fuel pressure, load, torque, the first status word from the fault codes, the second as 0 | 2 a second | a new value of one of these is read |
| 127493 | instance `n`, gear, transmission oil pressure and temperature, status from the transmission's fault codes | 2 a second | a new value of one of these is read |

A field whose path has no fresh and good value from that device is written as not available. Load, torque
and fuel rate are worked out by the engine's own computer and count like the rest.

## Acceptance criteria

1. **Given** a `socketcan` document, **then** `engine_bus = true` parses, and with it `course_output`, `relay`
   and `alert_output` are refused; on another kind `engine_bus` is refused; `relay = ["engine"]` is refused
   on an NMEA 0183 connection.
2. **Given** a new J1939 engine speed on an engine bus, **then** it is the value of its path, also on a path
   that NMEA 0183 sentences fill too, and one 127488 is written to each connection
   that asks for `engine`, and reads back as the same speed and engine.
3. **Given** J1939 temperatures, pressures, hours, fuel rate, voltage, load or torque, **then** a 127489 is
   written that reads back to the same values, with the others not available and no warning raised.
4. **Given** the same values from a connection that is not an engine bus, or from NMEA 2000 engine
   messages, **then** nothing is written.
5. **Given** another source of 127488 or 127489 for that engine is live (an engine gateway on the boat's
   network), **then** nothing is written for that engine.
6. **Given** a value that is stale or not of good quality, **then** its field is not available; with no
   field left, nothing is written.
7. **Given** the engine stops, **then** nothing more is written and no `relay.stopped` caution is raised; a
   write that fails raises it as for other kinds.
8. **Given** a log being played, **then** nothing is written.
9. **Given** fault codes (PGN 65226) of the engine on its bus, **then** the first status word of the next
   127489 has "check engine" set, and for the codes below also the bit that names the fault; 127493 has the
   same for a transmission's codes. A list not repeated for 5 s raises nothing.

   | Fault (SPN, too high: FMI 0, 15, 16; too low: FMI 1, 17, 18) | Bit |
   |---|---|
   | coolant temperature high (110); oil pressure low (100); oil level low (98) | over temperature; low oil pressure; low oil level |
   | fuel delivery pressure low (94); battery potential low (158, 168); coolant level low (111) | low fuel pressure; low system voltage; low coolant level |
   | water in fuel high (97); charging potential low (167); boost high (102); speed high (190) | water in fuel; charge indicator; high boost pressure; rev limit exceeded |
   | transmission oil temperature high (177); pressure low (127); level low (124) | over temperature; low oil pressure; low oil level |

10. **Given** a J1939 gear, transmission oil pressure or temperature on an engine bus, **then** one 127493
    is written that reads back to the same values; another live source of 127493 silences it as in
    criterion 5.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The user says which interface is the engine's.** SPEC-0160 writes nothing from NMEA 2000 to NMEA
   2000 because two connections may be one bus. Alternatives: guess from the PGNs, which an engine gateway
   on the boat's network would defeat; or ask on the target connection. Recommendation: `engine_bus` on the
   source, which also lets the engine refuse to write to the engine. Cost if wrong: a user who sets it on a
   boat network bus gets their own values written back once per report.
2. **A message repeats the values that are still fresh.** It carries several values that arrive in
   different J1939 messages, and a display blanks a gauge whose field says "not available". So each
   message holds every value that is still fresh, and one that the engine stops reporting is repeated until
   it goes stale (5 s). This needs the change to ADR-0013 rule 6 that goes with this spec. Alternative:
   only the new values, and gauges that flicker. Cost if wrong: a value up to 5 s old on a gauge.
   The limits are 10 a second, the rate of 127488, and 2 a second, the rate of 127489.
3. **The warnings are the fault codes that name them.** The two status words have no "not available", and
   all ones raises every warning. Any listed code raises "check engine", and a code whose number and failure
   mode say which fault it is raises that bit too; the lamps of 65226 raise nothing more, since they are for
   the whole list. Alternative: only "check engine", which tells a skipper less. Cost if wrong: a maker that
   uses these numbers otherwise raises the wrong flag; the alert still names the code.
4. **Engines 0 and 1.** More than two engines on J1939 is not a yacht. Cost if wrong: a third engine is
   read and not relayed.
5. **A silent engine is not a fault.** An engine that is switched off says nothing, and the watchdog of the
   other kinds would raise a caution all the time under sail. Cost if wrong: a broken engine bus is noticed
   by the absence of values only.

## Design

`ingest::output` gets the two values and their messages; `engine::inputs::relay` composes them from the
store. No new dependency. No UI.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 | `engine::inputs::documents::tests` |
| 2, 3 | `ingest::output::relay::tests` |
| 2 to 10 | `engine::inputs::tests` |
| 9 | `ingest::output::relay::tests` |

## Out of scope

- A test with a real engine and chartplotter: #74.
- NMEA 0183 sentences for engine values.

## Sources

canboat (Apache-2.0) for the message layouts, as vendored.
