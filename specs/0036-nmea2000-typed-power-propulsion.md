# SPEC-0036: NMEA 2000: typed decoders for engines, batteries and tanks

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As a skipper watching the boat while away from the helm, I want the engine speed, temperatures and
pressures and its warning lights, the state of each battery and the level of each tank, from NMEA 2000, as
plain values in SI that say which engine, which battery and which tank they are, so that a low oil pressure, a
flat battery or an empty fuel tank is shown as that, and a missing or impossible reading is never shown as a
number.

## Coverage goal

Part of #81, third group. SPEC-0028 (navigation) and SPEC-0035 (environment) turned PGNs into typed values;
this spec does the five power and propulsion PGNs of #81:

| PGN | Name | Value |
|---|---|---|
| 127488 | engine parameters, rapid update | `EngineRapid` |
| 127489 | engine parameters, dynamic (a fast packet) | `EngineDynamic` |
| 127505 | fluid level | `FluidLevel` |
| 127506 | DC detailed status (a fast packet) | `DcStatus` |
| 127508 | battery status | `Battery` |

The transmission PGN (127493), the charger and inverter PGNs and the AC PGNs of #81's "beyond the above" row are
later groups. The time of a message is `Message.time` (SPEC-0024) and is not part of these values. Decoding
reads the payload as the database lays it out; assembling a fast packet is `n2k::fast`.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the five numbers (when
   `pgn::decode` gives a message), and keeps returning what it did for every other number.
2. **127488.** `EngineRapid { instance, speed, boost_pressure, tilt_trim }`: `speed` in rad/s (the database counts
   revolutions per minute; rad/s is SI), `boost_pressure` in pascal, `tilt_trim` a ratio in [-1, 1], the sign as
   sent (the database does not say which way is up).
3. **127489.** `EngineDynamic { instance, oil_pressure, oil_temperature, temperature, alternator_potential, fuel_rate,
   total_hours, coolant_pressure, fuel_pressure, status1, status2, load, torque }`: pascal, kelvin, kelvin,
   volts, `fuel_rate` in m^3/s, `total_hours` in seconds, pascal, pascal, the two sets of
   flags (criterion 4), `load` a ratio in [0, 1] and `torque` a ratio in [-1, 1].
4. **Engine flags.** `EngineStatus1` and `EngineStatus2` keep the 16 bits as sent (`bits()`), and name them as the
   database does: `EngineWarning` for status 1 (bit 0 check engine, 1 over temperature, 2 low oil pressure, 3 low oil
   level, 4 low fuel pressure, 5 low system voltage, 6 low coolant level, 7 water flow, 8 water in fuel, 9 charge
   indicator, 10 preheat indicator, 11 high boost pressure, 12 rev limit exceeded, 13 EGR system, 14 throttle position
   sensor, 15 emergency stop) and `EngineCondition` for status 2 (bit 0 warning level 1, 1 warning level 2, 2 power
   reduction, 3 maintenance needed, 4 engine comm error, 5 sub or secondary throttle, 6 neutral start protect,
   7 engine shutting down). `contains(flag)` tells whether a bit is set and `flags()` lists the set ones in bit order;
   the bits of status 2 above bit 7 are in `bits()` and are named by nothing.
5. **127505.** `FluidLevel { instance, fluid, level, capacity }`: `instance` the tank's number as sent, `fluid` a
   `FluidType` (fuel, fresh water, gray water, live well, oil, black water), `level` a ratio in [0, 1], `capacity` in
   m^3.
6. **127506.** `DcStatus { instance, dc_type, state_of_charge, state_of_health, time_remaining, ripple_voltage,
   remaining_capacity }`: `dc_type` a `DcType` (battery, alternator, convertor, solar cell, wind generator),
   `state_of_charge` and `state_of_health` ratios in [0, 1], `time_remaining` in seconds, `ripple_voltage` in volts,
   `remaining_capacity` in coulombs (the database counts ampere hours).
7. **127508.** `Battery { instance, voltage, current, temperature }`: volts, amperes with the sign as sent (the database
   does not say which direction is positive), kelvin.
8. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a short
   payload, is `None`; never zero, never the last value. An `instance` is the number as sent, `None` when unknown.
   A flag set (`status1`, `status2`) is `None` when its 16 bits are missing, and all-clear is `Some` with no bit set.
