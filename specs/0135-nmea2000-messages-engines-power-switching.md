# SPEC-0135: NMEA 2000 messages: manufacturer messages of engines, power and switching

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As the crew of a boat with CZone, Mercury, Sleipner, Xantrex, Carling, Yanmar, Webasto, Victron, Sea Recovery or Yamaha equipment, I want its own messages readable, so that switch states, engine values and thrusters can be shown.

## Behaviour

43 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 61184 | Victron: VE.Can Register; Carling: Breaker Command |
| 65280 | Yanmar: Engine Data A; BEP Marine: CZone Circuit Control; Sleipner: Thruster Command |
| 65282 | BEP Marine: CZone Alarm Event |
| 65283 | BEP Marine: CZone Channel State |
| 65284 | BEP Marine: CZone Circuit Status; Yanmar: Throttle Control |
| 65290 | BEP Marine: CZone Module Announce |
| 65294 | BEP Marine: Proprietary PGN 65294 |
| 65295 | BEP Marine: CZone Alarm |
| 65299 | BEP Marine: CZone Alarm String Request |
| 65300 | Carling: Switchboard Status |
| 65301 | BEP Marine: CZone 65301 |
| 65304 | Sleipner: Device Status |
| 65314 | Yamaha: Gear Status |
| 126720 | Carling: DC Configuration Command |
| 130816 | BEP Marine: CZone .zcf Bus Distribution; Sea Recovery: Watermaker Status |
| 130817 | BEP Marine: CZone AC Output Interface status; Sleipner: PPC820 Thruster Status; Sleipner: PPC520 Thruster Status |
| 130818 | Webasto: Status 2 |
| 130819 | Webasto: HVAC Command; BEP Marine: CZone 130819 |
| 130820 | BEP Marine: CZone Alarm String Response |
| 130822 | BEP Marine: CZone DC Output Interface status; Mercury: Engine Telemetry, Low Speed |
| 130824 | Mercury: Engine Key-Value Data |
| 130825 | BEP Marine: CZone Control X Plus output status; Mercury: Cruise Control Data; Mercury: Command/Response |
| 130826 | Mercury: BAM Digital-Data Proxy |
| 130827 | Sleipner: Thruster Status |
| 130828 | Sleipner: Device Status (Fast) |
| 130829 | Mercury: Engine Status |
| 130900 | Xantrex: AC Status |
| 130910 | Xantrex: DC Source Configuration Status |
| 130911 | Xantrex: AC Output Configuration Status |
| 130912 | Xantrex: Charger Configuration Status |
| 130913 | Xantrex: AC Input Configuration Status |
| 130921 | Carling: Breaker Status and Configuration |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **Switching commands are read and never sent** (ADR-0003). Honda and Suzuki messages carry only unnamed data in the database and have no message.

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database, whose layouts of manufacturer messages were worked out from observed devices. No NMEA standard or manufacturer's confidential document was read.
