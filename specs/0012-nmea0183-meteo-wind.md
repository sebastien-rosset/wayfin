# SPEC-0012: NMEA 0183 sentences, group 5: MDA, MTA, VWT

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the air pressure, the air and water temperature, the humidity, the dew
point and the wind from the weather stations and wind instruments that send them, and the true wind
relative to the bow, as typed values in SI units, so that later features (weather display, trend and
alarm on falling pressure, true-wind comparison) have the inputs.

## Coverage goal

Fifth increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group). MDA is the
composite weather sentence that many stations and chartplotters still send, MTA is the air
temperature next to MTW (SPEC-0009) and VWT is the true-wind sibling of VWR (SPEC-0009). XDR, the
generic transducer sentence, needs a data model of its own and is #115, not part of this group.
Later groups are listed in Out of scope.

## Scope

Extends `ingest::nmea0183::parse` with three table entries. Everything in SPEC-0005 and SPEC-0009
applies unchanged: framing (SPEC-0002), absent fields as `None` (criterion 4), number rules (9),
talker independence (11), field counts (12), panic-freedom (13), the table test (15) and the
unit-letter rule (18); SPEC-0009 criterion 12 (a quantity given in several units must agree within
the printed precision). A criterion below is only about what is new.

| Sentence | Gives |
| --- | --- |
| MDA | air pressure (two units), air and water temperature, relative humidity, dew point, wind direction (true and magnetic) and speed (two units) |
| MTA | air temperature |
| VWT | true wind angle relative to the bow, and speed in three units |

Output types are `geodesy::Angle`, pascal, kelvin, ratios and metres per second (ADR-0013). Exact
conversions: 1 bar is 100 000 Pa, 1 inch of mercury is 3386.389 Pa, 1 knot is 1852/3600 m/s, 0 °C is
273.15 K.

## Acceptance criteria

Examples are hand-built, not copied from another project's tests (ADR-0026).

**MDA**

1. **Given** `$WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M`,
   **then** the pressure is 101 320.8 Pa (the inches of mercury, which come first), the air
   temperature 294.65 K, the water temperature 291.35 K, the relative humidity 0.65, the dew point
   287.45 K, the wind direction 270.0° true and 265.0° magnetic, and the wind speed 6.173 m/s (the
   knots, which come first). An MDA has exactly 20 fields.
2. **Given** the pressure in inches of mercury and in bars, **then** an empty one is absent; one
   alone is used; both present must agree within what their printed precision allows, otherwise the
   sentence is `InconsistentPressure`; a pressure that is negative is `OutOfRange(Pressure)`.
3. **Given** the unit letters, **then** `I`, `B`, `C` (three times), `T`, `M`, `N`, `M` are required,
   in that order, by the unit-letter rule (an empty letter next to a value is `InvalidUnit` with the
   field of that value; an empty letter next to an empty value is fine).
4. **Given** the air temperature, the water temperature and the dew point, **then** each is read in
   °C and returned in kelvin; one below absolute zero is `OutOfRange(Temperature)`; empty is absent,
   never zero.
5. **Given** the relative humidity, **then** it is a percentage from 0 to 100, returned as a ratio
   from 0 to 1 (`OutOfRange(Humidity)` outside, `InvalidNumber(Humidity)` for a non-number); empty is
   absent. **Given** the absolute humidity (field 10), **then** it follows the same rule as the
   relative one, 0 to 100, and is returned as a ratio from 0 to 1 (Decisions). Outside that range
   the sentence is rejected, as for every other field of it: a percentage above 100 or below 0 says
   the sentence is corrupt or means something else by the field.
6. **Given** the wind direction and speed, **then** they follow MWD (SPEC-0009 criteria 6, 7 and 12):
   the directions are 0 to 360 (360 is 0), the speed in knots and in metres per second must agree,
   the first one present is used.

**MTA**

7. **Given** `$WIMTA,21.5,C`, **then** the temperature is 294.65 K. The unit must be `C`
   (`InvalidUnit(Temperature)`, also when it is empty next to a value); a temperature below absolute
   zero is `OutOfRange(Temperature)`; empty is absent. An MTA has exactly two fields.

**VWT**

8. **Given** `$IIVWT,75.0,R,1.0,N,0.51,M,1.85,K`, **then** the true wind comes from 75° to starboard of
   the bow (+75°) at 0.514 m/s. An angle with `L` is negative, `R` positive, 180 is +180 on both
   sides, the angle is 0 to 180 (`OutOfRange(WindAngle)`), any other letter is
   `InvalidHemisphere(WindAngle)`, as VWR (SPEC-0009 criterion 8).
