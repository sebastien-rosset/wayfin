# SPEC-0019: AIS: VDM and VDO sentences, payload assembly and the position, static and aid messages

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0025, ADR-0026

## User story

As the navigation state, I want every AIS message that a receiver hands over as `!AIVDM` or `!AIVDO`
decoded into typed values in SI units, with the distress devices (AIS-SART, man overboard, EPIRB)
recognisable, so that other vessels and aids to navigation can be shown, and a person in the water can
be found, without any code downstream knowing about bit fields.

## Coverage goal

Tracking issue #73 (AIS decoding) and the AIS line of #80. This spec covers message types 1, 2, 3, 4, 5,
18, 19, 21, 24 and 27, which carry the position, identity and size of ships, base stations and aids
to navigation, and the MMSI classes that mark AIS-SART, man-overboard and EPIRB devices. Not part of it,
each with an issue (Out of scope): the other message types (6 to 17, 20, 22, 23, 25, 26), with the AIS-SART
text of type 14 (#147); the NMEA 2000 form of AIS (PGNs 129038 to 129810, #81); collision assessment (#73 says it
is a separate spec).

## Scope

Four pieces, in the `ingest` crate:

1. `parse` gains two table entries, `VDM` and `VDO`, that read the sentence layer (`Vdm`).
2. `ais` (new module) turns the armored payload into bits (`Bits`, `unarmor`) and the bits into an
   `AisMessage` (`decode`).
3. `message::AisAssembler` joins the sentences of a multi-sentence message into one payload (on the
   assembler of SPEC-0014).
4. A fuzz target for `Bits`, `unarmor` and `decode` (ADR-0023).

Everything in SPEC-0002 to SPEC-0018 applies unchanged: framing (`!` is accepted since SPEC-0002; a `$`
VDM is decoded too, `parse` does not look at the start character), absent values as `None`,
panic-freedom, the table tests, the assembler's bounds and timeout, SI units. A criterion below is only
about what is new.

Decoding AIS is reading what other stations broadcast. Nothing here transmits, and nothing reaches the
autopilot or the alarms of the engine from this code (the safety rule of CLAUDE.md). An AIS-SART is
*reported*; raising an alarm for one is a decision for the engine and its own spec.

## Acceptance criteria

### The sentence layer

1. **Given** the public example `!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C` (gpsd's sample, the
   example of SPEC-0002), **then** `parse` gives a `Vdm` with talker `AI`, `own` false, total 1, number 1, no
   sequence id, channel B, that payload and fill 0.
2. **Given** the same body with `AIVDO`, **then** `own` is true; the sentence type of both is `VDM` or
   `VDO` as sent, whatever the talker (`AI`, `BS`, `SA`, ...).
