# SPEC-0137: NMEA 2000: one processing path for every PGN

- **Charter job:** Monitor
- **Issue:** part of #81 and #497
- **Builds on:** SPEC-0027 (field tables), SPEC-0057 (supplement), SPEC-0128 (generated messages)

## User story

As the crew, I want every value my boat sends to be read the same careful way, whether it is a depth, a
thruster or a device the public database does not know, so that the app can use it, show it and pass it on
without ever showing a wrong or stale value as live.

## Where we are

A payload is read in three places that only partly meet. Before this spec 403 definitions had a generated struct; step 1 gives one to 546, every one with a named value.

1. **Fields.** `n2k::pgn::decode` reads any definition from tables generated from canboat merged with our
   supplement. It tells apart "not available", "out of range" and "reserved". It converts to SI.
2. **Messages.** One generated struct for each definition (SPEC-0128). Special values are absent. No other check.
3. **Hand-written decoders.** About 135 numbers, with the checks below. Only these reach the store.

## The checks that exist today, and must not be lost

| Check | Where it is now | Numbers |
| --- | --- | --- |
| Special values and short payloads are absent | field reader | all |
| Ratios within 0 to 1 or -1 to 1, with rounding slack clamped | `bounded` | engines, tanks, batteries, humidity, chargers, electric drive, power factor |
| Angles within a turn, latitude within a quarter turn | `unsigned_angle`, `signed_angle`, `quarter_turn` | headings, courses, winds, satellites, datum |
| Positions inside the globe, both halves or neither | `position_in_range` | positions, AIS, routes, stations, man overboard |
| Negative speeds, distances, dilutions and delays refused | filters | AIS, GNSS, motion |
| Time of day under 86401 s, local offset within a day, altitude within 100 km | filters | time, GNSS, man overboard |
| A reference marked "error" voids the angles that depend on it, and keeps the rest | `direction_reference` | COG, heading, navigation data, set and drift, man overboard |
| A wind angle without a known reference is absent | `wind`, stations | 130306, 130323, 130324 |
| A value that only means something with another (AtoN off position needs a time stamp) | code | 129041 |
| Codes outside the enum are absent, not passed on | `from_code` tables | most |
| Sentinels that are not the database's (all-ones MMSI, name, event byte) | code | AIS binary, alerts, windlass, address claim |
| Corrections of sense or scale (DTE "not available" bit, salinity to ratio) | code | 129040, 129794, 129798, 130321 |
| AIS text cut at `@` and padding | `ais_text` | AIS |
| Strings, repeating sets and counts bounded by the payload | field reader | all |
| Fix methods that are not live never reach the store, and void rapid positions | store mapping | 129025, 129026, 129029 |

## The design

Four layers, each with one job. A layer only reads the one below it.

| Layer | Holds | Written by |
| --- | --- | --- |
| 1. Definitions and fields | the wire layout, SI values, why a value is absent | generated from canboat and the supplement |
| 2. Message | one struct per definition, nothing judged | generated |
| 3. Rules | the checks above, declared per field; code only where a rule crosses fields | written by hand, one place |
| 4. Use | typed values, store paths, screens, encoders for other protocols | written by hand |

- **Extensions.** A device canboat does not know is added to the supplement. It then has fields, a message,
  a place for rules and, later, an encoder, with no other code. Loading definitions at run time stays ruled
  out (ADR-0026 decision 5).
- **Conversion** goes through the store for measured values (ADR-0013 rule 6), never from one wire format
  to another, so the live, age and loop rules hold once. NMEA 0183 and Signal K keep their own readers and
  writers. AIS, routes and DSC need a decision first (#496).

## The plan

Each step is its own spec and pull request, and ships on its own.

| Step | What | Gate before it merges |
| --- | --- | --- |
| 1 (this spec) | Rename reports to messages, a message for every definition, lock today's checks | behaviour lock equal to the one recorded before the change |
| 2 (#493) | Declared rules, applied to every message | every row of the table above has a rule or a named function; lock unchanged |
| 3 (#494) | Hand-written decoders read messages and rules, one family per pull request | lock unchanged; old code deleted in the same pull request |
| 4 (#492) | One table maps message values to store paths | store updates from the recordings recorded first, then unchanged |
| 5 (#495) | Encode NMEA 2000 | decode(encode(m)) equals m for every definition; fuzz |
| 6 (#206, #496) | Convert between NMEA 2000, NMEA 0183 and Signal K | each condition of ADR-0013 rule 6 has a test |

Cross-sample checks (jumps, impossible speeds: #120) and calibration and derived values (#128) stay in the
store, where they cover every protocol at once.

**Rules for every step.** No hand-written check is removed until the same input is shown to give the same
result through its replacement. A change of the lock is allowed only for a named rule with its reason, and
is listed in the pull request under "Decisions".

## Acceptance criteria (step 1)

1. `typed::messages::decode` reads every definition that has a payload of its own: all but the range
   fallbacks, definitions that carry nothing but unnamed data, a proprietary one that names no maker,
   and group functions (SPEC-0093 reads those as fields).
2. A definition that no group of `data/nmea2000/messages.json` names has a message in the `core` group, so
   an addition to the supplement needs no list.
3. A number with a hand-written decoder gives exactly what it gave before: `tests/n2k_behaviour.txt`, recorded
   on the branch this one starts from, is unchanged.
4. A number without one gives `Typed::Message`.
5. No payload panics (fuzz target `n2k_messages`).

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `n2k::typed::messages::tests` | unit |
| 2 | `tools/tests/test_gen_n2k_messages.py` | unit |
| 3 | `crates/ingest/tests/n2k_behaviour.rs` | characterisation |
| 4 | `n2k_recordings.rs` counts | recorded logs |
| 5 | `crates/ingest/fuzz/fuzz_targets/n2k_messages.rs` | fuzz |

The lock runs each field of each definition of a hand-written number at its edges, then random payloads. It
is a net, not a proof: a limit moved by one step can slip past it, which the decoders' own unit tests cover.

## Changes to existing tests

The number of typed messages read from the canboat recordings rises, because more definitions have a message.
The generator's tests follow the new choice of definitions.

## Out of scope

Steps 2 to 6, tracked in #497.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
