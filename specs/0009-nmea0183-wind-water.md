# SPEC-0009: NMEA 0183 sentences, group 2: MWV, MWD, VWR, MTW, VHW

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the wind, the water temperature and the speed and heading through
the water from the instruments that send them, as typed values in SI units with their reference and
validity kept, so that later features (true wind, current, routing) have the inputs.

## Coverage goal

Third increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group). The group
is the instrument sentences with a clear public layout: wind relative to the boat (MWV, VWR), wind
from a true or magnetic direction (MWD), water temperature (MTW) and speed through the water with
heading (VHW). The rest of the instrument sentences (MDA, MTA, VWT, XDR, VLW, DBK, DBS, ROT, RSA,
RPM, OSD) are later groups of #80; none is dropped (see Out of scope).

## Scope

Extends `ingest::nmea0183::parse` (SPEC-0005, SPEC-0007) with five table entries. Everything in
SPEC-0005 applies unchanged: framing (SPEC-0002), absent fields as `None` (criterion 4), number rules
(9), talker independence (11), field counts (12), panic-freedom (13), the table test (15), the
unit-letter rule (18). A criterion below is only about what is new.

| Sentence | Gives |
| --- | --- |
| MWV | wind angle and speed, relative to the bow or theoretical (true wind angle), status |
| MWD | wind direction (true, magnetic) and speed, from north |
| VWR | relative wind angle (left or right of the bow) and speed |
| MTW | water temperature |
| VHW | heading (true, magnetic) and speed through the water |

Wind angles and directions are the direction the wind comes **from**, as the standard defines them.
Output types are `geodesy::Angle`, metres per second (ADR-0013) and kelvin for temperature
(ADR-0013: SI inside). The conversions are exact: 1 kn is 1852/3600 m/s, 1 km/h is 1/3.6 m/s, one
statute mile is 1609.344 m, and 0 °C is 273.15 K.

## Acceptance criteria

Examples are hand-built, not copied from another project's tests (ADR-0026).

**MWV**

1. **Given** `$WIMWV,045.0,R,12.5,N,A`, **then** it is valid with angle 45° clockwise from the
   bow, reference `Relative` and speed 12.5 kn (6.4306 m/s).
2. **Given** an MWV whose status is anything but `A` (`V`, empty, lower-case or unknown), **then**
   it is void and nothing else is read, whatever the fields hold (SPEC-0005 criterion 16).
3. **Given** the reference `R` or `T`, **then** it is kept as `Relative` or `Theoretical` (the wind
   calculated as if the boat were stationary: a true wind angle, still relative to the bow); empty is
   absent; any other letter is `InvalidIndicator(Reference)`.
4. **Given** the speed unit `K` (km/h), `M` (m/s), `N` (kn) or `S` (statute miles per hour), **then**
   the speed is converted to m/s; a speed with an empty unit letter, and any unit letter that is not one of the four (even next to an
   empty speed), is `InvalidUnit(WindSpeed)`; an empty unit next to an empty speed is fine.
5. **Given** an angle from 0 to 360 inclusive (360 is 0, as in SPEC-0005 criterion 7) and a speed that
   is not negative, **then** they are decoded; a value outside is `OutOfRange`; an empty value is
   absent, never zero. An MWV has exactly five fields.

**MWD**

6. **Given** `$IIMWD,270.0,T,262.5,M,12.5,N,6.4,M`, **then** the true direction is 270°, the
   magnetic direction 262.5° and the speed 6.43 m/s (taken from the knots field).
7. **Given** an MWD, **then** each of the four values is read on its own: an empty true direction
   next to a magnetic one gives `None` for one and a value for the other; a wrong letter (`T`, `M`,
   `N`, `M` in turn) is `InvalidUnit`; directions are 0 to 360 (360 is 0), speeds not negative; the
   speed is the knots field when present, else the m/s field; two speeds that disagree are
   `InconsistentSpeed` (criterion 12). An MWD has exactly eight fields.

**VWR**

8. **Given** `$IIVWR,075.0,R,12.5,N,6.4,M,23.2,K`, **then** the angle is 75° to starboard and the
   speed 6.43 m/s. The angle is signed, starboard positive and port negative, so `L` gives
   -75°; 180 on either side is +180°; 0 on either side is positive zero. The magnitude is 0 to 180;
   more is `OutOfRange`; a value needs its `L` or `R` (`InvalidHemisphere(WindAngle)`); an empty
   value is absent whatever the letter says.
9. **Given** the three speeds with units `N`, `M`, `K`, **then** the same rules as criterion 7 apply
   (a wrong letter is `InvalidUnit`, knots first, then m/s, then km/h, disagreement is
   `InconsistentSpeed`). A VWR with all eight fields empty decodes with every value absent. A VWR has
   exactly eight fields.

**MTW**

10. **Given** `$IIMTW,18.5,C`, **then** the temperature is 291.65 K. The unit must be `C`
    (`InvalidUnit(Temperature)`, also when it is empty next to a value); a temperature below -273.15 °C
    is `OutOfRange`; empty is absent. An MTW has exactly two fields.

**VHW**

11. **Given** `$IIVHW,054.7,T,034.4,M,05.5,N,10.2,K`, **then** the true heading is 54.7°, the magnetic
    heading 34.4° and the speed through the water 2.83 m/s. Headings are 0 to 360 (360 is 0), each
    with its letter `T` or `M`; speeds as criterion 9 with units `N` and `K`; absent fields stay
    absent. A VHW has exactly eight fields.

