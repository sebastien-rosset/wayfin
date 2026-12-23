# SPEC-0023: AIS: binary, safety-text, SAR aircraft, UTC and DGNSS messages

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0025, ADR-0026

## User story

As the navigation state, I want the AIS messages that carry safety text, a SAR aircraft position, a UTC
request and the application payloads of binary messages decoded into typed values, with the AIS-SART's
"active" and "test" texts recognisable, so that a person in the water, a rescue aircraft and a warning
sent to my ship are shown, and nothing downstream reads bit fields.

## Coverage goal

Part of #147 (AIS: remaining message types), which tracks #73 and #80. SPEC-0019 decoded types 1 to 5, 18,
19, 21, 24 and 27. This spec adds the types for which two public layouts exist and agree:

| Type | Name | Layouts |
|---|---|---|
| 6 | Addressed binary message | gpsd, USCG |
| 8 | Binary broadcast message | gpsd, USCG |
| 9 | Standard SAR aircraft position report | gpsd, USCG |
| 10 | UTC and date inquiry | gpsd, USCG |
| 11 | UTC and date response | gpsd (same layout as type 4) |
| 12 | Addressed safety-related message | gpsd, USCG |
| 14 | Safety-related broadcast message | gpsd, USCG, and the AIS-SART texts from ITU-R M.1371-4 (public listing) |
| 17 | DGNSS broadcast binary message | gpsd, USCG |

Not part of it, each with a reason recorded on #147 (Out of scope): types 7 and 13 (one source), 15, 16,
20, 22, 23 (one source, and gpsd marks 16, 22 and 23 "unchecked"), 25 and 26 (the two sources
disagree), and the contents of the application payloads of types 6 and 8 (one spec per application
identifier, each needing its own source).

## Scope

In `ingest::nmea0183::ais`:

1. `Bits::slice(start, len)` returns a part of a message as bits of its own.
2. `decode` gains the types above, as the new variants `AisMessage::{Binary, SarAircraft, UtcInquiry,
   AddressedSafety, SafetyBroadcast, DgnssBroadcast}`; type 11 is a `BaseStation`.
3. The fuzz target of SPEC-0019 already feeds `decode` any bits; it stays as it is.

Everything in SPEC-0019 applies unchanged (sentinels, nothing clamped, lengths tolerated, SI units,
panic-freedom). Decoding reads what other stations broadcast. Nothing here transmits, and nothing
reaches the autopilot or the alarms from this code. An AIS-SART is *reported*; raising an alarm for it
is a decision for the engine and its own spec.

## Acceptance criteria

### Binary messages

1. **Type 6 (addressed binary message, 88 bits or more).** The decoder gives the header, the sequence
   number (0 to 3), the destination MMSI, the retransmit flag, the application identifier as the
   designated area code (10 bits) and the function identifier (6 bits), and the data after it as `Bits`
   (up to 920 bits; whatever follows the identifier in the message is kept, with no padding removed).
2. **Type 8 (binary broadcast message, 56 bits or more).** As 1 without the sequence number,
   destination and retransmit flag.
3. **The data is not interpreted.** `Binary::data` is the bits as sent. A message of fewer bits than the
   minimum is `TooShort { message_type, bits }`.

### SAR aircraft

4. **Type 9 (standard SAR aircraft position report, 168 bits).** Altitude in metres (0 to 4094; 4095 is
   `None`; 4094 is kept as 4094, which the layouts say means "or higher"), speed over ground in whole
   knots, converted to metres per second (1023 is `None`; 1022 is kept), accuracy flag, position, course
   over ground in tenths of a degree, time stamp, altitude sensor (`barometric`: true when the bit is
   1), DTE flag (`dte_available`: true when the bit is 0), assigned flag and RAIM flag. The sentinels of
   SPEC-0019 criterion 13 apply to the position, course and time stamp. The communication state is not
   decoded. The speed is in whole knots, not tenths (the layouts say so); the same raw 1023 is `None` in
   both.
5. **A type 9 with fewer than 168 bits** is `TooShort`; bits beyond 168 are ignored.

### UTC and date

6. **Type 10 (UTC and date inquiry, 72 bits or more).** The header and the destination MMSI.
7. **Type 11 (UTC and date response, 149 bits or more).** Decoded exactly as type 4 into a
   `BaseStation` (criterion 14 of SPEC-0019), its `header.message_type` being 11.

### Safety text

