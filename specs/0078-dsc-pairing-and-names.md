# SPEC-0078: NMEA 0183 DSC: pair a call with its expansion, and name the remaining codes

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0026

## User story

As a skipper whose radio reports a distress call, I want the call shown at once, its finer position
added when the radio's expansion sentence arrives, and to be told when it never arrives, so that a call
is neither held back nor taken for complete when it is not.

## Scope

In `ingest::nmea0183::dsc`: a `DscAssembler` that takes the decoded DSC and DSE of one input and says what
happened, and names for the codes SPEC-0034 left as numbers. Pure: time is an argument. As in SPEC-0034,
nothing reaches the alarms or the autopilot.

## Acceptance criteria

1. **Given** a DSC with no expansion indicator, **then** it is `Received` at once with no expansion expected.
2. **Given** a DSC with the indicator `E`, **then** it is `Received` at once with an expansion expected: the
   call is never held back.
3. **Given** then a DSE of the same talker and address, **then** the call is `Expanded` with it, once; a set
   of several DSE sentences expands the call when its last sentence arrives, in number order.
4. **Given** no complete DSE within 3 s of the call (or of the set's last sentence), **then** the call is
   `ExpansionMissing`, once, whether it is noticed by `expire` or by the next sentence; exactly 3 s is still
   in time.
5. **Given** a DSC that expects an expansion and has no address, **then** it is `Received` and at once
   `ExpansionMissing`.
6. **Given** a DSE that matches no waiting call (none, another address or talker, a number out of order or a
   different total), **then** it is `Unmatched` and any waiting call keeps waiting.
7. **Given** the same call again while it waits (the radio repeats a distress alert), **then** it is
   `Received` again, the wait starts again, the DSE sentences already received are kept and nothing is missing; a different call from the same talker and
   address first reports the waiting one as `ExpansionMissing`.
8. **Given** 16 calls waiting and one more, **then** the one that has waited longest is `ExpansionMissing`.
9. **Given** a first telecommand, **then** `telecommand()` names 00, 01, 03, 04, 05, 06, 09, 10, 12, 13, 15, 18,
   21 and 26; any other code is kept as `Other(code)`. A distress alert has none.
10. **Given** field 4 of a distress alert, or of a call whose first telecommand is 10 (acknowledgement) or 12
    (relay), **then** it is the subsequent communication, named as a first telecommand
    (`subsequent_communication()`); **given** any other call, it is the second telecommand
    (`second_telecommand()`), which names 00 to 13 and 26. Each is `None` where the other applies.
11. **Given** a DSE data set, **then** `kind()` names codes 00 to 06 (enhanced position, position source and
    datum, speed, course, station identification, geographic area, persons on board); any other code is
    `Other(code)`. The data stays as sent.
12. **Given** any sequence of calls, expansions and times, **then** the assembler does not panic and holds at
    most 16 calls.

## Budgets

None.

## Decisions

Ordered by cost of changing later.

1. **A call is reported at once, and the expansion follows as a second event.** Alternative: hold a call
   that expects an expansion until it arrives. Trade-off: holding delays a distress call by up to 3 s, and a
   radio that repeats its alerts before sending the expansion could delay it longer. Cost: the consumer has
   to update a call it has already shown.
2. **The wait is 3 s**, the limit of every other group of sentences (SPEC-0014). The radio sends the DSE
   right after the DSC, and a sentence takes under 0.2 s at 4800 baud. Alternative: a longer wait, such as
   10 s, which delays the news that it is missing. Cost if wrong: the finer position (under 2 km) is reported
   as missing and then unmatched.
3. **A repeated call restarts the wait and keeps the DSE sentences already received.** ITU-R M.493 lets a
   radio send a single-frequency distress alert five times and the expansion once after the last.
   Alternative: the wait runs from the first copy, which would report the expansion missing while the radio is
   still repeating. Cost if wrong: a missing expansion is reported late, by the length of the repeats.
4. **Codes are named where the ITU recommendation and canboat agree** (telecommands). The expansion codes
   other than 00 rest on canboat alone: established open-source practice.
   Alternative: leave them as numbers. Cost if wrong: an expansion set is given the wrong name. Their data is
   not parsed (#284).

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3, 5 | `dsc::pairing::tests::a_call_is_reported_at_once_and_expanded_by_its_dse` and neighbours | unit |
| 4, 6, 7, 8 | `dsc::pairing::tests` | unit |
| 9, 10, 11 | `dsc::tests::telecommands_and_expansion_codes_have_names` | unit |
| 12 | `nmea0183_message` fuzz target | fuzz |

## Out of scope

- Reading the data of the expansion sets other than the enhanced position: none has a public capture or
  NMEA layout: #284.
- The shape of a sparse alert: #283.
- Showing a call or raising an alarm: a spec of the alert layer (#287).

## Sources

- ITU-R M.493-16 (public from the ITU): the symbols of the first and second telecommands (Table A1-3),
  the subsequent-communications field of alerts, relays and acknowledgements (Tables A1-4), the repeat of a
  distress alert and its expansion (section 11.4).
- canboat (Apache-2.0), `docs/canboat.json`: the same telecommands and the expansion data codes 100 to 106.
  The NMEA code is the symbol without its leading 1 (SPEC-0034, Decision 5).
