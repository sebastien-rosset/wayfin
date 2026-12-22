# SPEC-0033: XDR groups as SI measurements, for the letters that two sources agree on

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0026

## User story

As the navigation state, I want an XDR group whose type and unit are known (a water temperature in
degrees Celsius, a barometer in bars, a roll in degrees) to arrive as a measurement in SI units, so that
the store and the heads never see a Fahrenheit value labelled as kelvin; and I want every group whose
meaning is not settled to stay as the sender wrote it, so that no wrong number is shown as a measurement.

## Coverage goal

SPEC-0017 decodes every XDR group as sent and says what none of them means (#144). This spec says what the
groups mean whose type letter and unit letter are each given by at least two independent public sources: 7
(type, unit) pairs of four quantities (temperature, angle, pressure, relative humidity). The other type
letters, units and names are listed under "Out of scope" with an issue, and stay raw. It closes #144; the rest is #177.

## Scope

New module `ingest::nmea0183::transducer` (pure; no I/O):

| Item | Gives |
| --- | --- |
| `Quantity` | `Temperature` (kelvin), `Angle` (radians), `Pressure` (pascal), `RelativeHumidity` (ratio, 0 to 1) |
| `Role` | `Roll`, `Pitch`: what an angle is, when its name says |
| `Measurement` | `quantity`, `value` (SI), `role: Option<Role>` |
| `ROWS` | the table, as data: type letter, unit letter, quantity, scale, offset |
| `Transducer::measurement()` | the measurement of a group, or `None` |

`Transducer` and `Xdr` do not change; the raw group is always still there (SPEC-0017).

## The table

SI value = value x scale + offset.

| Type | Unit | Quantity | Scale | Offset |
| --- | --- | --- | --- | --- |
| `C` temperature | `C` Celsius | temperature, K | 1 | 273.15 |
| `C` | `F` Fahrenheit | temperature, K | 5/9 | 273.15 - 160/9 |
| `C` | `K` kelvin | temperature, K | 1 | 0 |
| `A` angular displacement | `D` degrees | angle, rad | pi/180 | 0 |
| `P` pressure | `B` bars | pressure, Pa | 100000 | 0 |
| `P` | `P` pascal | pressure, Pa | 1 | 0 |
| `H` humidity | `P` percent | relative humidity, ratio | 0.01 | 0 |

A group is a measurement only when its type letter and its unit letter are exactly one upper-case letter
each, are in the same row, and its value is present and passes the range check (criterion 5). The unit letter
is read with the type letter: `P` is pascal for a pressure and percent for a humidity.

Roles: type `A` and the name exactly `ROLL` gives `Roll`; exactly `PTCH` or `PITCH` gives `Pitch`.

## Acceptance criteria

1. **Given** the table, **then** it has the 7 rows above, no (type, unit) pair twice, every scale is
   positive, and every pair uses upper-case ASCII letters.
2. **Given** each row with a value, **then** the measurement has the quantity and SI value: `C,20,C` is
   293.15 K, `C,68,F` is 293.15 K, `C,293.15,K` is 293.15 K, `A,180,D` is pi rad, `P,1.01325,B` is
   101325 Pa, `P,101325,P` is 101325 Pa, `H,50,P` is 0.5. Compared to 1e-9 relative.
3. **Given** the public examples of gpsd and of Airmar weather senders as `Xdr` groups (`A,171,D,PITCH`,
   `A,-37,D,ROLL`, `P,1.01408,B,Barometer`, `C,19.8,C,AirTemp`), **then** the first is a pitch of 171
   degrees in radians, the second a roll of -37 degrees, the third 101408 Pa and the fourth 292.95 K, and the
   `G` groups of the gpsd example (`G,367,,MAGX`) give `None`.
4. **Given** a group that is not in the table (a type that is not listed, a unit that the type does not
   list, an empty or missing type, unit or value, a lower-case or two-letter code), **then** it gives `None`.
5. **Given** a value that no sensor can have (a temperature below 0 K, a humidity below 0 or above 100
   percent), **then** it gives `None`; 0 K and 0 and 100 percent are measurements.
6. **Given** a group of type `A` named `ROLL`, `PTCH` or `PITCH`, **then** its role is `Roll`, `Roll`
   is not given for a type `C`, `roll` or `Roll` or any other name gives no role, and a missing name gives
   no role. The value is the sender's, with no change of sign (Decision 3).
7. **Given** any group, **then** `measurement` returns without panicking (property test), and a group is
   never changed by it.

## Budgets

None. A lookup scans 7 rows.

## Decisions

Ordered by cost of changing later.

1. **Only the letters that two sources agree on are interpreted.** Now: 7 (type, unit) pairs. Alternative:
   also interpret the types that one source lists (`F` frequency, `N` force, `R` flow, `T` tachometer, `V`
   volume, and `D`, `B`, `L`, `S` of one list or the other). Trade-off: the type letters were not
   consistent between the sources I found (`D` is linear displacement in one and depth in two others), so a
   wrong row would show, for example, a depth as a displacement in metres, and the raw group is still there for
   whoever needs it. Recommendation: as written; a row is added when a second source or a real capture
   settles it. Cost if wrong: an instrument's group stays raw until a row is added.
2. **The unit letter is read together with the type letter.** `P` means pascal for pressure and percent for
   humidity; `K` means kelvin for temperature (the other meaning, kg/m3, belongs to another type). A unit that
   the type does not list gives `None`, not a guess.
3. **No sign change for angles.** None of the sources says which way a positive roll or pitch points. The
   value is the sender's, in radians; mapping it to a Signal K attitude (`navigation.attitude`, positive roll to
   starboard) needs a capture from an instrument whose orientation is known and is left out of SPEC-0031's table
   for that reason.