9. **A ratio outside its range is absent** (Decision 2): a tilt or trim and a torque outside [-1, 1], a load, a
   level, a state of charge or a state of health outside [0, 1]; a rounding error of at most 1e-9 at a limit is
   pulled back to the limit.
10. **A code not in a table is `None`**: the fluid type and the DC type; the value of every other field is kept.
11. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
    (`pgn::definitions`), not from a second copy of it.
12. The `n2k_typed` fuzz target covers the five numbers: every number it returns is finite and every ratio is in its
    range.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The status bits are decoded into named flags, with the raw bits kept.** These are the engine's own warning
   lights: low oil pressure, over temperature, water in fuel. Now: named flags beside the raw bits. Alternative: only
   the raw `u16`, left for the alert layer. Trade-off: raw bits push the bit table to every consumer and a wrong copy
   of it is a wrong warning; the flags are 24 names from the database. The names are not a judgement of what an
   alarm is: nothing here reaches an alarm or the autopilot (CLAUDE.md safety rule), the alert layer decides.
   Recommendation: flags and raw bits. Cost if wrong: a name changed.
2. **A ratio outside its range is absent, not clamped.** The raw percentages are signed 8 bits (127 percent) and the
   level goes to 131 percent. Alternative: clamp. Trade-off: a clamped level hides a sender fault as a full tank.
   Recommendation: absent, as SPEC-0035 Decision 2. Cost if wrong: one `clamp`.
3. **No range check on temperatures, pressures, voltages, currents and rates beyond the field's own.** A current is
   signed on purpose (charging, discharging), an alternator potential and a fuel rate are signed in the database, and
   the database gives no limit; a limit chosen here would be a guess about every engine and battery.
   Recommendation: none. Cost if wrong: a limit per kind later.
4. **The engine speed is in rad/s, not revolutions per minute.** SI inside (ADR-0013); a head converts. Cost if
   wrong: a view shows radians per second until it converts; the conversion of the database is `to_si`.
5. **The engine instance stays a number.** The database names 0 as "single engine or dual engine port" and 1 as
   "dual engine starboard", and the numbers go above 1 on boats with more engines; a name would be wrong for them.
   Recommendation: a number. Cost if wrong: an enum added over it.
6. **Five PGNs in one pull request,** as SPEC-0028 and SPEC-0035 did: they share the helpers and the ratio rule.
   Cost if wrong: split the pull request.
7. **An all-ones status word is kept as sent.** The database gives no "unknown" value for the two flag fields, so
   0xFFFF is 16 warnings set, not a missing value. Alternative: read it as unknown, as most 16-bit fields do.
   Trade-off: reading it as unknown could hide sixteen real warnings; reading it as set shows a warning storm
   from a sender that means "not available", which is noisy and safe. Recommendation: as sent; the raw bits are in
   `bits()` for a consumer that knows its sender. Cost if wrong: one condition.
8. **This pull request is stacked on SPEC-0035** (it reuses the helpers `ratio`, `instance` and `source` of the
   environment module and adds variants to the same `Typed` enum); its base is that branch until SPEC-0035 merges.

## Design

No UI. `ingest::n2k::typed::power`, re-exported from `ingest::n2k::typed`: the five structs, the enums and the two
flag types, one function per PGN. The helpers of SPEC-0028 and SPEC-0035 are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/power/tests.rs`: for each PGN a payload built with `pgn::definitions` and checked in SI; every bit of the
two flag sets (set alone, and the others clear), the bits above the named ones; every code of the two lookups and a
code outside them; unknown, out of range, reserved and short payloads; each ratio limit (just inside, just outside,
the rounding slack).

One existing test changes, for a reason the spec gives: `a_number_outside_the_table_is_not_typed` of SPEC-0028
expects 127489 to be outside the table; it now is inside, so that line is replaced by 127493 (transmission
parameters), which stays outside, and the 127489 case moves to the tests of this spec.

## Out of scope

- Transmission parameters (127493), chargers, inverters, AC power and the other power PGNs: later groups on #81.
- Names for the other lookups of the database: #161.
- Alarms from the flags, and mapping into the store: #121 and the alert layer.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the five PGNs and the lookup tables `TANK_TYPE` and
`DC_SOURCE` and the bit tables `ENGINE_STATUS_1` and `ENGINE_STATUS_2` (legal question in SPEC-0026 Decision 6). No
NMEA standard was read or copied.
