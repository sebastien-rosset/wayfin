# SPEC-0015: NMEA 0183 sentences, group 7: BWW, WNC, VDR, WDC, WDR and WFM

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the bearing and distance between two waypoints that a plotter sends
(BWW, WNC) and the set and drift of the current that an instrument sends (VDR) as typed values in SI
units, so that the engine can show them next to its own leg and tide figures and notice when a device
on the boat disagrees with them.

## Coverage goal

Seventh increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group), and
#133. BWW replaced BOD in NMEA 4.00 (gpsd's reference says so), so a
boat on a 4.00 network sends BWW where an older one sends BOD (SPEC-0013).

WDC (distance to a waypoint, great circle), WDR (the same, rhumb line) and WFM (route following)
were added for #133. gpsd lists them without a layout; the layouts are those of nmea_plus.
following mode) as obsolete, and gives no field layout for any of them; I found no second public
source. They stay `Unsupported` until a layout is sourced.

## Scope

Extends `ingest::nmea0183::parse` with three table entries. Everything in SPEC-0005, SPEC-0009,
SPEC-0012 and SPEC-0013 applies unchanged: framing (SPEC-0002), absent fields as `None` (SPEC-0005
criterion 4), number rules (9), talker independence (11), field counts (12), panic-freedom (13), the
table test (15), the unit-letter rule (18). A criterion below is only about what is new.

## Acceptance criteria

1. **Given** the BWW example `IIBWW,085.0,T,092.5,M,MARK2,MARK1`, **then** the true bearing is 85.0
   degrees, the magnetic bearing 92.5 degrees, the destination `MARK2` ("TO waypoint") and the origin
   `MARK1` ("FROM waypoint"). Empty fields are `None`. The letters are fixed: `T` after the first
   bearing and `M` after the second; any other letter, or none beside a bearing, is `InvalidUnit` with
   the field `Bearing`. A bearing of 360 is 0 (the angle rule). BWW has exactly six fields.
2. **Given** the WNC example `GPWNC,6.8,N,12.6,K,MARK2,MARK1`, **then** the distance is 12 593.6 m, the
   destination `MARK2` and the origin `MARK1`. The distance is the first of the two that is present;
   when both are present they must agree within what their printed precision allows (half a unit of
   the last printed digit of each), else `InconsistentDistance`. The letters are `N` and `K`; any other,
   or none beside a value, is `InvalidUnit` with the field `Distance`. A negative distance is
   `OutOfRange(Distance)`. WNC has exactly six fields.
3. **Given** the VDR example `IIVDR,270.0,T,265.0,M,1.2,N`, **then** the set is 270.0 degrees true and
   265.0 degrees magnetic and the drift is 1.2 knots, 0.617 m/s. The letters are `T`, `M` and `N`
   (`InvalidUnit` with `Set` for the two directions and `Drift` for the speed otherwise); a negative
   drift is `OutOfRange(Drift)`. VDR has exactly six fields.
4. **Given** `GPWDC,1.2,N,MARK2` or the same as WDR, **then** the distance is 2222.4 m and the waypoint
   `MARK2`. There are three fields; a unit other than `N` is `InvalidUnit(Distance)`, and a negative
   distance is out of range. **Given** `GPWFM,A`, **then** route following is on; `V` is off, empty is
   absent, anything else is `InvalidIndicator(RouteFollowing)`. WFM has one field. As for any
   sentence the table does not know.
5. **Given** any of the three sentences with every field empty, **then** it decodes with every value
   absent.
6. **Given** the fuzz target and the never-panics tests, **then** they cover the three addresses.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **BWW is its own variant, not a `Bod`.** The two sentences carry the same four values; NMEA 4.00
   replaced one by the other. Alternative: decode BWW to `Sentence::Bod` so a consumer handles one
   type. Trade-off: one type is less code for consumers, but it hides which sentence a device sends,
   and a device that sends both (a transition) could not be told apart in a recording or a log. The
   type that the sentence's name selects is what every other group does. Recommendation: separate. Cost if
   wrong: a conversion function and one `match` arm.
2. **WNC with two distances must agree.** Both units are sent and each is rounded; a sentence whose two
   values differ by more than their rounding allows has one of them wrong, and nothing says which.
   Alternative: believe the nautical miles and ignore the kilometres. Trade-off: a mismatch is a sign
   of a sender fault, and the same rule is applied to VTG and MDA, so consumers get one behaviour;
   rejecting costs one sentence a sender whose rounding is sloppy. Recommendation: reject, as for
   VTG. Cost if wrong: a one-line change and a test.
3. **VDR drift in m/s, set as two angles.** The sentence gives the set both true and magnetic. Both are
   kept as sent; the engine does not convert one to the other (that needs a variation, which is the
   store's business). Recommendation: as written.
4. **WDC, WDR and WFM follow nmea_plus.** It is the one source with their fields (WDC and WDR:
   distance, unit, waypoint; WFM: one `A`/`V` flag), under the rule of SPEC-0033 that one established
   implementation is enough. WFM is another device's statement and reaches nothing. Cost if wrong: a
   real sender's sentence is rejected or misread, and the layout changes.
5. **No existing test changes.** The shared test lists (examples, field counts, probes, panics) gain
   entries; no assertion is edited.

## Design

No UI. Decoding only: `crates/ingest/src/nmea0183/parse.rs` gets three `SUPPORTED` entries, three
types (`Bww`, `Wnc`, `Vdr`), `ParseError::InconsistentDistance`, and reuses `fixed_bearing`,
`waypoint_id`, `reading`, `agreed`, `unit` and `non_negative`. The fuzz target's address list gains
the three addresses.

## Budgets

No budget in `goals/budgets.toml` applies. The mutation score of `ingest` (ADR-0025, at least 0.85)
and the line-coverage floor apply, as for every group.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `parse::tests::bww_example_and_units` | unit |
| 2 | `parse::tests::wnc_example_units_and_agreement` | unit |
| 3 | `parse::tests::vdr_example_and_units` | unit |
| 4 | `parse::tests::wdc_and_wdr_distance_to_waypoint`, `wfm_route_following` | unit |
| 5 | `parse::tests::a_sentence_with_every_field_empty_decodes` (extended) | unit |
| 6 | `parse::tests::parse_never_panics` (extended), `crates/ingest/fuzz` | property / fuzz |

## Out of scope

Each item links to a deferred issue; none is dropped.

- Encoding any of these sentences: #130.

## Sources

Public references only (ADR-0026); the standards were not consulted.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the layouts of BWW (bearing true, `T`,
  bearing magnetic, `M`, TO waypoint, FROM waypoint; "calculated at the FROM waypoint"; replaced BOD in
  NMEA 4.00), WNC (distance in nautical miles and `N`, in kilometres and `K`, TO waypoint, FROM
  waypoint) and VDR (direction true `T`, magnetic `M`, speed in knots `N`), and the statements about
  WDC, WDR and WFM above.
- **Resting on one source, not confirmed in a second:** all three layouts, and the examples, which I
  wrote from the layouts (the page gives none for these three). The unit of the drift is knots as the
  layout says; a sender that uses another is `InvalidUnit`.
- nmea_plus (github.com/ianfixes/nmea_plus, read for field positions only): WDC, WDR and WFM.
