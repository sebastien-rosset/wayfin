# SPEC-0149: Writing NMEA 2000 payloads

- **Charter job:** Navigate
- **Issue:** part of #495; keyed values, group functions and bit counts from #550
- **Builds on:** SPEC-0027 (field tables), SPEC-0042 (strings), SPEC-0091 (keyed values), SPEC-0093 (group
  functions), ADR-0035 (codecs)

## User story

As the crew, I want the app to tell the autopilot where to steer over NMEA 2000, so it must be able to write
a message the same careful way it reads one.

## Design

`n2k::pgn::encode` writes the payload of one definition from named field values in SI units, with the same
field tables that `decode` reads. It writes no frames (`fast::split` does) and sends nothing.

A field that is not given is written as "not available". The encoder never guesses, rounds into a special
code, cuts a text or wraps a number: each of those is an error that names the field.

## Acceptance criteria

1. What is written decodes to the values given, to the resolution of each field, for every definition.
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

### Keyed values

9. A value is written as the type, width and unit that the table gives for its key, with the key's codes for
   "not available", "out of range" and "reserved".
10. A record's length is written from the value: the bytes of the value and of the fields between the two. A
    length that is given and differs is an error, and so is a value too long for the length field.
11. A key that the table does not have, and a definition without a table, take the value as bytes, or none.
    Empty bytes are an error, since they would read back as no value. A value needs its key.

### Group functions

12. The caller names the values `value` and `selectionValue`, whatever field the number beside them names; a
    reader gets them back under that field's id. Each is written as that field, at its width rounded up to
    whole bytes, and held to the same limits and rules (SPEC-0140) as in its own definition. Rules that need a
    second field (a reference, a position pair) do not apply to a single value.
13. The counts of selection pairs and of parameters are written from the pairs given. The manufacturer and
    industry of the header are written only when the named number is proprietary.
14. A value whose width cannot be known (SPEC-0093 criterion 6, or a field that is itself keyed or nested) is
    an error. A pair without its number is an error; a pair without its value is written as a field that is not
    given (criteria 2 and 3).

### Binary data counted in bits

15. A count that is given may end inside the last byte of the data: it is more than 8 times one less than the
    number of bytes, and not more than 8 times that number. The last byte is written as given. Without a count,
    every bit of every byte is counted.

## What cannot be written

- A definition whose fixed fields are longer than its number carries, such as long fixed texts.
- A route or list longer than one payload: the caller splits it into several.
- A group function value that names a keyed or nested field: its width cannot be known, so the reader cannot
  read it either (SPEC-0093 criterion 6).

## Decisions

1. **A missing field with no "not available" code is an error.** Alternative: write all ones, which reads as
   a value ("yes", or the highest code). Recommendation: the error. Cost if wrong: a caller has to give a
   value it does not care about.
2. **What is written is judged by the reader's own rules.** Alternative: check only the database's limits.
   Recommendation: the reader's rules, so the app cannot send what it would itself refuse. Cost if wrong: a
   device that wants values past the limits cannot be imitated.
3. **A group function value is given as `value`, not under the id of the field it names.** Alternative: that
   field's id, as a reader reports it. Recommendation: `value`, because the number beside it already names the
   field, and two pairs may name the same one. Cost if wrong: a caller that copies a decoded message has to
   rename those values.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `n2k::pgn::encode::tests` | unit, sweeping every definition |
| 8 | `crates/ingest/fuzz/fuzz_targets/n2k_encode.rs` | fuzz |
| 9 to 11 | `n2k::pgn::encode::tests::keyed` | unit, sweeping every key |
| 12 to 14 | `n2k::pgn::encode::tests::group` | unit, sweeping every field |
| 15 | `n2k::pgn::encode::tests::bits` | unit |

## Out of scope

Typed
message structs as input; joining a bus and sending.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