8. **Type 12 (addressed safety-related message, 72 bits or more).** The header, the sequence number,
   the destination MMSI, the retransmit flag and the text (at most 936 bits, 156 characters, read as
   SPEC-0019 criterion 6 says: stops at `@`, trailing spaces removed, `None` when empty). Garbled text
   is kept as it decodes (the senders' text is often garbled; that is not a decoder fault).
9. **Type 14 (safety-related broadcast message, 40 bits or more).** The header and the text (at most
   968 bits, 161 characters, as 8).
10. **AIS-SART state.** (SPEC-0058 renames this and adds the texts of MOB and EPIRB devices.) `SafetyBroadcast::beacon_state()` is `Some(BeaconState::Active)` when the MMSI class
    is `AisSart` and the text is `SART ACTIVE`, `Some(BeaconState::Test)` when it is `SART TEST`, and
    `None` for any other text, any other MMSI class (a text of a ship saying `SART ACTIVE` is not an
    AIS-SART) and an absent text. The comparison is exact, after the trimming of 8.

### DGNSS

11. **Type 17 (DGNSS broadcast binary message, 80 bits or more).** The header, the station's surveyed
    position (longitude 18 bits and latitude 17 bits in tenths of a minute; 181° and 91° are the
    sentinels, as for type 27, and make the position `None`) and the correction data as `Bits` (at most
    736 bits; empty when the message has 80 bits, which is how a station says the service is
    unavailable). The correction data is not interpreted (RTCM 2, obsolete).

### Other

12. **Types still reported as `Other`:** 0 and 29 to 63 (SPEC-0058 and SPEC-0061 decode the rest) decode as
    `Other { header }` as in SPEC-0019 criterion 20.

### Quality

13. **Given** any bits, **then** `decode` never panics and `Bits::slice` is `None` for a range outside
    the message. The fuzz target of SPEC-0019 covers `decode`; a test covers every length from 0 to
    1100 bits for every type above, with no panic.
14. **Mutation score** of the new code is at least 0.85 (ADR-0025).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Which types are in.** Only types whose layout two public sources give and agree on. Alternative:
   decode every type from gpsd's page, as SPEC-0019 did for its ten (it recorded "resting on one
   source"). Trade-off: the types left out are rare (gpsd calls 25 and 26 "extremely rare"; 15, 16, 20,
   22 and 23 are sent by base stations to ships' transponders and mean nothing to a chart); a wrong
   layout shows a wrong value to a navigator. Types 25 and 26 differ between the sources: the USCG page
   has two spare bits after the destination of an addressed message and a communication state, gpsd's
   table has neither. A guess at which is right would be a guess. Recommendation: this scope, and the
   rest stays on #147 with the reason for each. Cost if wrong: one match arm and one struct per type
   later.
2. **Types 6 and 8 give the bits, not a meaning.** The application identifier (area code and function)
   selects among hundreds of layouts (weather, tidal windows, area notices, route information). Alternative:
   decode the international ones (DAC 1) now. Trade-off: each is its own source and its own spec; a
   consumer that wants one can read `data` through `Bits`, which is why `Bits::slice` is public.
   Recommendation: raw data, and a spec per application identifier when a head needs one (tracked on
   #147). Cost if wrong: none to the types here.
3. **Type 11 is a `BaseStation`.** The layouts say it is the same as type 4. Alternative: a separate
   struct. Trade-off: a consumer that handles base-station time gets the response for free; the
   message type stays in the header for anyone who must tell them apart. Recommendation: reuse. Cost if
   wrong: a new variant and a conversion.
4. **`beacon_state` needs both the MMSI class and the text.** An AIS-SART sends type 14 with
   `SART ACTIVE` or `SART TEST` from an MMSI of the form 970xxyyyy (the public listing of ITU-R M.1371-4).
   Alternative: look at the text alone. Trade-off: a person can type that text into any radio; the
   MMSI is not proof either (anyone can program 970...), so this is a classification for display, not a
   safety guarantee; but requiring both removes the accident. The texts of man-overboard devices and
   EPIRBs are not in a source I could read, so they have no state here: their text is kept as text and
   their MMSI class says what they are. Recommendation: both, and the texts of the other devices when
   a source gives them (#147). Cost if wrong: one more enum variant.
5. **Number limits chosen.** Text of 936 and 968 bits, correction data of 736 bits and binary data of
   920 bits are the layouts' maxima. A longer message is not refused: the extra bits are ignored for
   type 17 and the text, and kept for binary data (their length is the sender's). The longest message
   the framing can produce is 12 420 bits (SPEC-0019), so the memory per message is bounded; as
   more types arrive, a limit per type is possible. Recommendation: as written.

## Design

No UI. The types live in `ingest::nmea0183::ais`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`ais/tests.rs`. Every message is built by the encoder `W` of SPEC-0019's tests, so the decoder is checked
against the layouts and not against itself. No public sentence with these types was found, so no real
capture backs the tests: a capture of each type is wanted (#147).

## Out of scope

Each item links to a deferred issue; none is dropped.

- Types 7, 13, 15, 16, 20, 22, 23, 25, 26 and the texts of man-overboard and EPIRB devices: SPEC-0058.
  The application payloads of types 6 and 8: see SPEC-0058.
- NMEA 2000 AIS PGNs: #81.
- Collision assessment: its own spec (#73).

## Sources

Public references only (ADR-0026); the standard (ITU-R M.1371) was not consulted.

- Eric S. Raymond, "AIVDM/AIVDO protocol decoding" on the gpsd site (gpsd.gitlab.io/gpsd/AIVDM.html):
  layouts of types 6, 8, 9, 10, 11, 12, 14 and 17, the sentinels of 9 (altitude 4095, speed 1023), the
  speed in whole knots, the type 17 sentinels, and the lengths. The page says the layouts of 16, 17, 22,
  23 and 25 to 27 are described but unchecked against live data.
- US Coast Guard Navigation Center, the pages for messages 6, 8, 9, 10, 12, 14, 17, 25 and 26
  (navcen.uscg.gov, each citing ITU-R M.1371-5): the same layouts, and the 80- and 816-bit sizes of
  type 17. Two points where the pages differ from gpsd, both kept as the pages say: type 9 has an
  altitude-sensor bit and 7 spare bits where gpsd has "regional" 8 bits (the same eight bits); the type 17
  page's "N = 0" example contradicts its own table, and I use the table's layout (data is what follows
  bit 80).
- The AIS-SART texts `SART ACTIVE` and `SART TEST`, and the MMSI form 970xxyyyy: ITU-R M.1371-4 through
  its public listing (also cited in SPEC-0019).
- **Resting on one source, not confirmed in a second:** type 11 is "same as type 4" (gpsd and the DTIC
  summary table).
