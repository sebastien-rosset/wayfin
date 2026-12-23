# SPEC-0046: NMEA 2000: typed decoders for the AIS class B extended position report and the AtoN report

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew the ships and the aids to navigation around them, I want the extended class B
position report and the aid-to-navigation report that an AIS receiver puts on the NMEA 2000 bus as plain values in
the vocabulary of SPEC-0045 and of the NMEA 0183 AIS decoder, so that a buoy or a small craft heard on either
network is one kind of target, and a size, a name or a position the message does not have is never shown as zero.

## Coverage goal

Part of #81, tenth group (the second of the AIS PGNs; SPEC-0045 is the first). This spec stacks on SPEC-0045 and
uses its helpers.

| PGN | Name | Value |
|---|---|---|
| 129040 | AIS class B extended position report (fast packet) | `AisClassBExtended` |
| 129041 | AIS aids to navigation (AtoN) report (fast packet) | `AisAtonReport` |

The static and voyage data, the UTC report and the class B static parts (129793, 129794, 129809, 129810) are later
specs of #81. Reading a report does not transmit anything.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the two numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **129040.** `AisClassBExtended { message_type, repeat, mmsi, position, high_accuracy, raim, time_stamp, course,
   speed, heading, ship_type, dimensions, epfd, name, dte_available, assigned }`, every field an `Option` (except
   the dimensions, whose own fields are):
   - the first nine fields and `heading` as for SPEC-0045 criterion 2 (`heading` is the database's `trueHeading`);
   - `ship_type` the number as sent (the 0183 decoder does the same; the 55 names of the database are for the
     issue about names, #161);
   - `dimensions` an `AisDimensions { length, beam, from_starboard, from_bow }`, each an `Option<f64>` in metres, not
     negative;
   - `epfd` an `ais::Epfd` for the codes 0 to 8 of the database, `None` for any other (Decision 2);
   - `name` the vessel's name, `None` when empty after the padding of SPEC-0042 is removed. As the aid's name below, it is read as from NMEA 0183:
     it ends at its first `@` and loses the spaces that pad it at its end;
   - `dte_available` true for the database's "Available" (0) and false for "Not available" (1);
   - `assigned` true for the assigned mode, false for the autonomous mode.
3. **129041.** `AisAtonReport { message_type, repeat, mmsi, position, high_accuracy, raim, time_stamp, length, beam,
   from_starboard_edge, from_north_edge, aton_type, off_position, virtual_aton, assigned, epfd, status, name }`:
   - the first seven fields as for SPEC-0045;
   - the four distances `Option<f64>` in metres, not negative; `aton_type` the number 0 to 31 as sent;
   - `off_position` the flag, but `None` when the time stamp is not a second from 0 to 59, because the flag is not
     valid then (as in the 0183 decoder, SPEC-0023);
   - `virtual_aton` true for a virtual aid; `assigned` true for the assigned mode (the database's
     `AIS_ASSIGNED_MODE` 1);
   - `epfd` as for 129040; `status` the one status byte as sent; `name` the aid's name, which is a variable-length
     string (SPEC-0042), `None` when empty or cut off.
4. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a short
   payload, is `None`; never zero. A one-bit flag that the payload does not hold is `None`, not false.
5. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
   (`pgn::definitions`) and, for the name of 129041, from the string framing of SPEC-0042.
6. The `n2k_typed` fuzz target covers the two numbers: every position is in range, every angle is within a full turn
   and every speed and distance is finite and not negative.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The dimensions of a class B vessel are a struct of four distances in metres (length, beam, from starboard, from
   bow), not the 0183 `Dimensions` (to bow, to stern, to port, to starboard).** The bus sends the length and the
   beam and the offset of the reference point; the 0183 message sends the four distances from it. Computing four
   distances from two lengths and two offsets would invent a value when one of the four numbers is missing.
   Alternative: convert, and `None` when any is missing. Trade-off: a consumer that wants "to stern" must do the
   subtraction itself; the store (#121) does it once. Cost if wrong: one conversion function.
2. **A position-fixing code that the database does not name (9 to 15) is `None`**, as for the navigation status in
   SPEC-0045. The 0183 enum has `Reserved(n)` and `InternalGnss`. Alternative: map them. Trade-off: the database
   has no name for them; a value no table knows is not shown as a type. Cost if wrong: two variants.
   SPEC-0080 changes this for the codes 9 to 13.
3. **The off-position flag is `None` unless the time stamp is a second.** Alternative: always give the flag.
   Trade-off: the flag of a report that says "no time stamp" is meaningless and a floating buoy would be shown as
   adrift. Cost if wrong: a field's rule.
4. **The AtoN status byte is the raw number.** The database has no names for its bits. Cost if wrong: an enum later.
5. **Two PGNs in one pull request**, both reports of an AIS target with a size and a name, sharing the reading of
   SPEC-0045. Cost if wrong: split the pull request.
6. **The transceiver information of both PGNs is left out**, with that of SPEC-0045 (#193).

## Design

No UI. `ingest::n2k::typed::ais_extra`, re-exported from `ingest::n2k::typed`: `AisClassBExtended`, `AisDimensions`,
`AisAtonReport` and one function per PGN. The shared reading is `ais::common` of SPEC-0045.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/ais_extra/tests.rs`: a payload built with `pgn::definitions` for each PGN; every code of the lookups and
the codes beyond them; every field's unknown, out-of-range and reserved values; the name with its padding, empty,
cut and in two encodings; short payloads; a loop over the two numbers for panics.

## Changes to existing tests

`the_other_ais_numbers_are_not_typed_here` of SPEC-0045 lists the AIS numbers that are not typed; 129040 and 129041
are typed now and leave its list, which keeps the four numbers that are still not typed. It does not check less:
the same test, with the same assertion, runs over the numbers that remain. (The test of a neighbour list that
became wrong, as in SPEC-0043 and SPEC-0044.)

One test of the red commit is also changed in the green commit: `what_the_message_does_not_know_is_absent_in_an_aton_report`
listed `atonStatus`, a field of eight bits with no unknown, out-of-range or reserved value in the database, so its
loop had nothing to write and the test's own check that every field has a special value failed. The field is
taken out of that list; a new test, `the_status_byte_is_the_number_as_sent_whatever_it_is`, covers it. A bug in the
test: it asked a field for a value the database does not define.

Three more bugs of mine in red tests are fixed in the green commit, each in what the test asked of the database or
of the layout, never in what it accepts of the decoder: the loops over special values asserted that every field
has one (a one- or two-bit lookup such as the repeat indicator has none; they now count the values written and
require a minimum); `a_payload_of_unknown_values_has_no_values_at_all` expected the aid type and the off-position flag to be absent, but
neither the aid type nor the time stamp has an unknown value in the database (a type of 0 is a value, and a stamp of 0 is
second 0, so the flag is valid); and `a_short_aton_payload_has_what_it_holds_and_nothing_more`
cut the payload one byte too early for the status byte (it starts at bit 192, byte 24, so 25 bytes hold it).

## Out of scope

- The transceiver information: SPEC-0080.
- The other AIS PGNs and the rest of #81: later specs, listed there.
- Names of the ship types and of the aid types: #161. Mapping into the target store: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 129040 and 129041 and the lookup tables `POSITION_FIX_DEVICE`,
`AVAILABLE`, `AIS_MODE`, `AIS_ASSIGNED_MODE`, `ATON_TYPE` and `SHIP_TYPE` (legal question in SPEC-0026 Decision 6).
The meaning of the AIS values is that of the repository's NMEA 0183 AIS decoder (SPEC-0019, SPEC-0023). No NMEA or
ITU standard was read or copied.