**All**

12. **Given** two speeds in one sentence (MWD, VWR, VHW), **then** they agree when the ranges implied
    by their printed precision overlap: a field printed with *d* digits after the point is rounded to
    10^-*d*, so it stands for its value plus or minus half of that. `1.85` km/h and `1.0` kn agree;
    `1.0` kn and `0.4` m/s do not. This differs from the fixed 0.1 kn of VTG (SPEC-0005 criterion 6),
    which is left as it is (Decisions).
13. **Given** the five sentences with any supported talker, **then** the result is the same apart from
    the talker; they never panic on any input; the table test (SPEC-0005 criterion 15) and the
    corpus cover each, and the fuzz target (ADR-0023) has an address for each.
14. **Given** the existing tests, **then** they pass unchanged; the fixtures that list the supported
    sentences are extended, and no test is weakened.

## Decisions

1. **A cross-check of redundant speeds that follows the precision printed, not a fixed number.**
   MWD, VWR and VHW send the same speed in two or three units. Alternatives: no check (take the first
   unit present); the fixed 0.1 kn of VTG. Trade-off: instruments round differently. Airmar's manual
   says VWR km/h is "to the nearest km/h", which is up to 0.27 kn off the knots value, and MWD m/s to
   0.1 is up to 0.097 kn, so a fixed 0.1 kn rejects real sentences while no check passes a corrupted
   field. Comparing intervals loses neither. Cost: about twenty lines and a test for the helper.
   Recommendation: the precision rule. If wrong: a sentence is rejected that should pass; one
   function to change. VTG keeps its 0.1 kn for now: changing it would alter SPEC-0005 and is not
   needed for any sentence seen.
2. **`T` in MWV is `Theoretical`, not "true".** The Airmar and Vaisala manuals say theoretical (the
   wind calculated as if the boat stood still) and gpsd says true; both mean a true wind angle
   measured from the bow. The name follows the manuals so that nobody reads it as an angle from north.
3. **MWV `S` (statute miles per hour) is accepted.** Airmar lists it. It costs one constant.
4. **VWR is decoded although the standards body no longer recommends it for new designs** (MWV is
   recommended). Real instruments still send it, and #80 asks for broad coverage.

## Sources

Public references only (ADR-0026). Excerpts from web search results and one fetched page, not whole
documents; the standards were not consulted.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the field layouts of MWV, MWD, VWR (listed
  there as obsolete), MTW and VHW, and the letters `A`/`V`, `R`/`T`, `T`/`M`, `L`/`R`, `N`, `M`, `K`,
  `C`. The page's list of MWV speed units was cut off in the copy read.
- Airmar PB200 and LB150 WeatherStation manuals (manualsdir.com excerpts): MWV reference `R` relative
  (apparent wind), `T` theoretical; units `K`, `M`, `N`, `S`; status `A`/`V`; blank fields when
  invalid; VWR with angle 0 to 180 and `L`/`R`, three speeds `N`, `M`, `K` with the km/h one to the
  nearest km/h.
- Vaisala WAC155, WMT700 and WS425 manuals: MWV layout, units `K`, `M`, `N`, status; with `V` the
  speed and direction fields are left empty.
- Furuno DS-60 and FCR-2807 manuals: MWV layout; "data is used in case of A, not used in case of V".
- Open-source parsers read for field order and letters only, not copied: go-nmea (MWV, MWD, VWR) and
  pynmea2's documentation (VWR field names).
- **Not confirmed in a second source:** the MTW and VHW layouts (gpsd only), and the range of the
  VHW headings (taken as 0 to 360 like the other headings). Both are in Decisions of the
  implementation pull request if a receiver disagrees.

## Design

No UI. Results are checked as data.

## Budgets

`testing.mutation_score_min.ingest` (0.85) and the line-coverage floor of `ingest` apply, with the
mutation-on-diff job of ADR-0025. No performance budget.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is the existing one with five
addresses added. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `mwv_example` | unit |
| 2 | `mwv_void_when_status_is_not_a` | unit |
| 3 | `mwv_reference` | unit |
| 4 | `mwv_speed_units` | unit |
| 5 | `mwv_ranges_and_absent_fields`, `field_count_and_extensions` (existing, extended) | unit |
| 6 | `mwd_example` | unit |
| 7 | `mwd_values_are_independent`, `mwd_units_and_ranges`, `field_count_and_extensions` | unit |
| 8 | `vwr_example_and_signed_angle`, `vwr_angle_rules` | unit |
| 9 | `vwr_speeds`, `vwr_all_empty`, `field_count_and_extensions` | unit |
| 10 | `mtw_example`, `mtw_rules`, `field_count_and_extensions` | unit |
| 11 | `vhw_example`, `vhw_rules`, `field_count_and_extensions` | unit |
| 12 | `redundant_speeds_agree_within_their_precision` | unit |
| 13 | `every_supported_sentence_has_examples`, `talker_independent`, `never_panics_on_*` (extended), `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | unit / property / fuzz |
| 14 | every existing test, unchanged | unit |

## Out of scope

Each is a deferred item of #80, one spec per group; none is dropped.

- MDA, MTA, VWT, XDR (instrument sentences with long or open-ended layouts), VLW, DBK, DBS, ROT, RSA,
  RPM, OSD, GSA, GST: later groups of #80.
- What the store does with wind and water data, and true-wind computation: #69 and later specs.
