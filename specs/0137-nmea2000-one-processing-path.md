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

Paths are under `crates/ingest/src/`. A step that moves a check reads the function, not only this summary.

### Reading values (`n2k/pgn/decode.rs`, `n2k/typed.rs`, `n2k/typed/`)

| Check | Function | Applies to |
| --- | --- | --- |
| "Not available", "out of range", "reserved" and a short payload are absent | `pgn::decode` | all |
| Strings, repeating sets and counts stay within the payload | `pgn::decode` | all |
| Ratios within 0 to 1 or -1 to 1; rounding slack is clamped | `bounded` | engines, tanks, batteries, humidity, chargers, electric drive |
| Power factor within -1 to 1, with no slack and no clamp | `power_factor`, `reactive_power` | AC |
| Angles within a turn or half a turn; latitude within a quarter turn, with slack and clamp | `unsigned_angle`, `signed_angle`, `quarter_turn` | courses, winds, satellites, datum |
| A position is inside the globe with both halves, or absent; rounding slack is clamped | `position_in_range` | positions, AIS, routes, stations, man overboard |
| Negative speeds, distances, dilutions and delays refused | filters | AIS, GNSS, motion |
| Time of day under 86401 s, local offset within a day, altitude within 100 km | filters | time, GNSS, man overboard |
| A direction reference of "error" voids the angles that depend on it and keeps the rest | `direction_reference` | COG, navigation data, set and drift, man overboard, 129028, 129302, 130577, 127237 |
| A heading reference of "error" also voids deviation and variation | `heading` | 127250 |
| A wind angle without a known reference is absent | `wind`, `stations` | 130306, 130323, 130324 |
| AtoN "off position" means something only with a time stamp in seconds | `aton_report` | 129041 |
| Codes outside an enum are absent | `from_code` | most |
| All-ones names and event bytes, and the top three MMSI values of binary messages, are absent | `name`, `first_byte`, `ais_binary::mmsi` | alerts, windlass, AIS binary |
| A PGN number above the limit is refused | `pgn_number` | 59392, 59904 |
| AIS message type 62 or above refused; a data length under 16 bits or past the payload voids the application data | `ais_binary` | 129795, 129797 |
| AIS version above 3 refused | `class_a_static` | 129794 |
| DTE is a "not available" bit and is inverted; salinity is scaled to a ratio | `ais_extra`, `ais_static`, `stations` | 129040, 129794, 129798, 130321 |
| AIS text cut at `@` and trailing spaces; an empty text or waypoint name is absent | `ais_text`, `text`, `route::waypoint` | AIS, routes |

### Deciding what reaches the store (`mapping/`, `receive.rs`)

| Check | Where |
| --- | --- |
| Each path row has a timeout and a rank; this is what keeps a stale value from being shown as live | `mapping/n2k.rs` |
| A fix whose method is absent or not live gives no valid data, voids 129025 and 129026 of that device for 10 s, and gates altitude | `mapping/n2k.rs` (`fix_is_live`) |
| Only rudder instance 0; temperature, humidity and pressure only for a known source; wind speed and angle routed by reference; a depth offset goes to keel or surface by its sign; COG and heading only to the matching reference | `mapping/n2k.rs` |
| Man overboard: under 6 bytes is nothing, test mode is no emergency; an unknown or absent status means overboard (fails safe on purpose) | `mapping/n2k.rs` |
| Device alerts: a test trigger says nothing, normal or disabled ends it, an unknown state says nothing, an unknown type is a warning, no alert id or empty text says nothing | `mapping/n2k.rs` (`device_alert`) |
| Engine and transmission status of all ones is "not given"; a report needs an instance | `mapping/n2k.rs` (`status`) |
| An all-ones NAME is refused, an address of 254 or above holds no name, 512 names at most; a device whose identity changes loses its values and hands over its not-live state | `mapping/n2k.rs` (`claim`) |
| Instance absent or 16 and above fills nothing; only DC type "battery" fills capacity; a tank needs a known fluid | `mapping/n2k/power.rs` |
| Cross track error only with mode absent, autonomous or differential and navigation not terminated; a waypoint name only within 100 m of the listed place; time to go needs a live fix at most 5 s old and a positive result; 2048 names per device | `mapping/course.rs`, `mapping/course/memory.rs` |
| Own transmissions never become targets and only position reports set the own MMSI; no MMSI is nothing; freshness follows speed, status and beacon MMSI; a long-range report that is not current is marked outdated; ship type, IMO, draught or size of zero is absent; a size needs length and beam with offsets inside; a safety text with no destination is not read as a broadcast | `mapping/ais.rs`, `mapping/ais/n2k.rs` |
| A blank datum name says nothing | `receive.rs` (`message_datum`) |

