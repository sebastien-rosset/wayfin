# SPEC-0045: NMEA 2000: typed decoders for AIS position reports

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew the ships around them, I want the position reports that an AIS receiver puts on
the NMEA 2000 bus as plain values in the same vocabulary as the ones read from NMEA 0183, so that a target
heard on either network is one kind of target, and a speed, a course or a position that the message does not
have is never shown as zero.

## Coverage goal

Part of #81, ninth group: the first two of the AIS PGNs.

| PGN | Name | Value |
|---|---|---|
| 129038 | AIS class A position report (fast packet) | `AisClassAPosition` |
| 129039 | AIS class B position report (fast packet) | `AisClassBPosition` |

The other AIS PGNs (129040, 129041, 129793, 129794, 129809, 129810 and the binary ones) are later specs of #81.
Reading a report does not transmit anything: nothing here reaches an AIS transponder.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the two numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **129038.** `AisClassAPosition { header, position, high_accuracy, raim, time_stamp,
   course, speed, heading, rate_of_turn, nav_status, maneuver, sequence_id }`, every field an `Option`:
   - `header` an `AisHeader { message_type, repeat, mmsi, transceiver }` (SPEC-0047): `message_type` and `repeat`
     the numbers as sent, `mmsi` an `ais::Mmsi`; `sequence_id` the number as sent;
   - `position` a `geodesy::Position` made of the latitude and the longitude together, `None` when either is
     unknown or out of range (as for 129025);
   - `course` and `heading` an `Angle` from 0 up to a full turn, `speed` in metres per second, `rate_of_turn` in
     radians per second, positive to starboard;
   - `high_accuracy` and `raim` a `bool`; `time_stamp` an `ais::TimeStamp` (a second from 0 to 59, then the four
     special values 60 to 63); `maneuver` an `ais::Maneuver`; `nav_status` an `ais::NavStatus`;
   - a code that is not in the database's table is `None` (Decision 2).
3. **129039.** `AisClassBPosition { header, position, high_accuracy, raim, time_stamp,
   course, speed, heading, sequence_id, carrier_sense, has_display, has_dsc, whole_band, accepts_message_22,
   assigned }`: the shared fields as for 129038, and the six flags as `Option<bool>` with the meaning of
   `ais::ClassBPosition`: `carrier_sense` true for a carrier-sense unit and false for SOTDMA, `whole_band` true
   for the entire marine band, `assigned` true for the assigned mode.
4. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero, never the last report's value. A one-bit flag that the payload does
   not hold is `None`, not false.
5. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`), not from a second copy of it.
6. The `n2k_typed` fuzz target covers the two numbers: every position is in range, every angle is within a full
   turn and every speed is finite and not negative.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **New structs of `Option` fields that use the types of the NMEA 0183 AIS decoder (`Mmsi`, `NavStatus`,
   `TimeStamp`, `Maneuver`), not the 0183 structs themselves.** A target heard on both networks should be one
   vocabulary for the store (#121). The 0183 structs have plain fields (`raim: bool`, `status: NavStatus`) that
   cannot say "the payload did not hold this", and a missing value must not become false. Alternative: fill the
   0183 structs and use `NavStatus::Undefined` and `false` for what is missing. Trade-off: a consumer could not
   tell "RAIM not in use" from "no RAIM bit". Recommendation: the new structs now; the store maps both to one
   target. Cost if wrong: one conversion function later.
2. **A navigation status the database does not list (13) is `None`, and the unknown value (15) is `None`.** The
   0183 enum has `Reserved` and `Undefined` for them. Alternative: map both. Trade-off: the database does not
   list code 13, and "undefined" and "unknown" are the same absence here. Cost if wrong: two variants.
3. **The rate of turn is a plain number in radians per second.** The 0183 type has two variants for a turn
   beyond the range of the sentence; the NMEA 2000 field has its own wider range and the database gives no such
   sentinel. Alternative: reuse the enum. Trade-off: a variant that this field never produces. Cost if wrong: a
   variant.
4. **The communication state (19 bits) and the transceiver information are not typed here.** They are the TDMA
   slot bookkeeping of the transponder, which a chartplotter does not draw. They go to a `deferred` issue, linked
   below. Cost if wrong: two fields.
5. **Two PGNs in one pull request.** The class B report is the class A report with other flags; they share the
   whole reading. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::ais`, re-exported from `ingest::n2k::typed`: `AisClassAPosition`,
`AisClassBPosition` and one function per PGN. The lookups map to the existing enums with small private
functions. The helpers of SPEC-0028, SPEC-0038 and SPEC-0043 are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/ais/tests.rs`: a payload built with `pgn::definitions` for each PGN; every code of the lookups and
the codes beyond them; every field's unknown, out-of-range and reserved values; positions at the edges and
beyond; the flags of class B; short payloads; a loop over the two numbers for panics.

## Out of scope

- The communication state and the transceiver information: SPEC-0080.
- The other AIS PGNs and the rest of #81: later specs, listed there.
- Names of the 27 message types and mapping into the target store: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 129038 and 129039 and the lookup tables `NAV_STATUS`,
`AIS_SPECIAL_MANEUVER`, `TIME_STAMP`, `POSITION_ACCURACY`, `RAIM_FLAG`, `AIS_TYPE`, `AIS_BAND`, `AIS_MODE` and
`YES_NO_1BIT` (legal question in SPEC-0026 Decision 6). The meaning of the AIS values themselves is that of the
repository's NMEA 0183 AIS decoder (SPEC-0019). No NMEA or ITU standard was read or copied.

## Changes to the red tests

Two tests of the red commit were wrong and are fixed in the green commit; neither accepts more or checks less
than it meant to:

- `the_rate_of_turn_keeps_its_sign` used a rate of 0.0001 rad/s, which is not a multiple of the field's step
  (3.125e-5); it now uses 0.0003125. A bug in the test.
- `an_all_ones_payload_has_no_values_at_all` took a payload of all ones for unknown values; for a signed
  coordinate all ones is -1e-7 degrees. It is now `a_payload_of_unknown_values_has_no_values_at_all`, which
  writes each field's own unknown value from the database and asserts the same absences. A bug in the test.
