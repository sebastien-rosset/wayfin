# SPEC-0018: NMEA 0183 sentences, group 10: TXT, ALR, ACK and the vendor sentences PGRME, PGRMZ, PASHR

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the text messages and the alarm states that instruments send, and the
three vendor sentences that real receivers and attitude sensors send most (Garmin's estimated error
and altitude, Ashtech's attitude), so that the crew sees what the equipment says about itself and the
engine can tell a good position from a poor one without guessing.

## Coverage goal

Tenth increment of the tracking issue #80: TXT, ALR, ACK, PGRME, PGRMZ and PASHR. Not part of it, each
with an issue (Out of scope): DSC and DSE (#145).

## Scope

Extends `ingest::nmea0183::parse` with three table entries (TXT, ALR, ACK) and a second table for
proprietary sentences (`P`, a manufacturer code and the manufacturer's own type), and adds
`message::TextAssembler` on the assembler of SPEC-0014. Everything in SPEC-0005 to SPEC-0016 applies
unchanged: framing (SPEC-0002, 256 characters), absent fields as `None`, number rules, field counts,
panic-freedom, the table tests, the assembler's bounds and timeout. A criterion below is only about
what is new.

Decoding an alarm is reading what a device says. Nothing here sends an alarm, an acknowledgement or a
command, and nothing reaches the autopilot or the alarms of the engine from this code (the safety rule
of CLAUDE.md); the encoders of SPEC-0021 do not cover ACK.

## Acceptance criteria

TXT:

1. **Given** `GNTXT,01,01,02,u-blox AG - www.u-blox.com` (a public example), **then** it is 1 of 1,
   text id 2 and the text as sent.
2. **Given** the total, the number and the text id, **then** the total is a whole number 1 to 99, the
   number is 1 to the total and the text id is 0 to 99, else `OutOfRange` with the field (`Total`,
   `Number`, `TextId`); empty total or number is `OutOfRange` too (a sentence that cannot be placed);
   an empty text id is `None`; a non-number is `InvalidNumber` with the field.
3. **Given** the text, **then** it is kept exactly as sent, spaces included; empty is `None`; an ASCII
   control character is `InvalidIndicator(Text)`.
4. **Given** the field count, **then** it is at least four; fewer is `FieldCount` (Decision 2).
5. **Given** the sentences of one message in order (`TextAssembler`), **then** the last returns the
   whole message: the talker, the text id and the text of every sentence joined in order with
   nothing between them (Decision 3); sentences that disagree on the text id return `Inconsistent`;
   a lost sentence, an orphan and a timeout behave as for GSV (SPEC-0016, criteria 8 and 10;
   `Rejected` with the reason). A message may have up to 99 sentences, all its two-digit total can
   name (#146).

ALR and ACK:

6. **Given** `GPALR,123045.00,015,A,V,Depth alarm` (shaped like the public examples), **then** the time
   is 12:30:45, the alarm number is 15, the threshold is exceeded, the alarm is not acknowledged and
   the text is `Depth alarm`.
7. **Given** each field of an ALR, **then** it may be empty and is then `None`, the others unaffected.
   The time follows SPEC-0005; the alarm number is a whole number 0 to 999, else `OutOfRange(Alarm)`
   or `InvalidNumber(Alarm)`; the condition is `A` (threshold exceeded) or `V` (not exceeded) and the
   acknowledge state is `A` (acknowledged) or `V` (not acknowledged), else
   `InvalidIndicator(Condition)` or `InvalidIndicator(Acknowledge)`; the text is as in criterion 3.
8. **Given** an ALR, **then** it has exactly five fields; **given** `GPACK,015`, **then** it is an
   acknowledgement of alarm 15, and an ACK has exactly one field, the alarm number as in
   criterion 7; any other count is `FieldCount`.

Vendor sentences:

9. **Given** `PGRME,15.0,M,45.0,M,25.0,M`, **then** the horizontal, vertical and overall position errors
   are 15, 45 and 25 metres; each is a non-negative number, empty is `None`, and a unit that is not
   `M` is `InvalidUnit(Error)`; there are exactly six fields.
10. **Given** `PGRMZ,2282,f,3`, **then** the altitude is 2282 feet (695.5536 m) and the fix is
    three-dimensional; the altitude may be negative; the unit is `f` (`InvalidUnit(Altitude)`
    otherwise, and a missing unit is an error only when the value is present); the mode is `1` (no
    fix), `2` (two-dimensional) or `3` (three-dimensional), empty is `None`, else
    `InvalidIndicator(Mode)`; there are exactly three fields.
11. **Given** `PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,0`, **then** the
    time is 08:53:35, the true heading is 224.19 degrees, the roll is -1.26 degrees, the pitch is 0.83
    degrees, the heave is 0 metres, the accuracies of roll, pitch and heading are 0.101, 0.113 and
    0.267 degrees, and the aiding and IMU flags are `1` and `0`, kept as sent (Decision 5).
12. **Given** the fields of a PASHR, **then** each may be empty and is then `None`; the heading is 0 to
    360 (360 is 0) with the unit `T` (`InvalidUnit(Heading)` otherwise); the roll and the pitch are
    -180 to 180 degrees; the accuracies are non-negative; a flag is one letter or digit, else
    `InvalidIndicator(Status)`; there are exactly eleven fields.
13. **Given** a proprietary address, **then** only these three are decoded; every other `P` sentence is
    `Unsupported` as before (the talker `P` and the rest of the address as the type), and a
    standard sentence whose type is `GRMZ` is not a PGRMZ.
14. **Given** the fuzz target and the never-panics tests, **then** they cover the addresses and the
    assembler.

### From recorded output (#225)

Seen in gpsd's test logs (`third-party-data/gpsd/`); these amend the criteria above.

- **TXT text may hold commas.** Everything after the text identifier is the text, commas included.
  This replaces criterion 4's count of exactly four and Decision 2.
- **Other PASHR messages** (`PASHR,POS`, `,SAT`, `,XMG`): a first field of capital letters names another
  message of the same address. It is not decoded (`Unsupported`), in place of a field count error.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Proprietary sentences have a table of their own.** Alternative: put them in `SUPPORTED`.
   Trade-off: `SUPPORTED` is keyed by the type after a two-letter talker, so `GRMZ` there would also
   match `GPGRMZ`, a sentence nobody sends and that would be decoded as Garmin's; a second table
   keeps the two address shapes apart and costs one lookup and its tests. Recommendation: separate.
   Cost if wrong: moving three entries.
2. **TXT text may hold commas** (#225: real receivers send them). The earlier choice was to reject such
   a sentence, which lost the text. A sender that writes a comma in the text breaks the layout
   (the comma is the field delimiter); the decoder joins the fields back.
3. **The assembled text is the sentences joined with nothing between them.** A long text split over
   sentences is a single string that the sender cut at an arbitrary place, possibly in the middle
   of a word; a space or a newline between would add characters the sender never wrote.
   Alternative: keep the parts as a list. Trade-off: a list is exact and every consumer has to join;
   nobody wants the cut points. Recommendation: join. Cost if wrong: a field.
4. **The alarm number is 0 to 999 and nothing else is interpreted.** The only range the references
   give is "000 to 999" (one manual); what an alarm number means belongs to the device. The text is
   not parsed: it is what the crew reads. Recommendation: as written.
5. **PASHR's two status flags are kept as sent.** The page that documents the sentence gives their
   position and gives no meaning for any value, and says that sources disagree on whether the
   sentence is NMEA at all. A one-character field is accepted and not read. The ranges of the roll
   and the pitch (-180 to 180) are mine: the page gives none, and they are the widest a physical angle
   takes, so a real attitude is never rejected while a corrupt field is. Recommendation: as written.
   Cost if wrong: an enum for a flag, and a narrower pitch.
6. **PGRMZ's unit is `f` only.** The page shows lower case, as the receivers send it. Alternative:
   accept `F`. Trade-off: accepting is friendlier, and the standard letters for feet are upper case
   elsewhere in the table, which is the kind of guess that makes a decoder accept a sentence it does
   not understand. Recommendation: `f` only. Cost if wrong: one letter.
7. **Existing test changes, forced by the new support.** `unsupported_and_proprietary_sentences` used
   `PGRMZ,93,f,3` as its example of a proprietary sentence; PGRMZ is supported now, so the example
   becomes `PGRMM,WGS 84` (Garmin's map datum, which stays unsupported), with the same assertion.
   No check is weakened.

## Design

No UI. In `parse.rs`: three entries in `SUPPORTED` (TXT, ALR, ACK), a `PROPRIETARY` table (GRME, GRMZ,
ASHR), the types `Txt`, `Alr`, `Ack`, `Pgrme`, `Pgrmz`, `Pashr` and `FixDimension`, new `Field` variants
(`Text`, `TextId`, `Alarm`, `Condition`, `Acknowledge`, `Roll`, `Heave`, `Accuracy`, `Error`, `Status`)
and decoders from the shared helpers. In `message.rs`: `TextAssembler` and `Text`. The fuzz targets
gain the addresses and the text assembler.

## Budgets

No budget in `goals/budgets.toml` applies. The mutation score of `ingest` (ADR-0025, at least 0.85)
and the line-coverage floor apply, as for every group.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs` and `message/tests.rs`. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `parse::tests::txt_example` | unit |
| 2 | `parse::tests::txt_numbers` | unit |
| 3 | `parse::tests::txt_text` | unit |
| 4 | `parse::tests::txt_field_count` | unit |
| 5 | `message::tests::text_message_assembles` | unit |
| 6 | `parse::tests::alr_example` | unit |
| 7 | `parse::tests::alr_fields` | unit |
| 8 | `parse::tests::alr_and_ack_field_counts` | unit |
| 9 | `parse::tests::pgrme_example_and_unit` | unit |
| 10 | `parse::tests::pgrmz_example_and_mode` | unit |
| 11 | `parse::tests::pashr_example` | unit |
| 12 | `parse::tests::pashr_fields` | unit |
| 13 | `parse::tests::only_listed_proprietary_sentences_are_decoded` | unit |
| 14 | `parse::tests::parse_never_panics` (extended), `message::tests::assemblers_never_panic`, `crates/ingest/fuzz` | property / fuzz |

## Out of scope

Each item links to a deferred issue; none is dropped.

- DSC and DSE, digital selective calling: #145.
- The meaning of an alarm number, of a TXT text id, of the PASHR flags: device-specific, recorded in
  the decisions above, no issue (nothing to implement without a device).
- Other alert sentences (ACN, ALA, ALC, ALF, AKD): not sourced yet; the tracking issue #80 lists
  them.

## Sources

Public references only (ADR-0026); the standards were not consulted.

- ALR: the interface appendices of three equipment manuals (Furuno GS-100 and 1815, JRC JLN-720, the
  Oceansat AIS manual), which give the same layout `$--ALR,hhmmss.ss,xxx,A,A,c--c`: the time of the
  alarm condition change in UTC, the unique alarm number at the source (000 to 999, one manual),
  the condition (`A` threshold exceeded, `V` not exceeded), the acknowledge state (`A` acknowledged,
  `V` unacknowledged) and the description text. ACK: the JRC manual, `$--ACK,xxx`, the local alarm
  number, "used to acknowledge an alarm condition reported by a device".
- TXT: the Furuno FA-50 manual (`$--TXT,xx,xx,xx,c--c`) and the documentation of the `nmea` crate on
  docs.rs for u-blox receivers (total 01 to 99, the message number, the text identifier, which the
  receivers use for the severity, and any ASCII text), with the example of criterion 1.
- PGRME, PGRMZ and PASHR: gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html) and its examples;
  the page says that the PGRMZ layout line shows `M` where its field list says the mode, which I read
  as a typo, and that sources disagree on whether PASHR is NMEA.
- **Resting on one source, not confirmed in a second:** the three vendor sentences (gpsd alone); the
  range 000 to 999 of the alarm number (one manual); the 1 to 99 range of the TXT total (the u-blox
  text through one crate's documentation); the example of criterion 6 is shaped like the manuals'
  layouts and is not a capture.
