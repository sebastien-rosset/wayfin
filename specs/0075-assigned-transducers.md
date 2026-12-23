# SPEC-0075: Say what an unnamed transducer measures

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0026

## User story

As a skipper whose instruments send `C,19.5,C,TEMP2`, I want to say that TEMP2 is the fridge, so that I can
read the fridge temperature, and never a number that the app guessed the meaning of.

## Coverage goal

An XDR group has a type, a unit and a free name. Only the names that public software knows say what is measured
(SPEC-0033), so every other group is dropped (SPEC-0068, #256). This lets the user give a group a path.

## The setting

One argument for each transducer, beside the connections (SPEC-0051):

    xdr:CONNECTION:TYPE:NAME=PATH        xdr:engine:C:TEMP2=environment.inside.refrigerator.temperature

`TYPE` is the group's type letter. `NAME` is the group's name exactly, and may be empty. The connection is one of
the arguments, not a gateway's; for a TCP server it holds for each of its places.

The type says what kind of quantity it is, and the path must be one for that quantity:

| Type | Quantity | Paths | Fresh for |
| --- | --- | --- | --- |
| `C` | temperature, K | `environment.outside.temperature`, `environment.water.temperature`, `environment.inside.temperature`, `environment.inside.<zone>.temperature`, `propulsion.<id>.` + `temperature`, `oilTemperature`, `coolantTemperature`, `exhaustTemperature`, `intakeManifoldTemperature`; `tanks.<type>.<id>.temperature`, `electrical.batteries.<id>.temperature`, `electrical.alternators.<id>.regulatorTemperature` | 60 s |
| `P` | pressure, Pa | `environment.outside.pressure`, `environment.inside.pressure`, `environment.inside.<zone>.pressure`, `propulsion.<id>.` + `oilPressure`, `coolantPressure`, `boostPressure`; `tanks.<type>.<id>.pressure` | 60 s |
| `H` | relative humidity, ratio | `environment.outside.relativeHumidity`, `environment.inside.relativeHumidity`, `environment.inside.<zone>.relativeHumidity` | 60 s |
| `A` | angle, rad | `navigation.attitude.roll`, `pitch`, `yaw`, `steering.rudderAngle` | 2 s |
| `T` | rotation, Hz | `propulsion.<id>.revolutions` | 5 s |
| `U` | voltage, V | `electrical.batteries.<id>.voltage`, `electrical.alternators.<id>.voltage`, `propulsion.<id>.alternatorVoltage` | 10 s |
| `I` | current, A | `electrical.batteries.<id>.current`, `electrical.alternators.<id>.current` | 10 s |
| `V` | volume, m3 | `tanks.<type>.<id>.currentVolume` | 60 s |
| `L` | salinity, ratio | `environment.water.salinity` | 60 s |

`<zone>` and `<id>` are 1 to 32 ASCII letters and digits. `<type>` is a tank of Signal K: `freshWater`,
`wasteWater`, `blackWater`, `fuel`, `lubrication`, `liveWell`, `baitWell`, `gas`, `ballast`.

## Rules

- An assigned group is **only** what the user says: it fills no row of the table, also when its name is a known one.
- The value is that of the first group of the sentence with this type and name whose unit and value are good
  (SPEC-0033). A group of another quantity, or one with no good value, gives nothing: the earlier value ages.
- On a connection where a path is assigned, no other group of an XDR fills it.
- The source is that of the sentence, `nmea0183:<connection>:<talker>XDR`. On a path that sentences fill too, they
  come first (SPEC-0031, ranks), and an assigned source after them.
- A connection has at most 64 assignments. A path, and a type with a name, are assigned once on a connection.

## Acceptance criteria

1. **Given** the form above, **then** it parses; an unknown connection, a gateway connection, a type or path that
   the table does not pair, a bad zone, id or tank type, a repeated path or transducer, or a 65th assignment is
   refused with the argument, and nothing is started.
2. **Given** a named group that is assigned, **then** its value is under the path, in SI, from the sentence's source.
3. **Given** a group with no name, assigned by an empty name, **then** the same.
4. **Given** an assigned `C` group whose unit is not a temperature, **then** nothing is stored under the path.
5. **Given** an assigned group with a known name (`AirTemp`), **then** it fills the assigned path and not
   `environment.outside.temperature`. The other groups of the sentence are as without the assignment.
6. **Given** an assignment on one connection, **then** another connection's sentences are not touched.
7. **Given** the store of a pipeline, **then** an assigned path is fresh for the time of the table and not after it.
8. **Given** the running engine, **then** it prints an assigned path with its unit, like any value.
9. **Given** any sentence and any assignments, **then** nothing panics (property test).

## Design

No UI. `ingest::mapping::assigned` has the assignments and applies them; `ingest::receive::Sentences` holds those
of its connection; `store_config_with` gives each assigned path its timeout and sources.

## Budgets

None. Without assignments nothing changes.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **Which paths?** Now: the list above, by quantity. Alternative: any path the user writes. A free path takes a
   typing error, or a temperature under a voltage, and no screen knows its unit. Recommendation: the list; a path
   is one line to add. Cost if wrong: a boat's sensor has no path until it is added.
2. **The form of the setting.** Now: one argument for each, as connections are given. Alternative: a settings
   file, which is nicer for a dozen sensors and has to be designed with saving (#211). Recommendation: the
   argument now. Cost if wrong: the parser.
3. **Does a type letter alone give the quantity?** Now: yes, and the unit must be one of its own (SPEC-0033).
   Alternative: let the user give a unit too, for senders that write a wrong one. None is known. Cost if wrong:
   one optional part in the argument.
4. **Timeouts and the limit of 64.** 60 s for slow sensors, 10 s for electrics, 5 s for revolutions and 2 s for
   angles, as the rows of SPEC-0031 and SPEC-0068 have them; electrics are my figure. 64 is far more sensors
   than a sentence stream names. Cost if wrong: numbers.

5. **Does another transducer still fill an assigned path?** Now: no, no other group of an XDR on that connection
   does, also one with a known name for the path. Alternative: both, so that the path takes whichever came last.
   Recommendation: no, the user has said which transducer the path is. Cost if wrong: one line.

## Sources

The Signal K schema 1.8.6 (`@signalk/signalk-schema`) for the paths, their units and the tank types.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine::inputs::settings::tests::transducer_*` | unit |
| 2 to 5, 9 | `ingest::mapping::assigned::tests` | unit, property |
| 6 | `engine::inputs::tests::assigned_path_is_of_one_connection` | unit |
| places of a server | `crates/engine/tests/inputs.rs::a_server_gives_its_transducers_to_every_place` | loopback |
| 7 | `engine::inputs::tests::assigned_*` | unit, manual clock |
| 8 | `crates/engine/tests/binary.rs::an_assigned_transducer_is_printed` | integration |

## Out of scope

- Saving the settings and changing them while the engine runs: #211.
- Frequency (`F`), force (`N`), flow rate (`R`), length (`D`) and absolute humidity (`B`): Signal K has no path
  that such a group gives as it is. A frequency is not the revolutions of an engine (`T` is), the fuel rate of
  an engine is in m3/s but a group of `R` does not say that it is fuel (#271).
- Transducers of an NMEA 2000 gateway: its messages name their quantities.
