# SPEC-0064: NMEA 2000 values in the store

- **Charter job:** navigate, monitor
- **Issue:** #205 (part of #81)
- **Builds on:** SPEC-0006 (store), SPEC-0031 (NMEA 0183 to the store), the typed PGN decoders

## Behaviour

`ingest::mapping::n2k::Mapper` (one per connection) turns a message into store entries for the own vessel.
`ingest::mapping::store_config` names the NMEA 2000 sources in the same priority lists as the NMEA 0183 ones.

A source is `nmea2000:<connection>:<address>:<pgn>`, or `nmea2000:<connection>:<address>.<instance>:<pgn>`
for temperature, humidity and pressure messages, which one device sends for several sensors. After the
device's address claim, its NAME stands for the address (SPEC-0081), here and where this spec says address.

### Table

Within a path, a lower rank is preferred. The connection's priority comes before the rank, and at equal rank NMEA 2000 comes before NMEA 0183 (SPEC-0169). Units are SI.

| PGN | Field | Path | Timeout | Rank |
|---|---|---|---|---|
| 129029 | position | `navigation.position` | 5 s | 1 |
| 129025 | position | `navigation.position` | 5 s | 2 |
| 129026 | SOG | `navigation.speedOverGround` | 5 s | 1 |
| 129026 | COG, reference true | `navigation.courseOverGroundTrue` | 5 s | 1 |
| 129026 | COG, reference magnetic | `navigation.courseOverGroundMagnetic` | 5 s | 1 |
| 129029 | satellites | `navigation.gnss.satellites` | 10 s | 1 |
| 129029 | HDOP | `navigation.gnss.horizontalDilution` | 10 s | 1 |
| 129539 | HDOP | `navigation.gnss.horizontalDilution` | 10 s | 2 |
| 129539 | VDOP (SPEC-0179) | `navigation.gnss.verticalDilution` | 10 s | 1 |
| 129539 | actual mode, `2D` or `3D` (SPEC-0179) | `navigation.gnss.fixDimension` | 10 s | 1 |
| 129029 | PDOP | `navigation.gnss.positionDilution` | 10 s | 1 |
| 129029 | altitude | `navigation.gnss.antennaAltitude` | 10 s | 1 |
| 129029 | geoidal separation | `navigation.gnss.geoidalSeparation` | 10 s | 1 |
| 129029 | method | `navigation.gnss.methodQuality` | 5 s | 1 |
| 129029 | integrity | `navigation.gnss.integrity` | 5 s | 1 |
| 127250 | heading, reference true | `navigation.headingTrue` | 2 s | 1 |
| 127250 | heading, reference magnetic | `navigation.headingMagnetic` | 2 s | 1 |
| 127250 | deviation | `navigation.magneticDeviation` | 2 s | 1 |
| 127258 | variation | `navigation.magneticVariation` | 5 s | 1 |
| 127250 | variation | `navigation.magneticVariation` | 5 s | 2 |
| 127251 | rate | `navigation.rateOfTurn` | 2 s | 1 |
| 127257 | yaw | `navigation.attitude.yaw` | 2 s | 1 |
| 127257 | pitch | `navigation.attitude.pitch` | 2 s | 1 |
| 127257 | roll | `navigation.attitude.roll` | 2 s | 1 |
| 127245 | position, rudder 0 | `steering.rudderAngle` | 2 s | 1 |
| 128259 | speed through water | `navigation.speedThroughWater` | 2 s | 1 |
| 128275 | total | `navigation.log` | 30 s | 1 |
| 128275 | trip | `navigation.trip.log` | 30 s | 1 |
| 128267 | depth | `environment.depth.belowTransducer` | 5 s | 1 |
| 130306 | angle, apparent | `environment.wind.angleApparent` | 2 s | 1 |
| 130306 | speed, apparent | `environment.wind.speedApparent` | 2 s | 1 |
| 130306 | angle, true (water or boat referenced) | `environment.wind.angleTrueWater` | 2 s | 1 |
| 130306 | speed, true (water or boat referenced) | `environment.wind.speedTrue` | 2 s | 1 |
| 130306 | speed, ground referenced (true or magnetic north) | `environment.wind.speedOverGround` | 2 s | 1 |
| 130306 | direction, true north | `environment.wind.directionTrue` | 2 s | 1 |
| 130306 | direction, magnetic north | `environment.wind.directionMagnetic` | 2 s | 1 |
| 130316 | temperature, source sea | `environment.water.temperature` | 60 s | 1 |
| 130316 | temperature, source outside | `environment.outside.temperature` | 60 s | 1 |
| 130316 | temperature, source dew point | `environment.outside.dewPointTemperature` | 60 s | 1 |
| 130312 | temperature, source sea | `environment.water.temperature` | 60 s | 2 |
| 130312 | temperature, source outside | `environment.outside.temperature` | 60 s | 2 |
| 130312 | temperature, source dew point | `environment.outside.dewPointTemperature` | 60 s | 2 |
| 130311 | temperature, source sea | `environment.water.temperature` | 60 s | 3 |
| 130311 | temperature, source outside | `environment.outside.temperature` | 60 s | 3 |
| 130311 | temperature, source dew point | `environment.outside.dewPointTemperature` | 60 s | 3 |
| 130310 | water temperature | `environment.water.temperature` | 60 s | 4 |
| 130310 | air temperature | `environment.outside.temperature` | 60 s | 4 |
| 130313 | humidity, source outside | `environment.outside.relativeHumidity` | 60 s | 1 |
| 130311 | humidity, source outside | `environment.outside.relativeHumidity` | 60 s | 2 |
| 130314 | pressure, source atmospheric | `environment.outside.pressure` | 60 s | 1 |
| 130311 | atmospheric pressure | `environment.outside.pressure` | 60 s | 2 |
| 130310 | atmospheric pressure | `environment.outside.pressure` | 60 s | 3 |
| 128267 | depth plus a positive offset | `environment.depth.belowSurface` | 5 s | 1 |
| 128267 | depth plus a negative offset | `environment.depth.belowKeel` | 5 s | 1 |
| 128267 | positive offset | `environment.depth.surfaceToTransducer` | 5 s | 1 |
| 128267 | negative offset, without its sign | `environment.depth.transducerToKeel` | 5 s | 1 |
| 128259 | speed over ground | `navigation.speedOverGround` | 5 s | 2 |
| 129029 | date and time (SPEC-0154) | `navigation.datetime` | 5 s | 1 |
| 126992 | date and time (SPEC-0154) | `navigation.datetime` | 5 s | 2 |
| 129033 | date and time (SPEC-0154) | `navigation.datetime` | 5 s | 3 |

