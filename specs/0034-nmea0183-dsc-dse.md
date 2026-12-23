# SPEC-0034: NMEA 0183 DSC and DSE: digital selective calling as received

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026

## User story

As a skipper whose VHF radio sends a distress call to the plotter, I want the plotter to know who
called, what the trouble is and where, from the radio's DSC and DSE sentences, and to tell a distress
alert from the same sender cancelling it, so that a call is never shown with a wrong meaning, a wrong
position or as the wrong kind of call.

## Coverage goal

DSC (digital selective calling information) and DSE (its expansion) are the last two sentences of the
group of SPEC-0018 that were not decoded (#145). This spec decodes both **as received**: raw fields that
are validated, and the meaning of the codes where two public sources agree. It reaches nothing: a
decoded call is a value for the alert layer to take later; nothing reaches the autopilot or the alarms
from the decoder (CLAUDE.md, safety). Pairing a DSC with its DSE and naming the codes that stay numbers here is
SPEC-0078.

## Scope

Extends `ingest::nmea0183::parse` with two table entries (DSC, DSE) and a new module
`ingest::nmea0183::dsc` for the types and the meaning of the codes. Everything in SPEC-0005 applies unchanged
(framing, absent fields as `None`, talker independence, panic-freedom, the table test); a criterion below is
only about what is new.

Layout (see Sources). After the address, 11 fields for DSC:

| # | DSC field | Coding |
| --- | --- | --- |
| 0 | format specifier | 2 digits |
| 1 | address | 9 or 10 digits (a ship's MMSI followed by `0`) |
| 2 | category | 2 digits, may be empty |
| 3 | nature of distress, or first telecommand | 2 digits |
| 4 | type of communication, or second telecommand | 2 digits |
| 5 | position, or a channel or frequency | up to 10 characters |
| 6 | UTC time, or a telephone number | up to 10 characters |
| 7 | MMSI of the vessel in distress | 9 or 10 digits |
| 8 | nature of distress (relays, acknowledgements) | 2 digits |
| 9 | end of sequence | `R`, `B` or `S` |
| 10 | expansion indicator | `E` |

DSE after the address: set count, set number, a flag letter, the address (as DSC), then pairs of a 2-digit
code and its data.

A two-digit code is the ITU symbol without its leading `1` (symbol 112 is `12`).

## Acceptance criteria

1. **Given** the captured distress alert `CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E`, **then** the
   format is `Distress`, the address is `3380400790` and its MMSI `338040079`, the category `Distress`, the
   nature `DisabledAdrift`, the position 42.5167 N 83.2 W (42 degrees 31 minutes N, 83 degrees 12 minutes W),
   the time 20:19, the end of sequence `Other` (`S`) and the expansion flag set.
2. **Given** the captures `CDDSC,12,3381581370,12,06,00,1423108312,0236,3381581370,,S,` and
   `CDDSC,20,3381581370,00,21,26,1423108312,1902,,,B,E`, **then** the first is a distress alert that is a
   self-cancel (its distress MMSI is its own) and the second an individual call whose first telecommand is 21
   (ship position), second 26, which carries a position and the time 19:02, with end of sequence
   `Acknowledgement`; the first reports `is_self_cancel()` and the second does not.
3. **Given** the Uniden sample `CDDSC,12,3081234000,,07,00,0354013946,0657,,,S,E`, **then** the category is
   absent, the nature is `Undesignated`, the position is 35 degrees 40 minutes N, 139 degrees 46 minutes E
   (quadrant 0 is north and east), and the time 06:57.
4. **Given** the position field of a call that carries a position, **then** the first digit is the quadrant (0
   north east, 1 north west, 2 south east, 3 south west), then latitude degrees (2 digits) and minutes (2), then
   longitude degrees (3) and minutes (2); degrees above 90 or 180 or minutes above 59 are no position
   (`None`); ten nines is `NotAvailable`. A call carries a position when its format is distress, or when its
   first telecommand is 21 (ship position).
5. **Given** a call that does not carry a position, **then** field 5 stays text as sent and `position()`
   is `None` (it may be a channel or a frequency); the same for field 6, which is a time only when the call
   carries a position.
6. **Given** the time field of a call that carries a position, **then** it is `HHMM` UTC (hour below 24, minute
   below 60); `8888` is `NotAvailable`; anything else is `None`.
7. **Given** the codes, **then** the formats 02, 12, 14, 16, 20 and 23, the categories 00, 08, 10 and 12, the
   natures 00 to 10 and the ends of sequence `R`, `B` and `S` have names; any other two-digit code is kept as
   `Other(code)`; a code that is not two digits is `InvalidNumber(DscCode)`; an end of sequence or an expansion
   indicator that is not one of the letters is `InvalidIndicator`.
8. **Given** a DSC with fewer than 11 fields, **then** it decodes, with the missing fields absent (Decision 3);
   with more than 11 it is `FieldCount`. Every field may be empty and is then `None`.
9. **Given** the address or the distress MMSI, **then** it is 9 or 10 digits; anything else is
   `InvalidNumber(DscAddress)`; `address_mmsi()` is the first nine digits when there are ten and the tenth is
   `0`, else `None`.
10. **Given** a nature of distress, **then** it is field 3 when the format is distress and field 8 otherwise;
    the first telecommand is field 3 when the format is not distress, and `is_distress_acknowledgement()` is
    true for a first telecommand of 10.
11. **Given** the capture `CDDSE,1,1,A,3380400790,00,45894494`, **then** the set count is 1, the number 1, the
    flag `A`, the address `3380400790`, there is one data set, code 0 with data `45894494`, and
    `enhanced_position()` is 0.4589 minutes of latitude and 0.4494 minutes of longitude.
12. **Given** a DSC and a DSE with the same address, **then** `position_with(&dse)` is the DSC's position with
    the minutes refined by the DSE's enhanced position (42 degrees 31.4589 N, 83 degrees 12.4494 W for the
    captures), the sign following the quadrant; with different addresses, no DSE, a DSE without an enhanced
    position, or a DSC with no position, it is the DSC's own position or `None`.
13. **Given** a DSE, **then** its fields are checked: counts 1 to 9 with the number not above the count (`OutOfRange(Total)`
    or `OutOfRange(Number)`), a flag that is one upper-case letter, up to 8 data sets, a data set whose code
    is not two digits is `InvalidNumber(DscCode)`; an enhanced position that is not eight digits is `None`.
14. **Given** the table test of SPEC-0005, the talker-independence and never-panics tests and the fuzz target,
    **then** DSC and DSE are in all of them.

## Budgets

None.

## Decisions

Ordered by cost of changing later.

1. **A call is decoded as received; the meaning is a method on top, and what is not sourced stays a
   number.** Now: fields are validated and kept; `position()`, `time()`, `nature_of_distress()` and
   `is_self_cancel()` work out the meaning by the rules above. Alternative: a typed enum for each kind of
   call (distress alert, acknowledgement, relay, position reply...). Trade-off: the sources give the layout
   from one radio family's captures, and an enum of kinds would claim more than they show; methods over raw
   fields can be wrong in one place without making the decode wrong. Recommendation: methods. Cost if wrong:
   adding a typed layer over the same fields later is no break.
2. **A position or a time is read only for a call that carries one.** A distress alert (format 12) and a
   call whose first telecommand is 21 do in every capture; for any other call field 5 may be a channel or a
   frequency and field 6 a telephone number. Alternative: always read them as a position and time. Trade-off:
   showing a channel number as a position of a vessel in distress is the worst thing this decoder could do.
   Recommendation: only the two cases seen, and the rest as text; add a case when a capture shows it (for
   example the distress acknowledgement, which the ITU recommendation says carries a position). Cost if
   wrong: a position of a call that has one stays text.
3. **A DSC with fewer than 11 fields decodes.** One Signal K issue says some radios send "sparse" distress
   alerts; their shape is not documented. Alternative: require 11. Trade-off: requiring them would drop a
   distress call from a radio we have no capture of; accepting them can only lose fields, not invent them. The
   cost of accepting is a call with less in it. Recommendation: accept 1 to 11. Cost if wrong: a truncated
   sentence decodes as a call with absent fields (the checksum, SPEC-0002, still guards the line).
4. **The self-cancel is reported, not hidden.** A distress self-cancel has the same format and nature as the
   alert; only field 7 (the MMSI of the vessel in distress, equal to the sender) tells them apart, so a
   consumer that read only the format would show a cancel as an alert. `is_self_cancel()` is true when the
   format is distress and the distress MMSI equals the address in its first nine digits. Source: one capture
   and the ITU recommendation (a distress acknowledgement whose distress identity is the sender's own). If
   the maintainer disagrees with the rule, this is the one to change.
5. **The two-digit codes of the NMEA sentences are the ITU symbols without the leading 1.** Seen in every
   capture (format 12 for symbol 112, category 12 distress). Alternative: keep the three-digit symbol. Not
   an option, since the sentences do not carry it.
6. **Names only where the ITU recommendation and a capture or a radio manual agree.** The recommendation is
   public (not an NMEA standard); the table of natures 00 to 10 and the formats, categories and ends of
   sequence are from it, checked against the captures (06 adrift, 05 sinking, 12 distress, `S`, `B`). The
   extracted tables of the telecommands were not clean enough to transcribe; they stay numbers here (named in SPEC-0078).

If the maintainer does not answer, merging accepts these entries as written.

## Tests

In `parse/tests.rs` (the table, examples and never-panics hooks) and `dsc/tests.rs`.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3 | `dsc::tests::the_captured_calls` | unit |
| 4, 5, 6 | `dsc::tests::position_and_time_only_for_a_call_that_carries_them` | unit |
| 7 | `dsc::tests::codes_have_names_and_unknown_codes_are_kept` | unit |
| 7 (parser side) | `parse::tests::dsc_codes_and_indicators_are_checked` | unit |
| 8, 9 | `parse::tests::dsc_fields`, `dsc::tests::the_mmsi_is_the_first_nine_digits` | unit |
| 10 | `dsc::tests::nature_and_telecommand_follow_the_format` | unit |
| Decision 4 | `dsc::tests::a_self_cancel_is_the_senders_own_distress_mmsi` | unit |
| 11, 13 | `parse::tests::dse_fields`, `dsc::tests::enhanced_position` | unit |
| 12 | `dsc::tests::the_dse_refines_the_position` | unit |
| 14 | `parse::tests::every_supported_sentence_has_examples` and the never-panics tests, extended | table / property |

## Out of scope

- Pairing a DSC with its DSE, and the names of the telecommands, the subsequent-communications codes and
  the expansion data sets: SPEC-0078.
- The shape of a sparse alert: #283.
- Delivering a received call to the alert layer, and what the plotter does with it: a spec of the alert
  layer (no decoder reaches alarms or the autopilot): #287.
- DSC over NMEA 2000 (PGN 129808): #81.

## Sources

Public references and captures only (ADR-0026); the NMEA standards were not opened.

- continuouswave.com "Whaler" reference, Data Interface in Digital Selective Calling Class-D Radios: the 11
  fields of DSC after the address and the 4 captured sentences of criteria 1 and 2 (two Standard Horizon radios),
  the quadrant digit and the worked example `1423108312`, the DSE layout and the enhanced position of
  `45894494`. The author says his reading of the blank fields and of the `S` and `B` codes is deduced.
- Sailing Naturali engineering post on `signalk-dsc`: the same fields, the test pair, the 1/10000 minute
  refinement, a note that some radios send sparse distress alerts and leave the category empty.
- Uniden UM415 manual, NMEA output: a real radio's DSC and DSE (criterion 3).
- ITU-R M.493-16 (public from the ITU; not an NMEA standard): format specifiers 102, 112, 114, 116, 120 and 123;
  categories 100, 108, 110 and 112; natures of distress 100 to 110; the end-of-sequence symbols 117, 122 and 127;
  the position coding (quadrant 0 NE, 1 NW, 2 SE, 3 SW, ten nines for unknown) and the time (`8888` for
  unavailable); the distress self-cancel. Its table of telecommands came out of the PDF with scrambled
  columns, so none is transcribed.
- Not confirmed in a second capture: the meaning of `R` (acknowledgement requested), the DSE flag letter, and
  every field after the position for calls other than the two captured kinds.
