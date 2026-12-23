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
   The decoder also says that the rudder is invalid, not merely absent: a status other than `A` with a status
   or an angle present (`,V` and `-5.0,` are invalid; two empty fields are no sensor) (#202).

5. **Given** `$ERRPM,S,1,740.0,50.0,A`, **then** the source is `Shaft`, the number 1, the speed
   12.333 Hz (740 revolutions per minute) and the pitch 0.5 of the maximum (a negative pitch is astern).
6. **Given** an RPM whose status is anything but `A`, **then** it is void and nothing else is read, except
   which engine or shaft it is about, if its source and number can be read (SPEC-0068). The source is `S` (shaft) or `E` (engine), kept as typed, empty is absent, any other letter is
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
    supported sentences, which are extended (the sample lists, the field-count table, the corpus and
    its absent-field checks, the proptest addresses and the table-size floor); no test is weakened.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Public type shapes.** ROT and RPM are `Validity<RotData>` and `Validity<RpmData>` (a status that
   is not `A` voids the sentence, as MWV does). RSA is two `Option<Angle>` (starboard, port), VLW four
   `Option<f64>`, and DBK and DBS are their own types like DBT. `RpmSource` is a new public enum
   (`Shaft`, `Engine`) and the engine or shaft number is `Option<u8>`. Alternative for RSA: a
   `Validity` per rudder, so a reader could tell a bad status from an absent field. Trade-off: RSA has
   no sentence-level status, only one per sensor; "no value" covers an empty field, a bad status and a
   boat with one rudder, and no caller needs the difference today (nothing is shown as live either
   way). A wrapper per rudder is more types for no current reader. Alternative for DBK and DBS: reuse
   `Dbt`. Trade-off: a DBK is not a DBT, and a consumer that matches on the type must be able to tell
   them apart. Recommendation: as above. If wrong: a public type changes, with every consumer of the
   decoder (today only the tests; once the store of #69 consumes them, each mapping).
2. **Units inside the types.** Rate of turn in rad/s, rudder angle as an `Angle` (rad), engine speed in
   hertz, pitch as a ratio of the maximum from -1 to 1, distances in metres. Alternative: the units as
   sent (degrees per minute, percent, revolutions per minute, nautical miles). Trade-off: ADR-0013
   says SI inside and conversion only in heads; the sent units would make every consumer convert, and
   a mistake in one of them is a silent error. Recommendation: SI. If wrong: the same public types as
   Decision 1.
3. **A rudder's status voids that rudder only**, not the whole RSA: the sentence carries two
   independent sensors, each with its own status. Alternative: void the sentence if either is bad.
   Trade-off: a twin-rudder boat with one failed sensor would lose the good one too. Recommendation:
   per rudder. If wrong: one function.
4. **New public `Field` variants:** `RateOfTurn`, `RudderAngle`, `Source`, `Number`, `Revolutions`,
   `Pitch`, `Distance`. Alternative: reuse existing names (`Speed` for the engine speed, for
   example). Trade-off: an error that names the field tells a user which value of which sentence was
   wrong; `Speed` for engine revolutions would mislead. Recommendation: specific names. If wrong: a
   rename of an enum variant. Making `Field` and `ParseError` `#[non_exhaustive]` would limit that
   cost; it is a separate change.
5. **Numbers I chose, and why.**
   - **Rudder angle at most 180 degrees either way.** No source gives a range; a rudder cannot turn
     further, and an azimuth thruster reporting through RSA is still inside it. Alternative: 90 degrees
     (the usual mechanical limit of a rudder): it would drop the sentences of azimuth drives and of
     any sensor that reports a full circle. Alternative: no limit: a corrupt field would decode.
   - **Engine or shaft number 0 to 255.** No source gives a range; a boat has a handful and 255 is
     the largest that fits a byte. Alternative: 0 to 9: it would drop a ship with more than ten
     shafts or a bank of generators, which nobody here needs, at the price of a real constraint nobody
     has confirmed.
   - **Pitch within 100 percent either way**: it is a percentage of the maximum, so more is corrupt.
   - **Rate of turn at most 9999.9 degrees per minute either way.** One manufacturer's manual gives
     this range. Alternative: no limit, or the physical limit of a ship (a few hundred degrees per
     minute): the manual's figure is the only one with a source.
   - **No upper bound on a distance or an engine speed.** Furuno lists 0 to 999999.999 nautical
     miles for a VLW, but a counter that rolls over or a larger one is not a corrupt field, and
     plausibility is judged by the store (#69), which marks a value suspect instead of losing it.
     Alternative: enforce Furuno's range. It would drop a real log on a vessel that has sailed more.
   - Recommendation: as chosen. If wrong: each is a named constant and a test; one line to move. As
     the code grows, the limits stay in named constants so one change moves them.
6. **VLW accepts four or eight fields and nothing between.** The standard grew from four to eight
   fields (NMEA 3); five to seven is a truncated sentence. The table entry says `min_fields: 4,
   max_fields: 8` and the decoder rejects the three in between; the entry carries a comment, and the
   test `vlw_field_count` pins the rule. Alternative: accept 4 to 8, or give the table a way to say
   "4 or 8". Trade-off: the second keeps the table honest for a generic consumer at the price of one
   more field on every entry. Recommendation: the decoder rule and the comment, until a second
   sentence needs the same. If wrong: add the field to the table, one change.
7. **Other projects' documentation as a cross-check.** ADR-0026 lists the references the project may
   use (gpsd's page, manufacturer manuals, Signal K's parser and owned logs). I also looked at the
   published documentation of go-nmea, nmea-kit and nmea_plus, and at the field-name comments of
   their source files that appeared in search results, for field order and letters only; nothing was
   copied and no code was read for its logic. Alternative: drop them from the Sources and rely on
   gpsd and the manuals. Trade-off: the layouts of RSA and RPM then rest on gpsd alone. Recommendation:
   keep them as a cross-check, marked where a claim rests on them. If wrong: remove the lines and the
   claims marked as resting on them lose their second source.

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
- Other open-source parsers, documentation and field-name comments only (Decision 7): go-nmea (ROT,
  RPM, VLW), nmea-kit (ROT), nmea_plus (RSA) and the eye4software HydroMagic documentation (DBK, DBS
  examples).
- **Resting on one source, not confirmed in a second:**
  - the whole RPM layout (field order, status position, revolutions per minute, pitch in percent, the
    sign of pitch): gpsd and go-nmea, and the `S`/`E` letters on the same two;
  - the RSA layout and its sign convention: gpsd and nmea_plus's field names;
  - the 9999.9 limit of ROT: one manufacturer (Furuno);
  - the rudder, engine number and pitch limits: choices (Decision 5), not sources.
  If a receiver disagrees, the criterion changes before the code.

## Design

No UI. Results are checked as data. DBK and DBS share one depth decoder with DBT (metres, else feet,
else fathoms); DBT's behaviour is unchanged and its tests pass as they are.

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
| 4 | `rsa_says_which_rudder_is_invalid` | unit |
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