### Rules

- A field that is unknown, reserved or out of range gives no entry, never zero.
- A course or heading with no usable reference gives no entry.
- `headingMagnetic` is the sensor's heading plus its deviation (east positive), in [0, 2 pi).
- A wind angle from the bow is in (-pi, pi], negative to port; a direction stays in [0, 2 pi).
- A 129029 whose method is estimated, manual, simulated, "no GNSS" or unknown says `NoValidData` for the
  position and altitude. The method word is still reported.
- 129025 and 129026 carry no quality. After a 129029 from the same address said its fix is not live, their
  values are `NoValidData` for 10 s, or until a 129029 from that address says it is live.
- 127245 fills the rudder angle for rudder instance 0 only.
- The offset of 128267 is treated as that of a DPT (SPEC-0068): zero or none gives only the depth below the
  transducer; an offset without a depth still gives its own row; a depth below the keel may be negative.
- "True (boat referenced)" wind is wind over the water, with its angle from the bow, and wind referenced
  to true or magnetic north is wind over the ground. This is what Signal K's `n2k-signalk` (4.7.0,
  `pgns/130306.js`) does; canboat gives only the names. It maps nothing for "True (water referenced)",
  which is read as its name says, and no speed for magnetic north, whose speed is a ground speed like
  that of true north. Wind over the ground never shares a path with wind over the water.
- Time is the receive time. Source ids follow SPEC-0006's priority patterns, so a connection name that
  starts another one is not mistaken for it.

## Acceptance criteria

1. `ROWS` has the rows above, paths and timeouts matching SPEC-0031 where both fill a path.
2. Each row's field reaches its path with the right unit; unknown fields give no entry.
3. The method and reference rules above hold.
4. A not-live fix voids the same device's 129025 and 129026, for 10 s, and no other device's.
5. A position takes over from a silent preferred one of the other protocol, and gives it back (store test).
6. No payload panics; no value is infinite or NaN.
8. A 128267 offset gives the depth rows above, 128259 the ground speed after 129026's, and boat-referenced
   true wind the ground paths.

Following (SPEC-0063): the sources of one address on one connection are one device
(`Config::with_addressed_devices`), so the figures of a fix follow the position whichever of the device's
PGNs gave it.

7. **Given** a position from one address's 129025, **then** the fix quality shown is that of the 129029 of the
   same address, not of another's.

## Out of scope

- Reading NMEA 2000 connections in the engine: #242. Until then these values do not reach the app.
- AIS targets (#212).
- Identifying a device by its NAME instead of its address: SPEC-0081.
- The course a device steers (129283 to 129285): SPEC-0085. Engines, tanks and batteries.

## Sources

The vendored canboat 9.2.0 database (field names, units, reference and method codes) and the typed decoders
built from it. Path names are Signal K's, as in SPEC-0031. No NMEA or IEC standard was read (ADR-0026).