A cross track mode or GNSS method that is sent and not recognised is not live (SPEC-0138 R2, fixed for
#500); one that is not sent says nothing.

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
- **Conversion** goes through statements (ADR-0035), never from one protocol to another, so the live, age
  and loop rules hold once. Relaying AIS, routes and DSC needs a decision first (#496).

## The plan

Each step is its own spec and pull request, and ships on its own.

Decoding and encoding for NMEA 0183, NMEA 2000 and Signal K, and time, follow ADR-0035. The steps are in
the order that builds each seam once.

| Step | What | Gate before it merges |
| --- | --- | --- |
| 1 (this spec) | Rename reports to messages, a message for every definition, lock the value checks | the lock recorded before the change is unchanged |
| 2 (#499, #502, SPEC-0138) | Lock the store checks: payload sweeps through the mapper, then the course and AIS sequences; state the rules for every protocol | recorded before any check moves; loosening a rule by hand makes it fail |
| 3 (#504, then #507) | Statements: the one thing a codec gives the engine, with subject, valid time and basis, for NMEA 0183 and 2000; values first (SPEC-0139), then records | both locks and what the NMEA 0183 tests assert unchanged; store budgets hold |
| 4 (#501, SPEC-0138) | One gate at the store with a contract for every path | every path a mapping fills has a contract; refused values counted over the recordings |
| 5 (#493) | Declared rules, applied to every message | every row of the first table has a rule or a named function; a test shows each rule gives the same result as the hand-written check |
| 6 (#494) | Hand-written decoders read messages and rules, one family per pull request | both locks unchanged; no test weakened; old code deleted in the same pull request |
| 7 (#492) | NMEA 2000 meaning layer: one table from message values to statements | the lock of step 2 unchanged |
| 8 (#505) | History: tracks of other vessels and own values, asked by subject and time; predictions computed on demand | a prediction is never stored or shown as live; budgets for size |
| 9 (#495, #150, #312) | Writing: NMEA 2000, NMEA 0183 and Signal K, each as its codec's two layers; the SPEC-0022 encoders and guard move onto statements | reading what was written gives the statement back; each codec lists what it cannot write; fuzz |
| 10 (#206, #496) | Relaying between the three | each condition of ADR-0013 rule 6 has a test |

Signal K input (#70) can be built any time after step 3, as a codec.

Cross-sample checks (jumps, impossible speeds: #120) and calibration and derived values (#128) stay in the
store, where they cover every protocol at once.

After step 6, one read stays outside the generated messages: the NAME of an address claim (60928) is
the payload's eight bytes as one identity, reserved bit and "not available" codes included, so putting it
together from the fields would change it (#524).

**Rules for every step.** No hand-written check is removed until the same input is shown to give the same
result through its replacement. A change of a lock is allowed only for a named rule with its reason, and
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
is a net, not a proof. It does not see a change to the rounding slack, to the empty waypoint name (the edges
do not reach past a string of variable length), or to a filter that today's unsigned fields can never
trigger. The decoders' own unit tests stay for those, and step 4 may not weaken them.

## Changes to existing tests

The number of typed messages read from the canboat recordings rises, because more definitions have a message.
The generator's tests follow the new choice of definitions.

## Out of scope

Steps 2 to 10, tracked in #497.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard was read or copied.
