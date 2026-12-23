# SPEC-0054: NMEA 2000: typed decoders for switch banks and load controllers

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew which of the boat's switched circuits are on, I want the switch bank and load
controller messages as plain values, so that a panel can show each circuit as on, off or not known, and never
shows a circuit it has no information about as off.

## Coverage goal

Part of #81, seventeenth group.

| PGN | Name | Value |
|---|---|---|
| 127500 | Load controller connection state and control | `LoadController` |
| 127501 | Binary switch bank status | `SwitchBankStatus` |
| 127502 | Switch bank control | `SwitchBankControl` |

127502 is a command on the bus. Reading it is reading what another device asked for: nothing here applies it,
sends it or switches anything.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the three numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **127501.** `SwitchBankStatus { instance, indicators }`: 28 `Option<bool>`, indicator 1 first; 0 is off, 1 is
   on, and the other two codes are `None`.
3. **127502.** `SwitchBankControl { instance, switches }`: 28 `Option<SwitchAction>`: 0 off, 1 on, 3 no change;
   code 2 (the database's "reserved") is `None`.
4. **127500.** `LoadController { sequence_id, connection_id, state, status, operational_status_control,
   pwm_duty_cycle, time_on, time_off }`: every field the number as sent (Decision 2).
5. **Absent stays absent.** A field that is unknown, out of range or reserved, or missing from a short payload,
   is `None`; never off and never zero.
6. Tests build payloads from the vendored definitions (`pgn::definitions`).
7. The `n2k_typed` fuzz target covers the three numbers.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **An indicator is `Option<bool>`, in an array of 28.** The status code 2 has no name in the database's table and
   3 is "unavailable"; both are `None`. Alternative: a three-state enum with an "error" state for 2. Trade-off: 2
   may mean a fault on a real device, and a panel would show "not known" for it. Recommendation: not known, until
   a source names it. Cost if wrong: an API change.
2. **127500's fields are numbers as sent.** The database names no values and no units for the state, the duty
   cycle or the times, and marks the PGN incomplete. Alternative: guess percent and seconds. Trade-off: a wrong
   unit. Recommendation: as sent. Cost if wrong: an enum or unit later.
3. **127502 is typed although it is a command.** Showing that another display asked for a circuit to change is
   information for the crew. Alternative: leave it undecoded so nothing can act on it. Trade-off: the safety rule
   is about AI code and outputs, and this crate only reads. Recommendation: type it. Cost if wrong: remove the
   variant.
4. **The three are marked incomplete in the database** (their interval is what is missing for 127501 and 127502)
   and are typed anyway (SPEC-0050 Decision 1). Cost if wrong: a layout change.

## Design

No UI. `ingest::n2k::typed::switches`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/switches/tests.rs`: every code on every one of the 28 positions, special values, short payloads, a loop
for panics.

## Changes to existing tests

`typed/power/tests.rs`, `each_pgn_gives_its_own_variant`: the list of untyped neighbours named 127500, 127501 and
127502, which are typed now; it takes 127495, 127496 and 127497 (still untyped) in their place.

## Out of scope

- Sending 127502 or any other command.
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 127500 to 127502 and the lookup tables `OFF_ON` and
`OFF_ON_CONTROL` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
