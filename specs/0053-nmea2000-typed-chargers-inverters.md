# SPEC-0053: NMEA 2000: typed decoders for chargers, inverters, batteries and generator start

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew what the chargers, inverters, batteries and generator are doing and how they are
set, I want those messages as plain values, so that a panel can show a state, a mode and a setting, and one the
sender does not have is never shown as off or zero.

## Coverage goal

Part of #81, sixteenth group.

| PGN | Name | Value |
|---|---|---|
| 127507 | Charger status | `ChargerStatus` |
| 127509 | Inverter status | `InverterStatus` |
| 127510 | Charger configuration status | `ChargerConfiguration` |
| 127511 | Inverter configuration status | `InverterConfiguration` |
| 127512 | Automatic generator start configuration | `AgsConfiguration` |
| 127513 | Battery configuration status | `BatteryConfiguration` |
| 127514 | Automatic generator start status | `AgsStatus` |

These are reports. Nothing here configures, switches, starts or stops a charger, an inverter or a generator, sends
a message or raises an alarm.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the seven numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. Each value has the fields of the database's definition. A lookup field is an enum with exactly the database's
   codes; the off/on and no/yes fields are `Option<bool>`.
3. Times are seconds, power watts, capacity coulombs, and a percentage a ratio. The charge current limit and the
   charge efficiency are in [0, 1].
4. A battery's nominal voltage is in volts: 6, 12, 24, 32, 36, 42 or 48.
5. **Absent stays absent.** A field that is unknown, out of range or reserved, outside its table or range, or
   missing from a short payload, is `None`; never zero, never off.
6. Tests build payloads from the vendored definitions (`pgn::definitions`).
7. The `n2k_typed` fuzz target covers the seven numbers: numbers are finite and the two bounded ratios are in
   [0, 1].

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The nominal voltage is a number of volts, not an enum.** The database's table is a list of voltages.
   Alternative: an enum `V12`, `V24`. Trade-off: every consumer would turn it back into a number. Recommendation:
   volts. Cost if wrong: an API change.
2. **The charge current limit and the charge efficiency outside [0, 1] are absent**, as other ratios of `typed`
   are. The field can hold up to 252 %. Alternative: keep it. Trade-off: a limit above 100 % on a panel.
   Recommendation: absent. Cost if wrong: a sender's odd value is not shown.
3. **The temperature coefficient is a signed ratio as sent**: the database says "%" and not per what. Alternative:
   assume per kelvin. Recommendation: as sent; no head computes with it before a source settles it. Cost if
   wrong: a documented unit.
4. **127512 and 127514 are typed although the database marks them incomplete** (only sample data is missing), as
   for the alerts (SPEC-0050 Decision 1). Cost if wrong: a layout change.
5. **Seven PGNs in one pull request**, one family. Cost if wrong: split it.

## Design

No UI. `ingest::n2k::typed::chargers`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/chargers/tests.rs`: every code of every lookup and the codes beyond; every field of every PGN and its
special values; the ratio and voltage limits; short payloads; a loop for panics.

## Changes to existing tests

`typed/power/tests.rs`, `each_pgn_gives_its_own_variant`: the list of untyped neighbours named 127510, 127507 and
127509, which are typed now; it takes 127500, 127501 and 127502 (the switch banks, still untyped) in their place.

## Out of scope

- Switch banks (127500 to 127502), and any command to a charger, inverter or generator.
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the seven PGNs and their lookup tables (legal question
in SPEC-0026 Decision 6). No NMEA standard was read or copied.
