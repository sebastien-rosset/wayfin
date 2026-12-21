# SPEC-0010: NMEA 0183 sentences, group 3: ROT, RSA, RPM, VLW, DBK, DBS

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want the rate of turn, the rudder angle, the engine or shaft speed, the
distance through the water and the depth below the keel or the surface from the instruments that
send them, as typed values in SI units with their validity kept, so that later features (dead
reckoning, autopilot display, trip log, depth alarms) have the inputs.

## Coverage goal

Fourth increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group). The group
is the vessel-motion and propulsion sentences (ROT, RSA, RPM), the distance log (VLW) and the two
depth sentences that complete the family of DBT (SPEC-0005): DBK and DBS. Later groups of #80 are
listed in Out of scope.

## Scope

Extends `ingest::nmea0183::parse` with six table entries. Everything in SPEC-0005 and SPEC-0009
applies unchanged: framing (SPEC-0002), absent fields as `None` (criterion 4), number rules (9),
talker independence (11), field counts (12), panic-freedom (13), the table test (15), the status
rule (16: data is used only when the sender says it is valid) and the unit-letter rule (18). A
criterion below is only about what is new.

| Sentence | Gives |
| --- | --- |
| ROT | rate of turn, status |
| RSA | rudder angle of the starboard (or only) rudder and of the port rudder, each with a status |
| RPM | engine or shaft speed and propeller pitch, status |
| VLW | distance through the water and over the ground, total and since reset |
| DBK | depth below the keel |
| DBS | depth below the surface |

Output types are `geodesy::Angle`, radians per second, hertz, metres and ratios (ADR-0013). A turn to
starboard, and a rudder angle to starboard, are positive. Exact conversions: 1 nautical mile is
1852 m, 1 foot is 0.3048 m, 1 fathom is 1.8288 m, 1 degree per minute is π/10800 rad/s.

## Acceptance criteria

Examples are hand-built, not copied from another project's tests (ADR-0026).

**ROT**

1. **Given** `$HEROT,-11.2,A`, **then** it is valid with a rate of turn of 11.2° per minute to port,
   that is -0.0032579 rad/s (negative is the bow turning to port, as the sentence says).
2. **Given** a ROT whose status is anything but `A`, **then** it is void and the rate is not read.
   A rate of more than 9999.9 in either direction is `OutOfRange(RateOfTurn)`; a non-number is
   `InvalidNumber(RateOfTurn)`; an empty rate is absent. A ROT has exactly two fields.

**RSA**

3. **Given** `$ERRSA,-5.0,A,3.5,A`, **then** the starboard (or only) rudder is 5.0° to port, that is
   -0.0873 rad, and the port rudder 3.5° to starboard. A rudder angle is negative to port.
4. **Given** each rudder's status, **then** it applies to that rudder only: a status other than `A`
   gives no angle for that rudder (not zero) and the other rudder is read as usual, whatever the
   value of the angle with the bad status; an empty angle is absent. An angle of more than 180° either
   way is `OutOfRange(RudderAngle)`, a non-number `InvalidNumber(RudderAngle)`. An RSA has exactly
   four fields; a boat with one rudder sends the port fields empty.

**RPM**

5. **Given** `$ERRPM,S,1,740.0,50.0,A`, **then** the source is `Shaft`, the number 1, the speed
   12.333 Hz (740 revolutions per minute) and the pitch 0.5 of the maximum (a negative pitch is astern).
6. **Given** an RPM whose status is anything but `A`, **then** it is void and nothing else is read.
   The source is `S` (shaft) or `E` (engine), kept as typed, empty is absent, any other letter is
   `InvalidIndicator(Source)`. The number is a whole number from 0 to 255 (`OutOfRange(Number)` above,
   `InvalidNumber(Number)` for a sign or a letter); the speed is not negative (`OutOfRange(Revolutions)`); the pitch is from -100
   to 100 percent (`OutOfRange(Pitch)` outside); empty values are absent. An RPM has exactly five
   fields.

**VLW**

7. **Given** `$VWVLW,123.4,N,5.6,N`, **then** the total distance through the water is 228 537 m
   (123.4 nautical miles) and the distance since reset 10 371 m.
8. **Given** the eight-field sentence of NMEA 3 and later, **then** the total and since-reset
   distances over the ground are decoded in the same way. A VLW has four or eight fields; five, six
   and seven are rejected as a field count.
9. **Given** a distance, **then** its unit letter must be `N`, even when the value is empty and the
   letter is another one (`InvalidUnit(Distance)`); a distance is not negative; empty is absent.

**DBK and DBS**

10. **Given** a DBK or a DBS with depth in feet, metres and fathoms, **then** it is decoded exactly as
    a DBT is (SPEC-0005 criterion 8): the metres field wins, else feet, else fathoms, with the same
    unit and range rules. Each has exactly six fields.

**All**

