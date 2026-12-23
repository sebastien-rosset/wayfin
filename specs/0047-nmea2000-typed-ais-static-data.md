# SPEC-0047: NMEA 2000: typed decoders for the AIS static data and the UTC report

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew who the ships around them are (their names, call signs, sizes, destinations and
the base stations that give the time), I want the static and voyage data that an AIS receiver puts on the
NMEA 2000 bus as plain values in the vocabulary of SPEC-0045, SPEC-0046 and the NMEA 0183 AIS decoder, so that a
vessel heard on either network is one kind of target, and a name, a size or a draught the message does not have is
never shown as zero.

## Coverage goal

Part of #81, eleventh group: the last of the AIS PGNs of the list in #81 (SPEC-0045 and SPEC-0046 are the first
two groups). This spec stacks on SPEC-0046 and uses its helpers.

| PGN | Name | Value |
|---|---|---|
| 129793 | AIS UTC and date report (base station; fast packet) | `AisUtcReport` |
| 129794 | AIS class A static and voyage related data (fast packet) | `AisClassAStatic` |
| 129809 | AIS class B static data, message 24 part A (fast packet) | `AisClassBStaticA` |
| 129810 | AIS class B static data, message 24 part B (fast packet) | `AisClassBStaticB` |

The binary, safety, SAR and long-range AIS PGNs (129795 and on) are not in #81's list and are not covered here (#197). Reading a report
does not transmit anything.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the four numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **Header.** Every value has `message_type`, `repeat` and `mmsi` as in SPEC-0045 criterion 2.
3. **129793.** `AisUtcReport { header, position, high_accuracy, raim, time, epfd, sequence_id }`: `position`,
   `high_accuracy` and `raim` as in SPEC-0045; `time` a `UtcStamp` (SPEC-0037) from the position date and the
   position time (each part `None` when unknown or out of range); `epfd` an `ais::Epfd` for the codes 0 to 8 of the
   database, `None` for any other (SPEC-0046 Decision 2).
4. **129794.** `AisClassAStatic { header, imo_number, call_sign, name, ship_type, dimensions, epfd, eta, draft,
   destination, ais_version, dte_available, sequence_id }`:
   - `imo_number` the number as sent, `None` when unknown; zero is a number (the 0183 decoder's "none" is a decision
     for the target store, #121);
   - `call_sign`, `name` and `destination` text without the padding of SPEC-0042, `None` when empty;
   - `ship_type` the number as sent; `dimensions` an `AisDimensions` (SPEC-0046);
   - `eta` a `UtcStamp` from the ETA date and time; `draft` metres, not negative;
   - `ais_version` the number 0 to 3 as sent, `None` for anything else (the four editions of the database);
   - `dte_available` as in SPEC-0046, `sequence_id` as sent.
5. **129809 and 129810.** `AisClassBStaticA { header, name, sequence_id }` and `AisClassBStaticB { header, ship_type,
   vendor_id, call_sign, dimensions, mothership, epfd, sequence_id }`; `mothership` an `ais::Mmsi`, the mother ship of
   an auxiliary craft; the texts and the dimensions as for 129794. The two parts are two values: joining them by
   MMSI is the store's job (#121).
   Every text of criteria 4 and 5 is also read as from NMEA 0183: it ends at its first `@` and loses the spaces
   that pad it at its end, and is `None` when nothing is left.
6. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero. A text that is cut by the end of the payload is `None`, not a shorter text.
7. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
   (`pgn::definitions`).
8. The `n2k_typed` fuzz target covers the four numbers: every position is in range, every distance and draft is
   finite and not negative, every text is not empty.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The header is a small struct (`AisHeader { message_type, repeat, mmsi }`) shared by the four new values, and
   not repeated fields as in SPEC-0045 and SPEC-0046.** Alternative: keep the three fields flat everywhere. Trade-off:
   consistency with the first two specs against four more copies of three fields. Recommendation: the struct for the
   new values, because the store keys on the MMSI and reads the header as one. Cost if wrong: a rename in four types
   (the first two values keep their flat fields; changing them is a separate, breaking change).
2. **The ETA is a `UtcStamp` (a date and a time of day), not the 0183 `Eta` (month, day, hour, minute).** The bus
   carries a full date; the 0183 message has no year. Alternative: reduce it to the four parts. Trade-off: the full
   date is the more precise value; the store can drop the year. Cost if wrong: one conversion function.
3. **The IMO number zero is a number.** The 0183 decoder gives 0 "when none"; here a zero is shown as zero and an
   unknown number as `None`, which keeps "the sender said 0" and "the sender said nothing" apart. Cost if wrong: one
   mapping in the store.
4. **An AIS version outside 0 to 3 is `None`.** The database names four editions and the field has two bits, so no
   other value exists; the rule only keeps the unknown value out. Cost if wrong: none.
5. **The two parts of message 24 are two values, not one.** Alternative: join them by MMSI in this layer. Trade-off:
   joining needs state across messages, which `typed` does not have (it is a function of one payload). Cost if
   wrong: none; the store joins them.
6. **Four PGNs in one pull request.** They share the texts, the dimensions and the header, and are the last four AIS
   numbers of #81's list. Cost if wrong: split the pull request.
7. **The transceiver information of all four PGNs is left out**, with that of the earlier specs (#193).

## Design

No UI. `ingest::n2k::typed::ais_static`, re-exported from `ingest::n2k::typed`: `AisHeader`, `AisUtcReport`,
`AisClassAStatic`, `AisClassBStaticA`, `AisClassBStaticB` and one function per PGN. The texts use the helper of
SPEC-0044, the dimensions and the epfd those of SPEC-0046 and the time the one of SPEC-0037.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/ais_static/tests.rs`: a payload built with `pgn::definitions` for each PGN; every field's unknown,
out-of-range and reserved values; the texts with their padding, empty, full-length and cut; the dates and times at
their limits; the ship type, version and device codes; short payloads; a loop over the four numbers for panics.

## Changes to existing tests

`the_other_ais_numbers_are_not_typed_here` (SPEC-0045) and `the_remaining_ais_numbers_are_not_typed_here` (SPEC-0046)
list the AIS numbers that were not typed; all four are typed now, so both lists change to four AIS numbers that are
not in #81 (129795, 129797, 129798 and 129802). Same assertion over numbers that are still not typed (a neighbour
list that became wrong).

## Out of scope

- The transceiver information, the communication state and the safety, SAR and long-range AIS PGNs:
  SPEC-0080. The binary AIS PGNs: #291.
- Joining the two parts of message 24, names of the ship types: #121, #161.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 129793, 129794, 129809 and 129810 and the lookup tables
`POSITION_FIX_DEVICE`, `AIS_VERSION`, `AVAILABLE` and `SHIP_TYPE` (legal question in SPEC-0026 Decision 6). The
meaning of the AIS values is that of the repository's NMEA 0183 AIS decoder (SPEC-0019, SPEC-0023). No NMEA or ITU
standard was read or copied.
