# SPEC-0033: XDR groups as SI measurements, as established software reads them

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
groups mean. A meaning is taken from the practice of established open-source software and vendor manuals: what
working programs already read and send is good enough (#177). What stays raw is listed with its reason.

## Scope

New module `ingest::nmea0183::transducer` (pure; no I/O):

| Item | Gives |
| --- | --- |
| `Quantity` | `Temperature` (K), `Angle` (rad), `Pressure` (Pa), `RelativeHumidity` (ratio), `Frequency` (Hz), `Force` (N), `FlowRate` (m3/s), `Rotation` (revolutions per second), `Volume` (m3), `Length` (m), `Voltage` (V), `Current` (A), `AbsoluteHumidity` (kg/m3), `Salinity` (ratio) |
| `Role` | `Roll`, `Pitch`, `AirTemperature`, `WaterTemperature`, `BarometricPressure`: what the group is, when its name says |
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
| `F` frequency | `H` hertz | frequency, Hz | 1 | 0 |
| `N` force | `N` newton | force, N | 1 | 0 |
| `R` flow rate | `I` litres per second | flow rate, m3/s | 0.001 | 0 |
| `T` tachometer | `R` revolutions per minute | rotation, rev/s | 1/60 | 0 |
| `V` volume | `M` cubic metres | volume, m3 | 1 | 0 |
| `D` depth or linear displacement | `M` metres | length, m | 1 | 0 |
| `U` voltage | `V` volts | voltage, V | 1 | 0 |
| `I` current | `A` amperes | current, A | 1 | 0 |
| `B` absolute humidity | `K` kg/m3 | absolute humidity, kg/m3 | 1 | 0 |
| `L` salinity | `S` parts per thousand | salinity, ratio | 0.001 | 0 |

A group is a measurement only when its type letter and its unit letter are exactly one upper-case letter
each, are in the same row, and its value is present and passes the range check (criterion 5). The unit letter
is read with the type letter: `P` is pascal for a pressure and percent for a humidity.

Roles, by the exact name of a group of that type:

| Type | Names | Role |
| --- | --- | --- |
| `A` | `ROLL` | `Roll` |
| `A` | `PTCH`, `PITCH` | `Pitch` |
| `C` | `AirTemp`, `TempAir`, `ENV_OUTAIR_T`, `ENV_OUTSIDE_T` | `AirTemperature` |
| `C` | `WTHI`, `ENV_WATER_T` | `WaterTemperature` |
| `P` | `Barometer`, `BARO`, `ENV_ATMOS_P` | `BarometricPressure` |

Signs: a positive roll is starboard side down and a positive pitch is bow up, as Signal K has them. The value
is the sender's, unchanged.

## Acceptance criteria

1. **Given** the table, **then** it has the 17 rows above, no (type, unit) pair twice, every scale is
   positive, and every pair uses upper-case ASCII letters.
2. **Given** each row with a value, **then** the measurement has the quantity and SI value: `C,20,C` is
   293.15 K, `C,68,F` is 293.15 K, `C,293.15,K` is 293.15 K, `A,180,D` is pi rad, `P,1.01325,B` is
   101325 Pa, `P,101325,P` is 101325 Pa, `H,50,P` is 0.5, `F,50,H` is 50 Hz, `N,5,N` is 5 N, `R,2,I` is 0.002 m3/s, `T,1800,R` is 30 rev/s,
   `V,3,M` is 3 m3, `D,4,M` is 4 m, `U,12.5,V` is 12.5 V, `I,2,A` is 2 A, `B,0.01,K` is 0.01 kg/m3, `L,35,S` is 0.035. Compared to 1e-9 relative.
3. **Given** the public examples of gpsd and of Airmar weather senders as `Xdr` groups (`A,171,D,PITCH`,
   `A,-37,D,ROLL`, `P,1.01408,B,Barometer`, `C,19.8,C,AirTemp`), **then** the first is a pitch of 171
   degrees in radians, the second a roll of -37 degrees, the third 101408 Pa (barometric) and the fourth 292.95 K (air), and the
   `G` groups of the gpsd example (`G,367,,MAGX`) give `None`.
4. **Given** a group that is not in the table (a type that is not listed, a unit that the type does not
   list, an empty or missing type, unit or value, a lower-case or two-letter code), **then** it gives `None`.
5. **Given** a value that no sensor can have (a temperature below 0 K, a humidity below 0 or above 100
   percent), **then** it gives `None`; 0 K and 0 and 100 percent are measurements.
6. **Given** each name of the role table on its type, **then** the group has that role; the same name on another
   type, another spelling or no name gives no role. The value is the sender's, with no change of sign.
7. **Given** any group, **then** `measurement` returns without panicking (property test), and a group is
   never changed by it.

## Budgets

None. A lookup scans 17 rows.

## Decisions

Ordered by cost of changing later.

1. **One established implementation is enough for a row.** Alternative: two independent sources for each, which
   left ten types raw while working software reads them. Trade-off: a row may be wrong for some sender; the raw
   group is still there. Recommendation: practice. Cost if wrong: a row is changed or removed. Where letters
   collide, the common marine reading wins: `D` is a length in metres, which is right for a depth and for a
   linear displacement alike. A Vaisala weather station uses `V` with `M` for rain in millimetres, which this
   table reads as cubic metres; nothing fills the store from it (SPEC-0068, #256).
2. **The unit letter is read together with the type letter.** `P` means pascal for pressure and percent for
   humidity; `K` means kelvin for temperature (the other meaning, kg/m3, belongs to another type). A unit that
   the type does not list gives `None`, not a guess.
3. **Positive roll is to starboard, positive pitch is bow up, and values are not changed.** Signal K's
   `navigation.attitude` uses this, its NMEA 0183 output sends the values unchanged, and an instrument that
   writes its own XDR (the `imud` IMU daemon) says the same. Alternative: wait for a capture from an instrument
   of known orientation. Cost if wrong: heel shown on the wrong side for that sender, fixed by a per-device setting.
4. **Range check: temperature at least 0 K, humidity 0 to 100 percent.** Some sensors send a filler (-99,
   -999) when the reading is lost. Alternative: no check. Trade-off: with no check a filler becomes a measurement
   of -99 K, which is worse than none. The two limits are physics, not tuning. Angles and pressure have no
   check (a gauge sensor may read below zero; no source gives a range). Cost if wrong: a sensor that reports
   percent above 100 (some do, by a point or two) has its reading dropped until the limit moves; one constant.
5. **Names are matched exactly, from the list in the role table.** Alternative: match parts of a name (`AIR*`,
   `BARO*`), as some programs do. Trade-off: a part of a name catches more senders and also guesses. Recommendation:
   exact names, one line to add another. Cost if wrong: a temperature keeps no role until its name is listed.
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

- Kept raw, with the reason: `G` is by definition generic; `S` is a switch with no unit, and a Vaisala station
  uses it for wind speed; `Z` is one vendor's duration with a lower-case unit `s`; the other pressure and speed
  units of one vendor (`H`, `I`, `M`, `N`, `S`, `K`).
- The path in the store for a measurement: SPEC-0031 and #121, which leave XDR out until names are sourced
  (SPEC-0068, #256).

## Sources

- gpsd's NMEA reference, XDR: the layout of the group, the unit letters and what each stands for (`C` Celsius,
  `D` degrees, `B` bars, `K` kelvin, `P` pascal or percent of full range, ...), and the `HCXDR` example with
  `PITCH` and `ROLL`. It gives no table of type letters.
- Eye4Software Hydromagic, XDR handling page: type letters A, C, D, F, H, N, P, R; units C, D, P; Airmar
  examples with `ROLL`, `PTCH`, `AirTemp` and `Barometer` (bars).
- Sailsoft NemaStudio manual, transducer instrument: the type letters C, A, D, F, N, P, R, T, H, V.
- Vaisala WXT530 manual, XDR: type C with units C and F, A with D, P with B and P (and others), H with P.
- NavimetriX FAQ: temperature units C, F or K; the exact names `ROLL` and `PTCH`.
- go-nmea, `xdr.go` (MIT): type letters A, C, D, F, H, N, P, R, B, G, I, L, S, T, U, V and their units.
- Signal K `signalk-to-nmea0183` (`XDRNA`, `XDRBaro`, `XDRTemp`): `PTCH`, `ROLL`, `Barometer`, `TempAir`, values unchanged.
- `signalk-rs`, `xdr.rs`: names for water and air temperature, barometer, pitch and roll.
- `xdr-parser-plugin` for Signal K: the `ENV_` names.
- `imud`, `nmea.c`: the sign of roll and pitch in XDR.
- Not used: text of the NMEA standards that appeared in search results (a forum quotation and unauthorised
  copies); they were not opened (ADR-0026).