3. **Given** the six fields, **then** the count must be six (`FieldCount` otherwise); the total is 1 to
   9; the number is 1 to the total; the sequence id is empty or one digit; the channel is empty, `A`,
   `B`, `1` or `2`; the fill is 0 to 5; the payload is not empty and holds only the characters `0` to `W`
   and `` ` `` to `w`, the 6-bit alphabet. Anything else is `InvalidNumber`, `OutOfRange` or `InvalidIndicator` of the
   field (an empty payload or an empty fill is `OutOfRange`). A payload longer than one sentence can hold is already refused by framing.
4. **Given** a multi-sentence message whose sentences carry no sequence id, **then** each sentence still
   decodes; the assembler (criterion 9) decides what to do with it.

### Bits

5. **Given** a payload and a fill count, **then** `unarmor` gives the payload's characters as 6-bit values
   (subtract 48, and 8 more if the result is above 40), most significant bit first, with the last `fill`
   bits dropped; a character outside the alphabet, or a fill larger than the bits, is an error.
6. **Given** `Bits`, **then** `unsigned(start, len)` and `signed(start, len)` read up to 64 bits and give
   `None` when the range is not inside the message; `signed` is two's complement. `text(start, len)`
   reads 6-bit characters (value 0 to 31 is `@` to `_`, 32 to 63 is space to `?`), stops at the first `@`,
   removes trailing spaces, gives `None` when nothing is left, and reads only the whole characters that
   exist.

### Assembly

7. **Given** a single-sentence message, **then** the assembler completes it at once with its payload as
   `AisFrame { talker, own, channel, bits }`.
8. **Given** a two-sentence type 5 message (the public example of the Tests section), **then** the first
   sentence is `Pending` and the second completes the message; the payload is the two payloads in order
   and the fill is the last sentence's.
9. **Given** two interleaved messages with different sequence ids, **then** each completes with its own
   sentences. **Given** a lost, repeated or out-of-order sentence, a total that changes, or a group that
   times out, **then** the outcomes of SPEC-0014 apply (`Orphan`, `OutOfOrder`, `TotalChanged`, expiry) and the
   counters count them.
10. **Given** a completed group whose first sentences have a non-zero fill (only the last sentence may
    have padding) or whose sentences name different channels, **then** the result is `Inconsistent` and
    the group is gone.
11. **Given** `AIVDM` and `AIVDO` sentences with the same sequence id, **then** they are different groups
    (a message from another ship is never completed by one from this ship).

### Message types

12. **Types 1, 2, 3 (class A position report, 149 bits or more; 168 as sent).** The decoder gives the message type, repeat
    indicator, MMSI, navigation status, rate of turn, speed over ground, position accuracy, position,
    course over ground, true heading, time stamp, manoeuvre indicator and RAIM flag. The radio status is
    not decoded. SI: speed in metres per second, angles as `Angle`, rate of turn in radians per second.
13. **Sentinels.** Longitude 181° or latitude 91° is an absent position (both must be valid, else
    `None`); speed 1023, course 3600 and heading 511 are `None`; rate of turn -128 is `None`, 127 and -127
    are `RightBeyondRange` and `LeftBeyondRange`, and any other value is the rate from
    `(raw / 4.733)²` degrees per minute with the sign of the raw value; the time stamp 60 to 63 are
    `NotAvailable`, `Manual`, `DeadReckoning` and `Inoperative`; navigation status 0 to 15 are the sixteen
    named states. A value beyond a field's range that is not a sentinel (latitude above 90°, course
    from 3601 to 4095, heading 360 to 510) is `OutOfRange`, except a heading, which is `None` (#225); nothing is clamped. Speed 1022 is kept as
    102.2 knots (the standard says "or higher").
14. **Type 4 (base station report, 149 bits or more).** MMSI, position and accuracy, EPFD type, RAIM flag, and the
    UTC time as year, month, day, hour, minute and second, each `None` when it is the sentinel (0, 0, 0,
    24, 60, 60) and `OutOfRange` when it is not a sentinel and not a valid value.
15. **Type 5 (static and voyage data, 420 bits or more).** MMSI, AIS version, IMO number, call sign, name,
    ship type (a value above 99 reads as 0, as the standard says), dimensions (to bow, to stern, to port,
    to starboard in metres), EPFD type, ETA (month,
    day, hour, minute, each `None` at its sentinel 0, 0, 24, 60), draught in metres, destination, and the
    DTE flag when the message has the bit (message lengths of 420 and 422 are common and are accepted;
    the text fields cut short are read as far as they go).
16. **Type 18 (class B position report, 148 bits or more) and type 19 (extended, 308 bits or more).** As 12 and 13 for the
    fields they have (no navigation status or rate of turn), plus the class B flags of 18 (CS unit, has
    display, DSC, band, message 22, assigned) and the name, ship type, dimensions, EPFD type, RAIM and DTE
    of 19.
17. **Type 21 (aid to navigation, 271 bits or more).** MMSI, aid type (the 32 named values), name with the
    extension bits appended, accuracy, position, dimensions, EPFD type, time stamp, off-position flag
    (kept as sent, `None` when the time stamp is above 59), RAIM, virtual-aid flag and assigned flag.
    SPEC-0067, criterion 5, adds the label and the status bits, and separates the designator of a short name.
18. **Type 24 (class B static data).** Part A (160 bits or more): the name. Part B (162 bits or more): ship
    type, vendor id, model, serial number, call sign, and either the dimensions or, when the MMSI is of
    an auxiliary craft (98MIDxxxx), the MMSI of the mother ship (SPEC-0067, criterion 8, narrows this and
    criterion 7 adds two fields). A part number of 2 or 3 is `OutOfRange`.
    Joining parts A and B of one MMSI is the consumer's job (the store of #69).
19. **Type 27 (long-range broadcast, 95 bits or more).** MMSI, accuracy, RAIM, navigation status, position
    (to a tenth of a minute), speed in whole knots (63 is `None`), course (511 is `None`) and the
    flag of a current position (SPEC-0067, criterion 12).
20. **Other types.** A message of any other type (0 to 63) with at least 38 bits decodes as
    `Other { message_type, repeat, mmsi }` and is never an error; a message shorter than 38 bits, or
    shorter than the minimum above for its type, is `TooShort { message_type, bits }`. Bits beyond the
    layout are ignored.

### MMSI

21. **Given** an MMSI, **then** `Mmsi::class()` is: `AisSart` for 970xxxxxx, `ManOverboard` for 972xxxxxx,
    `EpirbAis` for 974xxxxxx, `SarAircraft` for 111xxxxxx, `AidToNavigation` for 99xxxxxxx,
    `AssociatedCraft` for 98xxxxxxx, `CoastStation` for 00xxxxxxx, `Group` for 0xxxxxxxx other than those,
    `Handheld` for 8xxxxxxxx, `Ship` for 2 to 7 as the first digit, and `Other` for the rest. The MMSI
    is nine digits with leading zeros; 0 is `Other`.

### Quality

22. **Given** any bytes, **then** `unarmor`, `decode` and the assembler never panic and keep their bounds:
    a message has at most 9 sentences of the framing's size, so at most 12 420 bits. The fuzz target
    checks this (ADR-0023).
23. **Mutation score** of the new code is at least 0.85 (ADR-0025).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Where the decoding stops.** The decoder reads ten message types and reports the others as
   `Other`. Alternative: decode the binary messages (6, 8, 25, 26) too. Trade-off: each has several
   application-specific layouts; `gpsd` marks some "not verified", and a wrong layout shows a wrong value
   to a navigator. The ten types are the position and identity reports of ships, aids and base
   stations, which is what a chart display needs first. Recommendation: stop here and track the rest
   (#147). Cost if wrong:
   one more variant per type, no change to what exists.
2. **The payload is bits, the message is a separate step.** `AisAssembler` gives `AisFrame` (talker,
   own, channel, bits) and `decode(&bits)` gives the message, so a message that decodes badly is a
   decoding error and not a framing one, and a recorded payload can be decoded again (the replay of #69).
   Alternative: one step from sentence to message. Trade-off: one more call for the user, in exchange
   for two error classes that mean different things (a lost sentence is the wire's fault; a short type 5
   is the sender's). Recommendation: two steps. Cost if wrong: one wrapper function.
3. **Lengths: tolerate what senders send.** Real type 5 messages are 420, 422 or 424 bits and type 24
   part A 160 or 168. The decoder accepts the shortest that holds every field it reads whole, reads a
   cut-short text as far as it goes and ignores bits beyond the layout. Alternative: demand the exact
   length. Trade-off: exact is easier to test and loses the static data of every vessel whose
   transponder sends 420 bits (gpsd's page calls this common). Recommendation: tolerate. Cost if wrong:
   a stricter length check and its tests.
4. **No sentinel is turned into a value, and no out-of-range value into a sentinel.** Heading 511 is
   `None`, and so is heading 400: real transponders send it, and an error would lose the position
   with it (#225). Alternative: clamp or treat any too-large value as not available.
   Trade-off: a corrupt message that passes the checksum is rare; showing it as "not available" hides
   the fault, an error counts it. Recommendation: error, for every field but the heading. A heading
   above 359 is what some transponders send all the time, so there it is not a sign of corruption. Cost if wrong: counters of rejected messages
   rise on poor receivers; relaxing is one match arm.
5. **Dimensions and the draught are kept as sent.** Zero ("not available" in the standard I have not
   read) and the "or larger" values (511, 63) are not interpreted, because the public reference gives
   neither meaning. Alternative: treat zero as `None`. Trade-off: guessing a sentinel from memory is
   exactly what ADR-0026 forbids; a display can show zero as unknown. Recommendation: raw. Cost if wrong:
   one `Option` and its tests, with a source.
6. **Rate of turn in radians per second.** The unit of the wire (degrees per minute) is converted at the
   decoder (SI internal); the sign convention of the standard (positive right, to starboard) is
   kept. The formula's inverse is applied to the raw value; the rounding of the sender (4.733 times the
   square root, rounded) means the result is within about 10 % of the true rate near the extremes.
   Recommendation: as written.
7. **`parse` decodes `$AIVDM` too.** Alternative: require `!`. Trade-off: no sender of AIS uses `$`; a
   tool that rewrites the start character should not lose messages; `parse` has never looked at the start
   character of any sentence. Recommendation: accept. Cost if wrong: a check in `parse`, which has no
   access to the start character now (a `validate` change).
8. **The channel is part of the frame, not of the group key.** A message's sentences always go out on
   one channel, but the key of SPEC-0014 has no channel; a mismatch is reported as `Inconsistent` at
   completion (criterion 10). Alternative: add the channel to the key. Trade-off: touching
   `GroupKey` changes every assembler's tests for one rare case. Recommendation: as written. Cost if wrong:
   one field in the key.
9. **One group limit for AIS: the defaults of the assembler.** Busy waters have dozens of ships, and
   multi-sentence messages (type 5, 19, 24 are single or double) are sent every six minutes by each; a
   bound of `max_groups` pending messages (the caller's choice, 64 is a start) with the timeout of
   SPEC-0014 is enough because each group lives for milliseconds. Recommendation: no AIS-specific
   limit. What happens when the code grows: the bound counts groups, not bytes; nine sentences are 2 KiB.

## Design

No UI. The types live in `ingest::nmea0183::ais`.

## Budgets

None of `goals/budgets.toml` applies yet; the decoder is a few hundred nanoseconds per message
(measured later, #69).

## Tests

See the test modules: `parse/tests.rs` (sentence layer), `ais/tests.rs` (bits, messages, MMSI),
`message/tests.rs` (assembly). Public fixtures:

- type 1: `!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C` (gpsd's sample, already in SPEC-0002's tests);
- type 5, two sentences: the gpsd sample for vessel EVER DIADEM, `!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0*1C`
  and `!AIVDM,2,2,1,A,88888888880,2*25`;
- type 19: `!AIVDM,1,1,,B,C5N3SRgPEnJGEBT>NhWAwwo862PaLELTBJ:V00000000S0D:R220,0*0B` (gpsd fixture);
- every other message type is built in the tests by a small encoder written for them (it writes
  fields into bits as the layouts of the Sources section say), so each field of each layout is read back
  and nothing but the layout decides the answer.

## Out of scope

Each item links to a deferred issue; none is dropped.

- Message types 6 to 17, 20, 22, 23, 25 and 26, with the AIS-SART text of type 14: #147. SPEC-0023 later
  decodes 6, 8, 9, 10, 11, 12, 14 and 17, so criterion 20 applies to the types it leaves.
- NMEA 2000 AIS PGNs: #81.
- Collision assessment (CPA, TCPA): its own spec (#73).
- Joining the two parts of a type 24, remembering static data by MMSI, ageing targets: the store (#69).

## Sources

Public references only (ADR-0026); the standard (ITU-R M.1371) was not consulted.

- The sentence layer, the 6-bit armoring, the 6-bit text table, the bit layouts of types 1 to 5, 18, 19, 21,
  24 and 27, the sentinels, the rate-of-turn formula, the navigation status, EPFD, ship type and aid type
  enumerations: Eric S. Raymond, "AIVDM/AIVDO protocol decoding" on the gpsd site
  (gpsd.gitlab.io/gpsd/AIVDM.html), which collects them from public sources. The page prints the
  type 27 sentinels as 181000 and 91000, which do not fit an 18-bit and a 17-bit signed field; I read
  them as 181° and 91° in the field's unit (tenths of a minute, 108 600 and 54 600), as for the other
  types. The page's table gives the text value 57 as "9" with the decimal 56; I use 57.
- MMSI classes: the ITU's MMSI FAQ (111MIDxxx for SAR aircraft, 99MIDxxxx for aids to navigation) and the US
  Coast Guard Navigation Center's MMSI format sheet (98MIDxxxx associated craft; 970 AIS-SART,
  972 man-overboard device, 974 EPIRB-AIS; 8MIDxxxxx handheld; 00MIDxxx coast stations); ITU-R
  M.1371-4 text through its public listing: the AIS-SART sends message 1 with navigation status 14.
- **Resting on one source, not confirmed in a second:** every layout (gpsd alone, checked against the
  two public fixtures above and the type-5 field values of its sample, not against the standard);
  the 420-bit tolerance (gpsd says it is common).
