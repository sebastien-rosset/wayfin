# SPEC-0076: The own MMSI as a setting

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014

## User story

As a skipper, I want to tell the app my boat's MMSI, so that my own boat is never shown or alarmed as another
ship, also with a receiver that does not say which reports are mine.

## Rules

- The engine takes `--own-mmsi=NNNNNNNNN`, among the connections in any place.
- It is nine digits, not all zero, and not of a distress beacon (970, 972, 974). Anything else, or a second
  `--own-mmsi`, stops the engine with a message.
- With it, the target of that MMSI is marked as the own vessel, for as long as the engine runs, and **no other
  target is**: what a transponder says the own MMSI is (SPEC-0066, SPEC-0072) is not used.
- Without it, the own MMSI is learnt from the transponder as before.

## Acceptance criteria

1. **Given** the setting, **then** the target of that MMSI is marked whether it was heard before or after, and still
   after more than 20 minutes without a transponder's report.
2. **Given** the setting and a transponder that says another MMSI, **then** only the target of the setting is marked.
3. **Given** the setting is taken away, **then** what the transponders said marks the targets again.
4. **Given** each valid and invalid argument, **then** it is taken or refused as said.
5. **Given** a log with the own ship's report and the setting, **then** the engine prints that target as the own vessel.

## Design

No UI. `Store::set_own_mmsi` holds the setting; `Pipeline::set_own_mmsi` and `Inputs::set_own_mmsi` pass it on;
`engine::inputs::settings::own_mmsi` reads the argument.

## Budgets

None of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `navcore::targets::tests` | unit, manual clock |
| 4 | `engine::inputs::settings::tests` | table-driven |
| 5 | `crates/engine/tests/binary.rs` | integration |

## Out of scope

- Saving the setting and changing it from a screen: #211.
- A warning when the transponder says another MMSI: #272.

## Sources

ITU-R M.1371 as recorded in SPEC-0066 (the ranges of the distress beacons).
