# SPEC-0134: NMEA 2000 messages: manufacturer messages of sensors and monitoring

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As the crew of a boat with Maretron, Airmar, Chetco, Lumishore or Diverse Yacht Services sensors, I want their own messages readable, so that what they measure is not lost.

## Behaviour

56 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 65282 | Maretron: Number of Channels |
| 65284 | Maretron: Proprietary DC Breaker Current |
| 65285 | Airmar: Boot State Acknowledgment |
| 65286 | Chetco: Dimmer; Maretron: Fluid Flow Rate |
| 65287 | Airmar: Access Level; Maretron: Trip Volume |
| 65288 | Maretron: 4-20 mA |
| 65289 | Maretron: 0-10 V |
| 65290 | Maretron: Rotational Rate |
| 65291 | Maretron: Resistance |
| 65293 | Diverse Yacht Services: Load Cell |
| 65403 | Lumishore: Light Status |
| 65408 | Airmar: Depth Quality Factor |
| 65409 | Airmar: Speed Pulse Count |
| 65410 | Airmar: Device Information |
| 126720 | Airmar: Attitude Offset; Airmar: Calibrate Compass; Airmar: True Wind Options; Airmar: Simulate Mode; Airmar: Calibrate Depth; Airmar: Calibrate Speed; Airmar: Calibrate Temperature; Airmar: Speed Filter None; Airmar: Speed Filter IIR; Airmar: Temperature Filter None; Airmar: Temperature Filter IIR; Airmar: NMEA 2000 options; Airmar: Reset EEPROM; Airmar: Addressable Multi-Frame; Maretron: Deviation Calibration Response; Maretron: Proprietary Configuration |
| 130817 | Maretron: Annunciator Capabilities |
| 130818 | Maretron: Label |
| 130819 | Maretron: Alert Transmission |
| 130820 | Maretron: Alert Response |
| 130821 | Maretron: Alert Text |
| 130822 | Maretron: Alert Control |
| 130823 | Maretron: Proprietary Temperature High Range |
| 130824 | Maretron: Annunciator |
| 130825 | Maretron: Data Instance Channel Correlation |
| 130826 | Maretron: Switch Indicator Status |
| 130828 | Maretron: Dometic HVAC Control Status |
| 130830 | Maretron: Dometic HVAC Status |
| 130832 | Maretron: Vessel Operating Mode |
| 130833 | Maretron: Vessel Data Recorder Status |
| 130834 | Maretron: SMS Status |
| 130835 | Maretron: SMS Text Message |
| 130836 | Maretron: Switch Status Counter |
| 130837 | Maretron: Switch Status Timer |
| 130840 | Maretron: Generic Sensor |
| 130842 | Maretron: Windlass Operating Status |
| 130880 | Airmar: Additional Weather Data |
| 130881 | Airmar: Heater Control |
| 130939 | Lumishore: Light Control |
| 130944 | Airmar: POST |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **Calibration and command messages are read and never sent.**

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database, whose layouts of manufacturer messages were worked out from observed devices. No NMEA standard or manufacturer's confidential document was read.
