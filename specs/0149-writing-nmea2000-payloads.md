# SPEC-0149: Writing NMEA 2000 payloads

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
2. A field that is not given reads back as not available: a text as empty, bytes of a fixed width as all
   ones, a count of bytes as zero. Reserved bits are ones and spare bits zeros; the fields that tell a
   definition from others of its number are written by the encoder.
3. A field that is not given and has no "not available" code is an error.
4. A value outside the limits of the field, too large for its bits, or equal to a special code is an error;
   so is a value of the wrong type, a number that is not finite, a text or bytes that do not fit, a field
   the definition does not have, a field given twice, and a value that contradicts a match field.
5. What the reader would refuse (SPEC-0140) or would read as another definition of the number is an error.
6. A repeating set is written repetition by repetition with none left out; its count field, when not
   given, is the number of repetitions.
7. A payload is at least as long as the definition's fixed length, ends on a whole byte, and is no longer
   than the way its number is sent carries (8, 223 or 1785 bytes).
8. No input makes the encoder panic (fuzz target `n2k_encode`, from payloads and from arbitrary values).

## What cannot be written

The first two are tracked in #550.

- Keyed values and group functions (their layout is named by another field).
- A number of bits that is not a whole number of bytes, in bytes that are counted in bits (AIS binary).
- A definition whose fixed fields are longer than its number carries, such as long fixed texts.
- A route or list longer than one payload: the caller splits it into several.

## Decisions

1. **A missing field with no "not available" code is an error.** Alternative: write all ones, which reads as
   a value ("yes", or the highest code). Recommendation: the error. Cost if wrong: a caller has to give a
   value it does not care about.
2. **What is written is judged by the reader's own rules.** Alternative: check only the database's limits.
   Recommendation: the reader's rules, so the app cannot send what it would itself refuse. Cost if wrong: a
   device that wants values past the limits cannot be imitated.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `n2k::pgn::encode::tests` | unit, sweeping every definition |
| 8 | `crates/ingest/fuzz/fuzz_targets/n2k_encode.rs` | fuzz |

## Out of scope

Keyed values and group functions, whose layout another field names (#550); typed
message structs as input; joining a bus and sending.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