11. **Given** the six sentences with any supported talker, **then** the result is the same apart from
    the talker; they never panic on any input; the table test and the corpus cover each, and the
    fuzz target (ADR-0023) has an address for each.
12. **Given** the existing tests, **then** they pass unchanged, except the fixtures that list the
    supported sentences, which are extended; no test is weakened.

## Decisions

1. **Numbers I chose, and why.** (a) A rudder angle is at most 180° either way: no source gives a
   range; a rudder cannot turn further, and an azimuth thruster that reports through RSA is still
   inside it. A larger value is a corrupt field. Rejecting too small a limit would drop real
   sentences, so the limit is the widest that still means something. (b) An engine or shaft number is
   0 to 255: no source gives a range and a boat has a handful; 255 is the largest that fits a byte.
   (c) Pitch is -100 to 100 percent: it is a percentage of the maximum. (d) The rate of turn is at most
   9999.9 per minute, the range one manufacturer's manual gives. As the code grows, the limits stay in
   named constants so one change moves them.
2. **A rudder's status voids that rudder only**, not the whole RSA: the sentence carries two
   independent sensors, each with its own status. Alternative: void the sentence if either is bad.
   Trade-off: a twin-rudder boat with one failed sensor would lose the good one too. Recommendation:
   per rudder. If wrong: one function.
3. **The RSA result carries `Option<Angle>` per rudder, not a validity wrapper.** "No value" covers an
   empty field, a bad status and a missing second rudder; callers cannot tell them apart, and none
   needs to (nothing is shown as live). Alternative: a `Validity` per rudder. Recommendation: the
   simple form until a consumer needs the difference.
4. **VLW accepts four or eight fields and nothing between.** The standard grew from four to eight
   fields (NMEA 3); five to seven is a truncated sentence. Alternative: accept 4 to 8. Recommendation:
   reject.
5. **Pitch is a ratio, engine speed is in hertz.** Alternatives: percent and revolutions per minute as
   sent. ADR-0013 says SI inside; a ratio and hertz are the SI forms. Heads convert for display.

## Sources

Public references only (ADR-0026). Excerpts from web search results and one fetched page, not whole
documents; the standards were not consulted.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the layouts of ROT, RSA, RPM, VLW, DBK and
  DBS; the sign of the rate of turn, rudder angle and pitch; status letters `A`/`V`; the RPM source
  letters `S`/`E`; DBK and DBS listed as obsolete.
- Furuno manuals (SC-50, SC-130, GS-100, DS-60, FA-150 excerpts): ROT, `x.x,A`, rate in degrees per
  minute, "-" for the bow turning to port, range -9999.9 to 9999.9, status `A`/`V`; VLW in four and in
  eight fields, with the range 0 to 999999.999 nautical miles.
- Trimble and Oceansat manuals: ROT layout and status.
- Simrad ES80 and TV80 manuals: VLW water distances, total and since reset, and the eight-field form
  with ground distances.
- Open-source parsers read for field order and letters only, not copied: go-nmea (ROT, RPM, VLW),
  nmea-kit (ROT), nmea_plus (RSA) and the eye4software HydroMagic documentation (DBK, DBS examples).
- **Not confirmed in a second source:** the RSA layout (gpsd and nmea_plus field names only) and the
  RPM source letters (gpsd and go-nmea). If a receiver disagrees, the criterion changes before the code.

## Design

No UI. Results are checked as data.

## Budgets

`testing.mutation_score_min.ingest` (0.85) and the line-coverage floor of `ingest` apply, with the
mutation-on-diff job of ADR-0025. No performance budget.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is the existing one with six
addresses added. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `rot_example` | unit |
| 2 | `rot_void_and_ranges`, `field_count_and_extensions` (existing, extended) | unit |
| 3 | `rsa_example` | unit |
| 4 | `rsa_each_rudder_has_its_own_status`, `rsa_ranges` | unit |
| 5 | `rpm_example` | unit |
| 6 | `rpm_void_and_rules` | unit |
| 7 | `vlw_example` | unit |
| 8 | `vlw_ground_distances`, `vlw_field_count` | unit |
| 9 | `vlw_unit_and_range` | unit |
| 10 | `dbk_and_dbs_decode_like_dbt` | unit |
| 11 | `every_supported_sentence_has_examples`, `talker_independent`, `never_panics_on_*` (extended), `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | unit / property / fuzz |
| 12 | every existing test, unchanged | unit |

## Out of scope

Each is a deferred item of #80, one spec per group; none is dropped.

- GSA, GST, GSV, OSD, MDA, MTA, VWT, XDR, the navigation sentences (APB, BOD, BWC, BWR, RMB, RTE,
  WPL, XTE, WCV, ZTG, AAM), TXT, ALR, ACK, DSC, DSE, AIS and the vendor sentences: later groups of #80.
- What the store does with these values: #69 and later specs.