4. **Range check: temperature at least 0 K, humidity 0 to 100 percent.** Some sensors send a filler (-99,
   -999) when the reading is lost. Alternative: no check. Trade-off: with no check a filler becomes a measurement
   of -99 K, which is worse than none. The two limits are physics, not tuning. Angles and pressure have no
   check (a gauge sensor may read below zero; no source gives a range). Cost if wrong: a sensor that reports
   percent above 100 (some do, by a point or two) has its reading dropped until the limit moves; one constant.
5. **Names are used for roll and pitch only.** The sources agree on `ROLL` and `PTCH` (two senders, and the
   NavimetriX list), and gpsd's example uses `PITCH` (one source, a real compass sentence). Names for
   temperature and pressure (`AirTemp`, `Barometer`, `WTHI`) come from one sender each, and matching a part
   of a name would guess; so a temperature or a pressure has no role and keeps its name as sent. Cost if wrong:
   the store mapping cannot tell air from water temperature by XDR until a rule is sourced.
6. **A sentence the decoder rejects stays rejected.** One public Airmar example has 9 fields after the
   address (`IIXDR,A,4,D,ROLL,A,-2,D,PTCH,A`), which SPEC-0017 rejects (a count that is not a multiple of
   four, its Decision 6). It is not used here. If a real sender does this, a capture settles whether the last
   field is padding.

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `nmea0183::transducer::tests::the_table_is_well_formed` | unit |
| 2 | `nmea0183::transducer::tests::every_row_converts_to_si` | table-driven |
| 3 | `nmea0183::transducer::tests::the_public_examples` | unit |
| 4 | `nmea0183::transducer::tests::a_group_that_is_not_in_the_table_is_not_a_measurement` | unit |
| 5 | `nmea0183::transducer::tests::a_value_no_sensor_can_have_is_dropped` | unit |
| 6 | `nmea0183::transducer::tests::roll_and_pitch_by_name` | unit |
| 7 | `nmea0183::transducer::tests::measurement_never_panics` | property |

## Out of scope

- Type letters and units with one source or a conflict (`F`, `N`, `R`, `T`, `V`, `D`, `B`, `L`, `S`, the
  vendor letters `U`, `Z`, `G`, the units `H`, `I`, `M`, `N`, `R`, `S`, `V`, `A` of gpsd's list), known
  names beyond roll and pitch, and the sign of roll and pitch: #177.
- The path in the store for a measurement: SPEC-0031 and #121, which leave XDR out until names are sourced
  (#173).

## Sources

- gpsd's NMEA reference, XDR: the layout of the group, the unit letters and what each stands for (`C` Celsius,
  `D` degrees, `B` bars, `K` kelvin, `P` pascal or percent of full range, ...), and the `HCXDR` example with
  `PITCH` and `ROLL`. It gives no table of type letters.
- Eye4Software Hydromagic, XDR handling page: type letters A, C, D, F, H, N, P, R; units C, D, P; Airmar
  examples with `ROLL`, `PTCH`, `AirTemp` and `Barometer` (bars).
- Sailsoft NemaStudio manual, transducer instrument: the type letters C, A, D, F, N, P, R, T, H, V.
- Vaisala WXT530 manual, XDR: type C with units C and F, A with D, P with B and P (and others), H with P.
- NavimetriX FAQ: temperature units C, F or K; the exact names `ROLL` and `PTCH`.
- Not used: text of the NMEA standards that appeared in search results (a forum quotation and unauthorised
  copies); they were not opened (ADR-0026).
