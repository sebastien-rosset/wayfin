# SPEC-0016: NMEA 0183 sentences, group 8: GSV, RTE and R00, with assembly of the whole message

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the satellites a receiver sees (position in the sky and signal
strength) and the routes a plotter sends as complete messages, each assembled from its sentences in
order, so that the engine can show the quality of the fix and compare a plotter's route with its own,
and so that a message with a lost sentence is never shown as if it were complete.

## Coverage goal

Eighth increment of the tracking issue #80, the GSV item of it, and #132 (RTE and R00). First users of
the assembler of SPEC-0014 (#72). Not part of it, each with an issue (Out of scope): the meaning of
the GSV signal id (a per-constellation table I could not source), and `Rnn` route sentences other
than R00.

## Scope

Extends `ingest::nmea0183::parse` with three table entries (GSV, RTE, R00), and adds
`ingest::nmea0183::message` with two typed assemblers built on SPEC-0014's `assemble::Assembler`:
`GsvAssembler` and `RouteAssembler`. `parse` stays pure and stateless: it decodes one sentence, which
for GSV and RTE is one fragment. Everything in SPEC-0005, SPEC-0009, SPEC-0012, SPEC-0013 and
SPEC-0014 applies unchanged: framing (SPEC-0002, 256 characters), absent fields as `None`, number
rules, talker independence, field counts, panic-freedom, the table test, the assembler's bounds and
timeout. A criterion below is only about what is new.

## Acceptance criteria

GSV (one sentence):

1. **Given** `GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00` (a public example),
   **then** the sentence is 1 of 3, 11 satellites are in view, and the four satellites are 3 (elevation
   3 degrees, azimuth 111 degrees, SNR 0 dB), 4 (15, 270, 0), 6 (1, 10, 0) and 13 (6, 292, 0).
   **Given** `GLGSV,3,3,09,88,07,028` (the second public example, whose last satellite has no SNR
   field at all), **then** it is 3 of 3, nine in view, and satellite 88 with elevation 7 degrees,
   azimuth 28 degrees and no SNR.
2. **Given** a satellite block, **then** each of its four fields may be empty and is then `None`; a
   block whose four fields are all empty is padding and is not a satellite (Decision 2).
3. **Given** the numbers, **then** the total is a whole number 1 to 9 and the number is 1 to the total,
   else `OutOfRange` with the field (`Total` or `Number`; an empty one too, since the sentence could
   not be placed in its group); the satellites in view are a whole number
   that fits a byte; a satellite id is a whole number from 0 to 999, the bound of GSA (SPEC-0011, Decision 5), so a
   satellite is the same in both; the elevation is from -90 to
   90 degrees, the azimuth from 0 to 360 (360 is 0, the angle rule), the SNR from 0 to 99 dB, else
   `OutOfRange` with the field (`Elevation`, `Azimuth`, `Snr`); a non-number is `InvalidNumber` with
   the field.
4. **Given** the field count, **then** after the three header fields come blocks of four; a sentence
   may end with one more field, the signal id (Decision 3), or with the first three fields of one more
   block (the SNR missing, as in criterion 1's second example); any other count, or more than 12
   blocks, is `FieldCount`.
5. **Given** the signal id, **then** it is up to two letters or digits and is kept as the sender wrote
   it, uninterpreted (Decision 4); anything else is `InvalidIndicator(SignalId)`; empty is `None`.

GSV (the whole message, `GsvAssembler`):

6. **Given** the three sentences of one group in order (4, 4 and 3 satellites, 11 in view), **then** the
   first two return `Pending` and the third returns the whole `SatellitesInView`: the talker, 11 in
   view and the 11 satellites in the order sent.
7. **Given** groups of different talkers (`GP`, `GL`, `GN`), **then** they assemble independently, even
   when their sentences are interleaved.
8. **Given** a group with a sentence lost, **then** it is never completed: the next sentence is
   `Rejected(OutOfOrder)` (SPEC-0014 criterion 20) and nothing is returned for it.
9. **Given** sentences of one group that disagree on the number of satellites in view or on the signal
   id, **then** the last one returns `Inconsistent`, nothing is returned, and the group is gone.
10. **Given** a group whose next sentence has not arrived within the timeout (3 s by default, an
    argument as in SPEC-0014), **then** it is discarded and a later sentence of it is an orphan.

RTE and R00 (one sentence):

11. **Given** `GPRTE,1,1,c,0` (the public example), **then** it is 1 of 1, a complete route, with the
    route id `0` and no waypoints. **Given** `GPRTE,2,1,c,ROUTE1,A,B,C`, **then** it is 1 of 2 with the
    route id `ROUTE1` and the waypoints `A`, `B`, `C` in order.
12. **Given** the mode, **then** `c` or `C` is a complete route and `w` or `W` a working route (the
    waypoint just left, the one heading to, then the rest); empty is `None`; anything else is
    `InvalidIndicator(Mode)`.
13. **Given** the total and the number, **then** the rules of criterion 3 apply (`Total`, `Number`).
14. **Given** the route id and the waypoints, **then** each is kept as sent (SPEC-0013 Decision 4);
    one with an ASCII control character is `InvalidWaypointId`; empty entries at the end of the list
    are dropped; an empty entry in the middle is `EmptyRouteEntry`. The most waypoints in a sentence
    are those the framing allows (Decision 6).
15. **Given** `GPR00,A,B,C`, **then** it is a list of waypoints `A`, `B`, `C`, with the same entry
    rules as criterion 14, and `GPR00,` (one empty field) is an empty list.

RTE (the whole message, `RouteAssembler`):

16. **Given** the sentences of one route in order, **then** the last returns the whole `Route`: the
    mode, the route id and every waypoint in the order sent, across the sentences. A route of one
    sentence completes at once.
17. **Given** a route with a sentence lost, **then** it is never completed (as criterion 8); **given**
    sentences that disagree on the mode or the route id, **then** the last returns `Inconsistent` and
    the group is gone (as criterion 9). A route with a missing mode in every sentence is accepted.
18. **Given** the fuzz target and the never-panics tests, **then** they cover the three addresses and
    both assemblers.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **`parse` decodes a fragment; assembling is a separate typed layer.** Alternative: a stateful
   parser that returns whole messages. Trade-off: a stateful `parse` would need a clock and would stop
   being a pure function that replays, fuzzes and tests the same way as the other thirty-odd
   sentences; the price of the layer is that a caller wires two steps (decode, then `push`), which
   is one `match` and what the transports of #71 will do. Recommendation: layered. Cost if wrong: a
   wrapper type that owns the clock.
2. **A block that is entirely empty is padding, not a satellite; a block with some fields is kept.**
   Receivers pad the last sentence of a group with empty blocks, and a satellite with no id and no
   position says nothing. Alternative: keep every block as a satellite with all fields `None`.
   Trade-off: keeping them makes the number of satellites listed depend on padding. A block that
   has an id but no SNR (a satellite the receiver sees and does not track) is real and is kept.
   Recommendation: skip the empty ones. Cost if wrong: one condition.
3. **The signal id is the field after the blocks, found by counting.** The public layout lists the
   signal id after the blocks (NMEA 4.10 and later), so a count of 3 + 4k + 1 is k blocks and a
   signal id. It is ambiguous with a last block of one field (only an id), which no sender I found
   sends, so it is read as the signal id. A count of 3 + 4k + 2 is rejected: a block of an id and an
   elevation has no source. Alternative: accept it as a partial block. Trade-off: accepting would
   guess a layout I have no example of; rejecting costs a sender that truncates there. Recommendation:
   as written. Cost if wrong: one `match` arm and a test with a capture.
4. **The signal id is not interpreted.** What it means depends on the constellation (the same number
   is a different band on two systems), and I found no public table. It is kept as text next to the
   satellites, so a consumer can group a constellation's sentences by it. A decoded signal band
   (#143) needs a sourced table. Alternative: a number 0 to 15. Trade-off: a number invites a reader to
   assume a meaning. Recommendation: text.
5. **At most 12 blocks per sentence.** The only number the source gives is that the standard does not
   allow more than 12 satellite blocks and many receivers exceed that; the usual sentence carries
   four. 12 is three times the usual sentence and a sentence of 12 full blocks is about 190
   characters, under the 256 of SPEC-0002. Alternative: no limit of its own (the framing allows more
   than 50 empty blocks). Trade-off: a limit rejects a sender that packs more; no limit lets a
   hostile sentence make 60 phantom entries, which the padding rule (Decision 2) already drops, so the
   bound is for the count of real satellites per sentence. Recommendation: 12. What happens as the
   code grows: a group is at most 9 sentences of 12, so 108 satellites per talker and signal; if a
   receiver is seen with more, raise it with a capture. Cost if wrong: one constant.
6. **Waypoints per RTE sentence are bounded by the framing, not by a number of their own.** A route
   sentence of 256 characters holds at most 119 waypoint ids of one character (123 fields in all, four of them the header), and no source gives a lower figure. Alternative: a limit of 10 or 20. Trade-off: a lower number rejects a long route that
   a sender splits unevenly. The route as a whole is at most 9 sentences, so about 1000 waypoints.
   Recommendation: the framing. Cost if wrong: a constant. A trailing empty entry is dropped (many
   senders end the list with a comma) and a middle one is an error, since dropping it would remove a
   leg without a trace.
7. **Fragments that disagree are dropped, not merged.** Two sentences of one group that disagree on the
   number in view, the signal id, the mode or the route id came from two different transmissions. The
   result would be a message nobody sent. Alternative: believe the first. Trade-off: dropping loses
   one cycle of satellites; GSV repeats every second. Recommendation: drop. Cost if wrong: a rule.
8. **R00 is the list only, and `Rnn` other than R00 stay unsupported.** The source gives a layout
   for R00 (waypoint ids) and lists `Rnn` as obsolete routes with none. Recommendation: as written.
9. **Existing tests change, forced by the new support.** Three tests used GSV as their example of a
   sentence that is valid but not in the table (`unsupported_and_proprietary_sentences` twice, and
   the checksum test of `framing_errors_pass_through_unchanged`), and one list of addresses for the
   never-panics test named it as unsupported. GSV is supported now, so each example becomes `GPGRS`
   (GNSS range residuals, which stays unsupported), keeping the assertion. The XDR example in the same
   test is not changed here. No check is weakened.

## Design

No UI. In `parse.rs`: three `SUPPORTED` entries, the types `Gsv`, `SatelliteInView`, `Rte`,
`RouteMode`, `R00`, new `Field` variants (`Total`, `Elevation`, `Azimuth`, `Snr`, `SignalId`) and
`ParseError::EmptyRouteEntry`, and decoders from the shared helpers. In `message.rs`: `GsvAssembler`,
`RouteAssembler`, `SatellitesInView`, `Route` and `Assembled<T>` (`Complete`, `Pending`, `Rejected`,
`Inconsistent`), wrapping `Assembler` with the key (talker, sentence type, no sequence id) and the
consistency check. The fuzz targets gain the addresses and a fragment script that goes through both
assemblers.

## Budgets

No budget in `goals/budgets.toml` applies. The mutation score of `ingest` (ADR-0025, at least 0.85)
and the line-coverage floor apply, as for every group.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs` and `crates/ingest/src/nmea0183/message/tests.rs`. The
names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `parse::tests::gsv_examples` | unit |
| 2 | `parse::tests::gsv_empty_fields_and_padding` | unit |
| 3 | `parse::tests::gsv_ranges` | unit |
| 4 | `parse::tests::gsv_field_counts` | unit |
| 5 | `parse::tests::gsv_signal_id` | unit |
| 6 | `message::tests::gsv_group_completes` | unit |
| 7 | `message::tests::gsv_talkers_are_independent` | unit |
| 8 | `message::tests::gsv_lost_sentence_is_never_complete` | unit |
| 9 | `message::tests::gsv_inconsistent_sentences` | unit |
| 10 | `message::tests::gsv_timeout` | unit |
| 11 | `parse::tests::rte_examples` | unit |
| 12 | `parse::tests::rte_modes` | unit |
| 13 | `parse::tests::rte_total_and_number` | unit |
| 14 | `parse::tests::rte_waypoint_entries` | unit |
| 15 | `parse::tests::r00_examples` | unit |
| 16 | `message::tests::route_completes_in_order` | unit |
| 17 | `message::tests::route_lost_and_inconsistent_sentences` | unit |
| 18 | `parse::tests::parse_never_panics` (extended), `message::tests::assemblers_never_panic`, `crates/ingest/fuzz` | property / fuzz |

## Out of scope

Each item links to a deferred issue; none is dropped.

- The meaning of the GSV signal id per constellation: #143.
- `Rnn` route sentences other than R00 (obsolete in the source, no layout): recorded in #132, which
  stays open for them.
- Which store path a route or the satellites in view go to, and comparing a received route with the
  engine's own: #121 (the leg statements issue).
- Assembling the multi-sentence messages of AIS and TXT: #73 and the TXT group of this PR.

## Sources

Public references only (ADR-0026); the standards were not consulted.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html), GSV: total sentences in the group, the
  number of this sentence (1 to 9), satellites in view (leading zeros), the repeating block of
  satellite id, elevation (-90 to 90), azimuth (0 to 359) and SNR (00 to 99), the signal id after the
  blocks (4.10 and later), the note that a receiver may report satellites it is not tracking with a
  null SNR, the note that the standard does not allow more than 12 quadruples and that many
  receivers exceed it, and the two examples of criterion 1.
- The same page, RTE: total, number, mode (`c` complete, `w` working: the waypoint just left, the one
  heading to, then the rest), route id, waypoint ids; the example `$GPRTE,1,1,c,0*07`; and that some
  Garmin units send `$GPR00` with the waypoint-list layout. R00: `$--R00,c---c,c---c,....*hh`,
  "Waypoints in active route". `Rnn` is in the obsolete list as "Routes".
- **Resting on one source, not confirmed in a second:** the layouts of GSV, RTE and R00 (gpsd alone);
  the case of the mode letter (the page shows lower case; accepting upper case is mine, Decision
  noted in criterion 12); the signal id text rule (up to two characters, mine); the absence of any
  per-sentence satellite limit (the 12 is the page's figure for a group, applied here per sentence,
  Decision 5).