9. **Given** the speeds in knots, metres per second and kilometres per hour, **then** the letters `N`,
   `M`, `K` are required and the three must agree within their printed precision
   (`InconsistentSpeed`), as VWR (SPEC-0009 criterion 9). A VWT has exactly eight fields.

**All**

10. **Given** the three sentences with any supported talker, **then** the result is the same apart
    from the talker; they never panic on any input; the table test and the corpus cover each, and the
    fuzz target (ADR-0023) has an address for each.
11. **Given** the existing tests, **then** they pass unchanged, except the fixtures that list the
    supported sentences, which are extended, and one change: `unsupported_and_proprietary_sentences`
    used an MDA as its example of a standard sentence that is not in the table. MDA is supported
    now, so the example is an XDR (`IIXDR,garbage,,,`), which stays unsupported until #115. It
    checks what it checked before; no test is weakened.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Public type shapes.** `Mda`, `Mta` and `Vwt` are three new public structs of `Option` values;
   VWT is its own type, not a flag on `Vwr`, and MTA its own type, not a flag on `Mtw`. New `Field`
   variants `Pressure` and `Humidity`, and a new `ParseError::InconsistentPressure`. Alternatives:
   `Vwr` with a "true" flag and `Mtw` with a "medium" field; one `Inconsistent(Field)` error for
   speed and pressure. Trade-off: a consumer must never mix apparent and true wind, or air and water
   temperature, and two types make the mix a compile error; the flag saves two structs and two
   `Sentence` variants. A single `Inconsistent(Field)` is tidier but changes the meaning of the
   existing `InconsistentSpeed`, a breaking change for anyone matching on it. Recommendation: separate
   types and one more error variant now; the unification belongs in the PR that makes `Field` and
   `ParseError` `#[non_exhaustive]`. If wrong: a rename or a merge of types, with every consumer
   (today only the tests; the store of #69 later).
2. **Units inside the types:** pascal, kelvin, a humidity ratio from 0 to 1, as ADR-0013 says (SI
   inside, conversion in heads). Alternative: hectopascal and percent as sent. Trade-off: a head
   shows hPa or inHg or mmHg depending on the user; one internal unit means one conversion per
   display, and a mistake there is visible, while a mix inside would be silent. Recommendation: SI.
   If wrong: the same cost as Decision 1.
3. **MTA and VWT are supported although their layouts have thin sources.** NMEA lists both as "not
   recommended for new designs"; the field layouts here rest on one source each (Sources), and ADR-0026
   does not list those references (the same cross-check as SPEC-0010 Decision 7). Alternative: defer
   them until a manufacturer manual or a log of the project's own confirms the layout. Trade-off: few
   instruments send them today, which argues for waiting; but the goal of #80 is broad coverage, the
   decoders are small, and the decoders are strict (exact field counts, required unit letters), so a
   sender with another layout is rejected, not misread. Recommendation: support them, strict. If
   wrong: remove two table entries; and a sentence that decoded in the meantime was a wrong value
   shown, which strictness makes unlikely.
4. **MDA's absolute humidity is the percentage the sender gives, as a ratio.** Airmar's weather
   station manuals, gpsd, go-nmea and pynmea2 all name it "absolute humidity, percent" (#116). A
   percentage is not the usual unit of an absolute humidity (mass per volume, as in XDR), and no
   source says what it is a percentage of, so the value is carried as sent and fills no store path.
   Alternative: read it as g/m3; no source does. Cost if wrong: the factor of one field changes.
5. **Numbers I chose, and why.**
   - **Relative humidity is 0 to 100 percent.** It is a percentage; over 100 is corrupt, though a
     sensor can read 100.5 when saturated. Alternative: allow up to 105 and clamp. Rejecting keeps the
     rule the same as every other range; clamping would hide a sensor fault.
   - **Pressure and temperature below zero are rejected** (negative pressure; below absolute zero).
     No upper bound: a barometric pressure of 2 bar decodes, because judging whether a value is
     plausible is the store's job (#69), which marks it suspect rather than losing it.
   - **1 inch of mercury is 3386.389 Pa.** The standard conversion at 0 °C; the 0.001 Pa spread
     between the usual variants (3386.38, 3386.39) is far below the printed precision of 0.01 inHg
     (34 Pa).
   - **The two pressures agree when they differ by no more than their printed precision allows**
     (half a step of each: 17 Pa for 0.01 inHg, 50 Pa for 0.001 bar, 67 Pa together), the same rule
     as speeds (SPEC-0009 criterion 12). Alternative: a fixed 1 hPa. A fixed number is easy to
     explain but wrong for a sender that prints more digits.
   - Recommendation: as chosen. If wrong: each is a named constant and a test.
6. **MDA keeps SPEC-0002's limit of 80 characters.** A fully populated MDA is longer: the example of
   criterion 1 had to be shortened to fit (`65` for `65.0`, `270` for `270.0`), and real weather
   stations that print every digit send sentences over the limit. Alternative: raise the limit for
   everything, or make it a setting of the connection. Trade-off: a strict limit drops real data
   silently (the user sees "no wind", not "too long"), but a larger one changes what "valid" means
   for every sentence and is not this spec's to decide. Recommendation: keep the limit here, and
   decide it in #119 with lengths from real logs. If wrong: some real MDA sentences are rejected
   until #119 is done; the decoder itself needs no change.

## Sources

Public references only (ADR-0026). Excerpts from web search results and one fetched page, not whole
documents; the standards were not consulted. Nothing was copied from any project's code or tests.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the layout of MDA (20 fields, the units
  `I`, `B`, `C`, `C`, `C`, `T`, `M`, `N`, `M`, the pressure in two units, humidity in percent, wind in
  two units); the page says MDA is obsolete as of 2009 and lists MTA and VWT only among the obsolete
  sentences, without a layout. MTW's layout (SPEC-0009) is the model for MTA.
- "Absolute humidity, percent" (#116): Airmar's PB200 weather station manual
  (manualsdir.com/manuals/793852/airmar-pb200.html?page=95), gpsd, go-nmea (`mda.go`) and pynmea2.
- Garmin owner's manuals (NMEA 0183 information pages): MDA is received by chartplotters, which is
  why it is still in the field.
- **Resting on one source, not confirmed in a second:**
  - the MTA layout (one temperature in °C, a unit letter): the documentation of the `nmea_plus`
    library, which names the temperature field and the sentence "air temperature" and recommends XDR
    instead;
  - the VWT layout (angle, `L`/`R`, speed in `N`, `M`, `K`): field-name comments of one open-source
    file (go-nmea's `vwt.go`, seen in search results), which cite NMEA's list of sentences not
    recommended for new designs. The layout is the same as VWR's, which has two sources (SPEC-0009).
    Its sample sentence uses a `x` in the side field, so a real sender may differ;
  - the 0 to 100 humidity range: a choice (Decision 5), not a source.
  Only documentation and field-name comments were read, not code for its logic. If a receiver
  disagrees, the criterion changes before the code.

## Design

No UI. Results are checked as data. MTA shares MTW's temperature decoder, and VWT shares VWR's
angle and speed decoder; only the output type differs. The speed-agreement helper is generalised to
take the error to return, so pressure and speed use one rule.

## Budgets

`testing.mutation_score_min.ingest` (0.85) and the line-coverage floor of `ingest` apply, with the
mutation-on-diff job of ADR-0025. No performance budget.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is the existing one with three
addresses added. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `mda_example` | unit |
| 2 | `mda_pressure_units` | unit |
| 3 | `mda_unit_letters` | unit |
| 4 | `mda_temperatures` | unit |
| 5 | `mda_humidity` | unit |
| 6 | `mda_wind` | unit |
| 7 | `mta_example_and_rules`, `field_count_and_extensions` (existing, extended) | unit |
| 8 | `vwt_example`, `vwt_angle_sides` | unit |
| 9 | `vwt_speed_units` | unit |
| 10 | `every_supported_sentence_has_examples`, `talker_independent`, `never_panics_on_*` (extended), `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | unit / property / fuzz |
| 11 | every existing test, unchanged except `unsupported_and_proprietary_sentences` (example sentence) | unit |

## Out of scope

Each is a deferred item of #80, one spec per group; none is dropped.

- XDR (#115), the 80-character limit (#119).
- GSV (#72), the navigation sentences (APB, BOD, BWC, BWR, RMB, RTE, WPL, XTE, WCV, ZTG, AAM), TXT,
  ALR, ACK, DSC, DSE, AIS (#73) and the vendor sentences: later groups of #80.
- What the store does with these values: #69 and later specs.
