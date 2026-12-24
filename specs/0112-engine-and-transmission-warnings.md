# SPEC-0112: Engine and transmission warnings

- **Charter job:** Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0026, ADR-0027
- **Issue:** #340
- **Builds on:** SPEC-0036 (127489), SPEC-0092 (engines in the store), SPEC-0099 to 0101

## User story

As a skipper motoring with the engine noise drowning its panel, I want low oil pressure or over temperature to
raise an alarm, so that I stop the engine in time.

## Behaviour

Each status bit that is set is one alert: kind `engine.<condition>` or `transmission.<condition>`, subject the
instance (`engine0`, `engine1`), origin the sending device and the bit. It ends when that device clears the
bit. A device that sends nothing for 30 s makes it *unknown*, never ended. A status word that the message does
not give changes nothing.

| Priority | Engine (127489) | Transmission (127493) |
| --- | --- | --- |
| alarm | check engine, over temperature, low oil pressure, low oil level, low fuel pressure, low coolant level, water flow, charge indicator, emergency stop, engine shutting down | over temperature, low oil pressure, low oil level |
| warning | low system voltage, water in fuel, high boost, rev limit, EGR, throttle sensor, warning level 1 and 2, power reduction, communication error | check transmission, sail drive |
| none | preheat indicator, maintenance needed, sub throttle, neutral start protect | |

The priority is the device's and does not change with time. The engine gains a typed decoder for 127493
(instance, gear, oil pressure, oil temperature, status).

## Acceptance criteria

1. **Given** 127489 with bits set, **then** one alert for each, with its priority and instance.
2. **Given** the same message again, **then** nothing new; a cleared bit ends only its alert.
3. **Given** bits of the "none" row, **then** nothing is raised.
4. **Given** the device falls silent, **then** its alerts are unknown.
5. **Given** two engines, or two devices reporting one engine, **then** their alerts are apart.
6. **Given** an unavailable or short status word, **then** nothing changes.
7. **Given** 127493 with each bit, **then** its alert; the decoder is checked against the vendored definitions.
8. **Given** any payload as 127493, **then** no panic (the `n2k_typed` fuzz target).
9. **Given** a replayed log of an engine overheating and recovering, **then** one alarm that ends.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6 | `navcore::engine_warnings::tests` | unit, manual clock |
| 7 | `ingest::n2k` typed tests | unit |
| 8 | `crates/ingest/fuzz` (`n2k_typed`) | fuzz |
| 9 | `engine` pipeline tests | replay |

## Out of scope

- Printing engine and tank values in the command-line report, the last item of #340: stays on #340.
- Engine values past a limit the crew sets: SPEC-0110.
- NMEA 0183 has no engine status words.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One fault can show twice** when a device sends both an alert PGN (SPEC-0111) and a status bit. The issue
   asks for once, but nothing in the messages says which alert belongs to which bit, and hiding the bits of a
   device that sends alert PGNs could hide a second fault. Alternative: hide them. Recommendation: show both.
2. **The table of priorities.** Alternative: every bit an alarm, which makes "maintenance needed" wake the
   crew. Cost if wrong: one table.
3. **30 s of silence.** 127489 is sent twice a second. Cost if wrong: one constant.
