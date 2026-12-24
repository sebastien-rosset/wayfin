# SPEC-0093: NMEA 2000 group functions in the generic decoder

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026 (option 4)

## User story

As a sailor whose plotter commands the autopilot and sets up instruments over the bus, I want the engine to
read what a group function (PGN 126208) asks, sets or answers, so that it can be shown and logged.

## Behaviour

The six definitions of PGN 126208 that SPEC-0091 left out (request, command, read fields, write fields and
the replies to the last two) name another PGN and fields of it by their number, counting from 1 in the order
of that PGN's definition.

## Acceptance criteria

1. **The generator** includes a definition with `FIELD_INDEX` and `VARIABLE` fields when a `PGN` field with
   the id `pgn` comes before them. It may then have a second repeating set, and fields that are there only
   for a proprietary PGN.
2. **The proprietary fields** (manufacturer, reserved, industry) are read only when the named PGN is
   proprietary (61184, 65280 to 65535, 126720, 130816 to 131071).
3. **A value** is read as the field its index names: of the one definition of the named PGN, and for a
   proprietary PGN of the one with that manufacturer and industry, which a read or write names in its header
   and a request or command among its parameters (fields 1 and 3, laid out the same in every definition).
   The result carries that field.
4. **The width** of a value is that field's width rounded up to whole bytes, as canboat reads it; a string
   has its own length.
5. **Pairs** of a field number and its value repeat as often as their count says: the selection pairs first,
   then the parameters.
6. A value whose width cannot be known (no such PGN, more than one definition or none, no such field, a
   field without a width of its own) is `Value::Unknown`, and nothing after it is returned. So is a value
   that the payload cuts.
7. Nothing panics, whatever the payload; the fuzz target `n2k_decode` reaches every definition.

## Budgets

None.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `tools/tests/test_gen_pgn_tables.py::GroupFunctionTests` | unit |
| 2 to 6 | `n2k::pgn::decode::tests::group` | unit |
| 7 | `crates/ingest/fuzz/fuzz_targets/n2k_decode.rs` | fuzz |

The tests of SPEC-0027 and SPEC-0091 that say these definitions are left out change with this spec.

## Out of scope

- Acting on a group function, and sending one: #74.
- The name of a value whose names depend on another field (an indirect lookup): the number is given.
