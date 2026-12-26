# SPEC-0140: NMEA 2000: declared rules for every message

- **Charter job:** Monitor
- **Issue:** #493, part of #497
- **Builds on:** SPEC-0137 (step 5)

## User story

As the crew, I want an impossible value from any device to be refused, not only from the devices that have a
hand-written decoder, so that garbage is never shown as a reading.

## How a rule is declared

A field has at most one rule, chosen in this order. Rules judge quantities and text, not codes.

1. **The project's table** (`crates/ingest/src/n2k/rules.rs`): by definition and field. It holds the checks of
   SPEC-0137 that the database does not state, or states differently.
2. **The database's range** (`RangeMin`, `RangeMax`), generated into the field tables. A supplement
   definition states one the same way, and a supplement correction may change one. A value more than half a
   step outside is refused; one within half a step is the rounding of the limit and is kept as sent.

Checks that cross fields are named functions of the same module: a position needs both halves; a direction
reference of "error" voids the angles that depend on it; a heading reference of "error" also voids deviation
and variation; a wind angle needs a known reference. The values of a group function (126208)
are judged by the database's range only.

## Behaviour

- `rules::apply` judges a decoded message. A refused value becomes `Value::Refused` with the reason, so a
  caller can tell it from "not available", "out of range" and "reserved". The message has no value for it.
- Generated messages (`typed::messages::decode`, `Typed::Message`) are built after the rules.
- Hand-written decoders are not changed: they move onto the rules in #494.

## The canboat ranges are enforced

Over every line of the recordings, 8.36 million quantities were read and 12,582 (0.15%) were outside their
range: 12,504 are one latitude and longitude of 922 degrees, a 64-bit "not available" that the database does
not list. The rest are times past a day, angles past a turn, positions past the poles, one pressure offset,
and 31 Furuno Navpilot rudder angles from 6.32 to 6.55 rad, above the stated turn.

## Acceptance criteria

1. A quantity outside its database range is refused, and the message has no value for it; within half a step
   it is kept as sent.
2. For every quantity that a hand-written decoder keeps or drops, the rules keep or refuse the same raw
   values. A difference is listed in the test with its reason.
3. A position with one half refused or absent has neither; the two reference errors and the wind reference
   void what they void today.
4. A refused value is told apart from the three special values.
5. A supplement may state and correct `RangeMin` and `RangeMax`.
6. No payload panics (`n2k_messages` fuzz target); the two locks are unchanged.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 3, 4 | `n2k::rules::tests` | unit |
| 2 | `crates/ingest/tests/n2k_rules.rs` | differential |
| 5 | `tools/tests/test_gen_pgn_tables.py` | unit |
| 6 | the fuzz target, `n2k_behaviour.rs`, `store_behaviour` | fuzz, characterisation |

## Out of scope

Moving the hand-written decoders (#494). Checks between samples (#120). Text and code checks that convert a
value for one use (AIS DTE, salinity, enumerations) stay with that use until #494.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
