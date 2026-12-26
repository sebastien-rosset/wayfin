# SPEC-0148: Writing NMEA 2000 payloads

- **Charter job:** Navigate
- **Issue:** part of #495
- **Builds on:** SPEC-0027 (field tables), SPEC-0042 (strings), ADR-0035 (codecs)

## User story

As the crew, I want the app to tell the autopilot where to steer over NMEA 2000, so it must be able to write
a message the same careful way it reads one.

## Design

`n2k::pgn::encode` writes the payload of one definition from named field values in SI units, with the same
field tables that `decode` reads. It writes no frames (`fast::split` does) and sends nothing.

A field that is not given is written as "not available". The encoder never guesses, rounds into a special
code, cuts a text or wraps a number: each of those is an error that names the field.

## Acceptance criteria

1. What is written decodes to the values given, to the resolution of each field, for every definition that
   has no value whose type is named by another field.
2. A field that is not given reads back as not available; reserved bits are ones and spare bits zeros; the
   fields that tell a definition from others of its number are written by the encoder.
3. A field that is not given and has no "not available" code is an error.
4. A value outside the limits of the field, too large for its bits, or equal to a special code is an error;
   so is a value of the wrong type, a number that is not finite, a text or bytes that do not fit, a field
   the definition does not have, and a value that contradicts a match field.
5. A repeating set is written repetition by repetition; its count field, when not given, is the number of
   repetitions.
6. A payload is at least as long as the definition's fixed length, and ends on a whole byte.
7. No input makes the encoder panic (fuzz target `n2k_encode`).

## Decisions

1. **A missing field with no "not available" code is an error**, not all ones. All ones in such a field reads
   as a value ("yes", or the highest code). Cost if wrong: a caller has to give a value it does not care about.
2. **Numbers are checked against the database's limits**, so the app cannot send what its own reader would
   refuse. Cost if wrong: a device that uses values past the stated limits cannot be imitated.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6 | `n2k::pgn::encode::tests` | unit, sweeping every definition |
| 7 | `crates/ingest/fuzz/fuzz_targets/n2k_encode.rs` | fuzz |

## Out of scope

Keyed values and group functions, whose layout another field names (tracked in a `deferred` issue); typed
message structs as input; joining a bus and sending.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
