# SPEC-0013: NMEA 0183 sentences, group 6: navigation (APB, BOD, BWC, BWR, RMB, WPL, XTE, WCV, ZTG, AAM)

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want what another chartplotter, autopilot or GPS receiver says about the
active leg (the waypoints, the bearing and distance to the next one, the cross-track error, the time
to go and the arrival flags) as typed values in SI units, so that the engine can show them next to its
own navigation, compare them with it and notice when two devices on the boat disagree about where the
boat is going.

## Coverage goal

Sixth increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group). This group
is what a receiver or plotter sends while it navigates to a waypoint: the "active leg" sentences.
Not part of it, each with an issue (Out of scope): RTE and R00 (routes, which span several sentences,
so they need the assembly of #72), BWW, WNC, VDR, WDC, WDR and WFM (not sourced yet), XDR (#115) and
the encoding of any sentence.

## Scope

Extends `ingest::nmea0183::parse` with ten table entries. Everything in SPEC-0005, SPEC-0009 and
SPEC-0012 applies unchanged: framing (SPEC-0002, including the limit of 256 characters before CRLF),
absent fields as `None` (SPEC-0005 criterion 4), number rules (9), talker independence (11), field
counts (12), panic-freedom (13), the table test (15), the unit-letter rule (18), and the mode rule of
SPEC-0008 (a mode that is not a live fix makes the sentence void). A criterion below is only about
what is new.

| Sentence | Gives |
| --- | --- |
| APB | autopilot sentence B: status, cross-track error and the side to steer, arrival flags, bearing origin to destination, destination ID, bearing to destination, heading to steer |
| BOD | bearing from the origin waypoint to the destination waypoint, true and magnetic, and their IDs |
| BWC | time, destination position, bearing (true and magnetic) and distance to it, by great circle, and its ID |
| BWR | the same by rhumb line |
| RMB | status, cross-track error and side, origin and destination IDs, destination position, range, bearing, closing velocity, arrival flag |
| WPL | the position and name of one waypoint |
| XTE | status, cross-track error and side |
| WCV | closing velocity to a waypoint and its ID |
| ZTG | time and time remaining to a destination, and its ID |
| AAM | arrival-circle and perpendicular flags, the circle radius, the waypoint ID |

**These are another device's statements.** The decoder gives what a sender said. It does not decide
what the boat is doing, and it never produces a sentence: no code in this spec can send anything to an
autopilot or an alarm (charter, safety rules). Encoding is #130.

Output types are `geodesy::Angle`, `geodesy::Position`, metres, metres per second and seconds
(ADR-0013). Exact conversions: 1 nautical mile is 1852 m, 1 knot is 1852/3600 m/s.

## Acceptance criteria

Examples are hand-built, not copied from another project's tests (ADR-0026). Sentences below are shown
without their checksum; the tests add it.

**Shared rules**

1. **Given** a waypoint ID field, **then** an empty one is absent; any other is kept as the sender wrote
   it (a `WaypointId`); an ID with an ASCII control character is `InvalidWaypointId` with the field
   of the ID. SPEC-0002 already limits a sentence to 256 printable ASCII characters, so an ID is shorter
   than that (Decision 4).
2. **Given** a bearing and its reference letter (`T` or `M`), **then** the value is a `Bearing` that
   keeps its reference; the angle follows the angle rule (0 to 360 inclusive, 360 is north and becomes 0), a letter that is not `T` or `M`
   is `InvalidIndicator`, and where a sentence fixes the letter (BOD, BWC, BWR: `T` then `M`) a
   different letter is `InvalidUnit`. A true and a magnetic bearing are never converted into each
   other (Decision 1).
3. **Given** a distance in nautical miles with its unit letter `N`, **then** it is returned in metres
   (×1852); a negative one is `OutOfRange(Distance)`; the unit-letter rule applies.
4. **Given** a cross-track error and its direction, **then** the magnitude is metres and
   non-negative (as 3), and the direction is the sender's `L` or `R` kept as `Steer::Left` or
   `Steer::Right`; any other letter is `InvalidIndicator`; an empty magnitude gives no cross-track
   error (a valid letter is ignored there, an invalid one is still an error); a magnitude with an empty direction gives a magnitude and no side
   (Decision 1). A cross-track error is never returned as a signed number.
5. **Given** an arrival flag, **then** `A` is `true`, `V` is `false`, empty is absent, anything else
   is `InvalidIndicator`.
6. **Given** a mode indicator (BWC, BWR, RMB, XTE, WCV), **then** the rule of SPEC-0008 applies: empty
   or missing is allowed (NMEA 2.3 added the field), a live mode (`A`, `D`, `F`, `P`, `R`) is kept
   and anything else (`N`, `E`, `M`, `S`, an unknown letter, more than one character) makes the
   sentence void.
7. **Given** a closing velocity in knots, **then** it is returned in metres per second and may be
   negative (the boat is moving away from the waypoint); it must be a finite number, and has no
   other limit (Decision 7).

**Per sentence**

8. **APB.** **Given** `$ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,090.0,T,092.0,T`, **then** it is valid;
   the cross-track error is 463.0 m, steer left; arrival circle and perpendicular both `false`; the
   bearing from origin to destination 87.5° true; the destination `MARK1`; the bearing to the
   destination 90.0° true; the heading to steer 92.0° true. An APB has exactly 14 fields. Field 1
   must be `A`, otherwise (`V`, empty, any other letter) the sentence is void. Field 2 is live only when
   it is empty or `A`: `V`, or any other letter or text, makes it void too (Decision 3). The cross-track unit letter is `N`.
9. **BOD.** **Given** `$ECBOD,085.0,T,092.5,M,MARK2,MARK1`, **then** the true bearing is 85.0°, the
   magnetic bearing 92.5°, the destination `MARK2` and the origin `MARK1`. A BOD with five fields
   (no origin: a plain GOTO) has no origin. A BOD has five or six fields.
10. **BWC and BWR.** **Given** `$GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,A`,
    **then** the time is 12:35:19, the position 48°07.04′ N 122°17.34′ W, the true bearing 45.0°, the
    magnetic bearing 52.0°, the distance 23 150 m, the waypoint `MARK3`, the mode `A`. The same
    fields with the address `BWR` give a BWR, and the two are different sentence types (Decision 5).
    Twelve or thirteen fields; the bearings and distance may be empty; a BWC with the mode `S` is void.
11. **RMB.** **Given** `$GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A`, **then**
    it is valid; the cross-track error 555.6 m, steer right; origin `MARK1`, destination `MARK2`; the
    destination position 48°07.04′ N 122°17.34′ W; the range 4630 m; the bearing 75.0° (always true:
    there is no reference letter); the closing velocity 1.646 m/s; the arrival flag `false`; the mode
    `A`. Thirteen or fourteen fields. Status `A` is required, otherwise void. The range has no
    upper limit (Decision 7).
12. **WPL.** **Given** `$ECWPL,4807.04,N,12217.34,W,MARK1`, **then** the position is 48°07.04′ N
    122°17.34′ W and the name `MARK1`. Exactly five fields. A WPL has no status: absent fields are
    `None`.
13. **XTE.** **Given** `$GPXTE,A,A,0.15,L,N,A`, **then** it is valid, the cross-track error 277.8 m,
    steer left, the mode `A`. `$GPXTE,V,V,,,N,S` is void. Five or six fields. Fields 1 and 2 follow the
    rule of APB (criterion 8).
14. **WCV.** **Given** `$GPWCV,4.2,N,MARK2,A`, **then** the closing velocity is 2.161 m/s, the waypoint
    `MARK2` and the mode `A`. Three or four fields. An empty or missing mode is accepted (Decision 3).
15. **ZTG.** **Given** `$GPZTG,123519,014530,MARK2`, **then** the time is 12:35:19, the time remaining
    6330 s and the destination `MARK2`. Exactly three fields. The time remaining is `hhmmss` with
    optional decimals, `hh` 00 to 99, `mm` and `ss` below 60 (Decision 6); anything else is
    `InvalidDuration`.
16. **AAM.** **Given** `$GPAAM,V,V,0.05,N,MARK1`, **then** the arrival circle and the perpendicular
    flags are `false`, the radius 92.6 m, the waypoint `MARK1`. Exactly five fields. AAM has no
    status: it is never void.

**All sentences**

17. **Given** each of the ten sentences, **then** an empty field is absent (`None`), never zero, a
    field count outside its range is `FieldCount`, and a sentence with every optional field empty
    decodes; a table test checks that each entry in `SUPPORTED` has an example, absent cases and a
    field-count range that cover its decoder.
18. **Given** any bytes, **then** the decoder neither panics nor allocates more than the length of
    the sentence (a fuzz target covers the ten new addresses).
19. **Given** the existing sentences, **then** their results are unchanged (the existing tests pass
    unchanged, except the one listed in Decision 9).

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Public type shapes.** `Apb`, `Bod`, `Bwc`, `Bwr`, `Rmb`, `Xte`, `Wcv` and `Ztg` and `Aam` and
   `Wpl` as structs with `talker`; `Apb`, `Rmb` and `Xte` as `Validity<…Data>`. `CrossTrack
   { distance: f64, steer: Option<Steer> }`, `Steer::{Left, Right}`, `Bearing { angle: Angle, reference:
   BearingReference }` with `True` and `Magnetic`, `WaypointId(String)`. What it does now: the
   decoder returns the sender's words (a distance, and which way the sender says to steer) and each
   bearing in the reference the sender used. Alternatives: (a) one signed cross-track number (positive
   to starboard); (b) bearings converted to true with the variation from a store. Trade-off: "direction
   to steer" is the opposite of the side the boat is on, and a signed number needs a convention that
   every consumer must apply the same way; a wrong sign on a cross-track error is a safety defect in
   exactly the sentence an autopilot is steered by. Keeping the sender's words puts the convention in
   one later place (the mapping, #121) where it is tested against the engine's own cross-track error.
   Conversion between true and magnetic needs the variation, which the decoder does not have.
   Recommendation: keep the sender's words. Cost if wrong: every consumer changes, but there is none
   today; the conversion is a small function.
2. **Decode only; no encoder, and nothing from these sentences reaches an autopilot or an alarm.**
   Alternative: write the encoder for APB, RMB, BWC and XTE in the same spec, since driving an
   autopilot is the main use of these sentences. Trade-off: an encoder is the one place in the
   engine where output can steer a boat; it needs its own spec, a safety case (who may enable it,
   what happens on a stale input, what an operator sees) and tests that decode what it encodes;
   putting it here would make the safety rule an afterthought of a decoding spec. Recommendation:
   separate, #130. Cost if wrong: none now; a later spec.
3. **Void rules.** Void: APB and XTE with field 1 not `A`, or field 2 anything but empty or `A`; RMB with
   status not `A`; any mode that is not live (criterion 6). Not void: field 2 empty or `A`; the arrival flags (they are
   information, not validity); WCV with no mode (the source is inconsistent about it, see Sources).
   (A first draft voided only on `V` and so believed any other letter in field 2, `X` or `v` or a
   garbled byte; a review found it and it now follows field 1, which already voided on any other
   letter, and RMC's status.) Alternative: also void when field 2 is empty. Trade-off: a sender that always sends `V` in field 2
   (a Loran-C "cycle lock" flag, which has no meaning on a GPS boat) has all its APB and XTE dropped;
   a sender that really has a warning would otherwise be believed. Dropping is the safe failure (the
   data goes absent, nothing wrong is shown) but the loss is invisible except as a missing value.
   Recommendation: as written, because the source says `V` is a warning. Cost if wrong: a one-line
   change, and a test for each reported sender.
4. **Waypoint IDs have no limit of their own.** The framing already stops a sentence at 256 ASCII
   characters, so an ID in any of these sentences is under 250 characters (the shortest, WPL, uses 33
   for the rest; the limit was 80 when this was drafted and #138 raised it); a separate cap would add a rejection path and save no memory. One vendor's
   interface manual gives 15 characters for an RMB destination ID; a second limit would reject
   senders that exceed it, which is the opposite of the broad-coverage goal. Alternative: reject
   above 15, 16 or 32. Recommendation: none; ASCII control characters are rejected because an ID is
   shown and recorded. What happens as the code grows: the longest ID is bounded by the sentence
   limit; if memory per sentence ever matters, an ID limit is added then, with a test.
5. **BWC and BWR are two sentences** with a shared data type, not one with a "method" flag. Great
   circle and rhumb line differ in meaning (the bearing along a great circle changes along the leg),
   and a sentence's type is already what the table keys on. Alternative: `WaypointBearing { method }`.
   Trade-off: one type is less code, but a consumer that ignores the method would mix two different
   bearings. Recommendation: two. Cost if wrong: merge two variants.
6. **ZTG time remaining** is `hhmmss.ss` with `hh` up to 99, returned in seconds. 99 is the largest
   value two digits hold; a longer trip is not representable by the sender. Alternative: reject 24 h
   or more (a time of day rule). Trade-off: a 3-day passage is a real destination time, and ZTG's own
   field says "time remaining", not a time of day. Recommendation: allow up to 99 h 59 min. Cost if
   wrong: tighten one comparison.
7. **Closing velocity may be negative; distances and velocities have no upper limit.** A velocity
   towards a waypoint is negative when the boat moves away (one manufacturer's example shows `-0.0`);
   rejecting it would lose a real value. A range limit would be a number I could not source (one
   vendor says a receiver shows 999.9 nm for anything farther). The plausibility of a value is a store
   decision (#120), as for the GST deviations in SPEC-0011. Recommendation: finite only. Cost if
   wrong: a range check in the decoder.
8. **APB has 14 fields.** The only layout I could source ends at the heading reference. I have not
   seen a source for a mode indicator on APB, so a 15-field APB is a `FieldCount` error today.
   Alternative: accept 15 and read the last as a mode. Trade-off: guessing a field I cannot source
   against rejecting a sender that has one. Recommendation: 14 until a source is found (#131). Cost
   if wrong: some autopilot-feeding plotters are not decoded; the failure is visible.
9. **One existing test changes.** `unsupported_and_proprietary_sentences` used `GPRMB,A,0.66,L,003,004,`
   as its example of a sentence whose type "only starts like a supported one". RMB is supported now,
   so the example becomes `GPRMX,A,0.66,L,003,004,` and the assertion is the same. It is a change
   forced by the new support, not a weaker check. Recommendation: as written.

## Sources

Public references only (ADR-0026). Excerpts from a fetched page and from web search results; the
standards were not consulted.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the layout of every sentence in this group
  (field order, units, letters, which fields may be empty), the FAA mode letters, the 82-byte frame
  limit "violated by many vendors", and BOD replaced by BWW in NMEA 4.00.
- Manufacturer manuals found by search (Furuno GP-150, GP-80, FR-1500 and FR-2105 excerpts, a JRC
  JR-8600 excerpt, Magellan and Garmin manuals): RMB layout and the statuses `A`/`V` (a warning),
  direction to steer `L`/`R`, the arrival status, the closing velocity in knots, and the mode
  indicator (Edition 2). One of these manuals gives 15 characters for an RMB destination ID
  (Decision 4), and one RMB example shows a closing velocity of `-0.0` (Decision 7); I did not record
  which manual, and these two points rest on that one excerpt each. Garmin manuals list which of these sentences the devices send, and not
  their layouts.
- Other open-source parsers, field-name comments only (go-nmea and nmea_plus for RMB) and Novatel's
  OEM7 documentation for GPRMB (the closing velocity may be negative; a range above 999.9 nm is
  shown as 999.9).
- **Resting on one source, not confirmed in a second:**
  - the layouts of APB, BOD, BWC, BWR, WPL, XTE, WCV, ZTG and AAM: gpsd alone (RMB has three);
  - the second status field of APB and XTE (cycle lock): gpsd, with the same words as RMB's
    manufacturer manuals for the first status;
  - the meaning of RMB's arrival flag: gpsd says "circle entered", two manuals say "circle entered or
    perpendicular passed" and one says "perpendicular passed", so the field is stored as "arrival"
    without that distinction;
  - the NMEA version that added the WCV mode: gpsd says both 2.3 and 3 (Decision 3);
  - the absence of a mode on APB (Decision 8).
  If a receiver disagrees, the criterion changes before the code.

## Design

No UI. Decoding only: `crates/ingest/src/nmea0183/parse.rs` gets ten `SUPPORTED` entries, the new
types and the new helpers (`bearing`, `cross_track`, `waypoint_id`, `arrival_flag`, `duration`); the
mode rule reuses `optional_mode` of SPEC-0008. The fuzz target's address list gains the ten
addresses.

## Budgets

No budget in `goals/budgets.toml` applies. The mutation score of `ingest` (ADR-0025, at least 0.85)
and the line-coverage floor apply, as for every group.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`. The names are the plan; the test-writing pass may split
them.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `parse::tests::waypoint_ids` | unit |
| 2 | `parse::tests::bearing_references` | unit |
| 3 | `parse::tests::nautical_mile_distances` | unit |
| 4 | `parse::tests::cross_track_and_steer` | unit |
| 5 | `parse::tests::arrival_flags` | unit |
| 6 | `parse::tests::navigation_modes_void_or_keep` | unit |
| 7 | `parse::tests::closing_velocity_may_be_negative` | unit |
| 8 | `parse::tests::apb_example_and_voids` | unit |
| 9 | `parse::tests::bod_example_and_origin` | unit |
| 10 | `parse::tests::bwc_and_bwr_examples` | unit |
| 11 | `parse::tests::rmb_example_and_voids` | unit |
| 12 | `parse::tests::wpl_example` | unit |
| 13 | `parse::tests::xte_example_and_void` | unit |
| 14 | `parse::tests::wcv_example` | unit |
| 15 | `parse::tests::ztg_example_and_limits` | unit |
| 16 | `parse::tests::aam_example` | unit |
| 17 | `parse::tests::a_sentence_with_every_field_empty_decodes`, and the existing generic tests, extended for the ten sentences: `field_count_and_extensions`, `field_probes_cover_every_supported_sentence`, `every_supported_sentence_has_examples` | unit |
| 18 | `parse::tests::parse_never_panics` (extended), `crates/ingest/fuzz` | property / fuzz |
| 19 | the existing tests | unit |

## Out of scope

Each item links to a deferred issue; none is dropped.

- RTE and R00 (routes over several sentences, so they need the assembly of #72): #132.
- BWW, WNC, VDR, WDC, WDR and WFM: layouts for the last three are not sourced yet: #133.
- Encoding sentences for an autopilot or another device: #130.
- A mode indicator on APB: #131.
- XDR (needs a data model): #115. GSV (multi-sentence) and the rest of #80: #72, #80.
- Sentences over 256 characters: #137 (recording them; the limit itself was raised in SPEC-0002).
- Which store path a leg statement goes to, and comparing it with the engine's own cross-track error:
  #121.
