# SPEC-0092: NMEA 2000 engines, tanks and batteries in the store

- **Charter job:** monitor
- **Issue:** #338 (part of #81)
- **Builds on:** SPEC-0036 (typed decoders), SPEC-0038 (transmission), SPEC-0064 (the NMEA 2000 mapping)

## Behaviour

The mapper of SPEC-0064 also fills paths that carry the instance a message names. `{n}` is that instance as
sent. A message with no instance fills nothing. The source is
`nmea2000:<connection>:<address>.<n>:<pgn>`, so two engines of one device stay apart.

The paths are those of Signal K, as `n2k-signalk` uses them, except for the name of an engine (Decisions).
Values are SI: revolutions in Hz, pressures in Pa, temperatures in K, fuel rate in m^3/s, times in s,
capacity in m^3, and level, load, torque, trim and charge as ratios. Only instances 0 to 15 fill a path.

A path that only NMEA 2000 fills has the store's default timeout. Its sources are ordered by their
connection (SPEC-0171); between devices of one connection, the first to speak is used until it stops. A path under `propulsion`, `tanks` or `electrical.batteries` that sentences
or an assigned transducer (SPEC-0075) fill too keeps their timeout, and orders its sources as SPEC-0169
says.

| PGN | Field | Path |
|---|---|---|
| 127488 | speed | `propulsion.engine{n}.revolutions` |
| 127488 | boost pressure | `propulsion.engine{n}.boostPressure` |
| 127488 | tilt or trim | `propulsion.engine{n}.drive.trimState` |
| 127489 | oil pressure, oil temperature | `propulsion.engine{n}.oilPressure`, `.oilTemperature` |
| 127489 | temperature | `propulsion.engine{n}.temperature` |
| 127489 | alternator potential | `propulsion.engine{n}.alternatorVoltage` |
| 127489 | fuel rate, fuel pressure | `propulsion.engine{n}.fuel.rate`, `.fuel.pressure` |
| 127489 | total hours | `propulsion.engine{n}.runTime` |
| 127489 | coolant pressure | `propulsion.engine{n}.coolantPressure` |
| 127489 | load, torque | `propulsion.engine{n}.engineLoad`, `.engineTorque` |
| 127493 | gear, as `Forward`, `Neutral` or `Reverse` | `propulsion.engine{n}.transmission.gear` |
| 127493 | oil pressure, oil temperature | `propulsion.engine{n}.transmission.oilPressure`, `.oilTemperature` |
| 127505 | level, capacity | `tanks.<kind>.{n}.currentLevel`, `.capacity` |
| 127506 | state of charge, state of health, time remaining | `electrical.batteries.{n}.capacity.stateOfCharge`, `.stateOfHealth`, `.timeRemaining` |
| 127508 | voltage, current, temperature | `electrical.batteries.{n}.voltage`, `.current`, `.temperature` |

`<kind>` is `fuel`, `freshWater`, `wasteWater` (grey water), `liveWell`, `lubrication` (oil) or
`blackWater`. A tank of no stated or an unknown kind fills nothing. A 127506 fills a battery path only when
it says it is about a battery.

## Acceptance criteria

1. Each row's field reaches its path with the instance and in its unit; an unknown field gives no entry.
2. A message with no instance, a tank of no known kind, and a 127506 about something that is not a
   battery give no entry.
3. Two instances from one device have their own paths and sources.
4. A received message of each of these PGNs reaches the caller as values, not as unsupported.
5. On a path that a sentence or an assigned transducer fills too, the store selects an NMEA 2000 value when
   nothing that ranks before it speaks.
6. An instance of 16 or more gives no entry.

## Out of scope

- Engine and transmission warnings, trim tabs (130576), and showing these paths in the report of the
  engine binary: #340.

## Decisions

1. **Engine names.** `engine0`, `engine1`, as the RPM of NMEA 0183 is named (SPEC-0068), where 0 is a
   single or centre engine and 1 the starboard one. Signal K's converter says `port` and `starboard` for 0
   and 1, which calls a single engine `port`. On a twin, the NMEA 2000 port engine (0) shares a path with an
   RPM's single or centre engine (0), and an RPM's port engine is 2. Recommendation: the numbers, since most
   cruising boats have one engine. Cost if wrong: the paths are renamed.
2. **Instances 0 to 15.** The instance comes from the bus and a store holds 1024 keys (SPEC-0082), which
   other values need. 16 engines, tanks of each kind and batteries make at most 544 keys. Alternative: accept
   all 253 and reserve keys for the fixed paths, a change to the store. Cost if wrong: a battery numbered 16
   or more is not shown.
   In the public recordings, 47 of 2 million values carry such an instance.
3. **No priority between devices of one connection (SPEC-0171 orders connections) and the default timeout of 5 s** on paths that only NMEA 2000 fills.
   Listing every possible path to rank them would add hundreds of entries. The slowest of these messages
   comes every 2.5 s. Cost if wrong: of two devices on one connection reporting one tank, the user cannot choose which.
