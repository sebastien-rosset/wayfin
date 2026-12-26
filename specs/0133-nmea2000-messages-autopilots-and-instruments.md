# SPEC-0133: NMEA 2000 messages: manufacturer messages of autopilots and navigation instruments

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As the crew of a boat with Simrad, Navico, Raymarine, Garmin, Furuno, Lowrance or B&G equipment, I want its own messages readable, so that pilot modes, calibrations and extra sensor values are not lost.

## Behaviour

147 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 61184 | Seatalk: Wireless Keypad Light Control; Seatalk: Wireless Keypad Control; Simnet: Keep Alive; Furuno: Command; Furuno: Remote Keyboard Message; Furuno: Remote Pointer Message |
| 65280 | Furuno: Heave; Navico: Device Status |
| 65285 | Lowrance: Temperature |
| 65287 | Furuno: Remote Announce |
| 65288 | Seatalk: Alarm; Furuno: Remote Backlight |
| 65293 | Lowrance: GPS Configuration |
| 65302 | Simnet: AP Unknown 1 |
| 65303 | Lowrance: Vessel Setup - Engine and Tank Configuration |
| 65304 | Lowrance: Vessel Setup - Engine and Tank Configuration Broadcast |
| 65305 | Simnet: Device Status; Simnet: Device Status Request; Simnet: Pilot Mode; Simnet: Device Mode Request; Simnet: Sailing Processor Status |
| 65309 | Navico: Wireless Battery Status |
| 65312 | Navico: Wireless Signal Status |
| 65313 | Navico: Depth Quality |
| 65323 | Simnet: Data Source Selection Request |
| 65324 | Simnet: Analog Telemetry |
| 65332 | Simnet: ZC1/OP40 Key; Simnet: ZC1/OP40 Knob |
| 65340 | Simnet: Autopilot Mode State |
| 65341 | Simnet: Autopilot Angle |
| 65345 | Seatalk: Pilot Wind Datum |
| 65359 | Seatalk: Pilot Heading |
| 65360 | Seatalk: Pilot Locked Heading |
| 65361 | Seatalk: Silence Alarm |
| 65371 | Seatalk: Keypad Message |
| 65374 | SeaTalk: Keypad Heartbeat |
| 65379 | Seatalk: Pilot Mode |
| 65420 | Simnet: AP Unknown 3 |
| 126720 | Garmin AHRS ATT: COG Source Valid Flag; Garmin AHRS ATT: Device Flags; Garmin AHRS ATT: Non-default Calibration Matrix Present; Garmin AHRS ATT: Set North State; Garmin Autopilot: Heading to Steer; Garmin Autopilot: Rate of Turn; Garmin Autopilot: Rate of Turn Order; Garmin Autopilot: Speed; Garmin Autopilot: System Voltage; Garmin Autopilot: Turn Angle Order; Garmin Autopilot: Turn Angle Measured; Garmin Autopilot: Engine RPM A; Garmin Autopilot: Engine RPM B; Garmin Autopilot: Response Setting; Garmin Autopilot: Mode State; Garmin Autopilot: Heartbeat; Garmin Autopilot: Maneuver; Seatalk1: Pilot Mode; Seatalk1: Pilot Hull Type; Seatalk: Pilot Auto Turn; Seatalk1: Device Identification; Seatalk1: Display Brightness; Seatalk1: Display Color; Seatalk1: Keystroke; Garmin: Day Mode; Garmin: Night Mode; Garmin: Color mode |
| 130816 | SonicHub: Init #2; SonicHub: AM Radio; SonicHub: Zone info; SonicHub: Source; SonicHub: Source List; SonicHub: Control; SonicHub: FM Radio; SonicHub: Playlist; SonicHub: Track; SonicHub: Artist; SonicHub: Album; SonicHub: Menu Item; SonicHub: Zones; SonicHub: Max Volume; SonicHub: Volume; SonicHub: Init #1; SonicHub: Position; SonicHub: Init #3; Furuno: Status and Version Message; Simrad: Text Message; Furuno: Remote Info |
| 130817 | Navico: Feature Unlock; Lowrance: Product Information; Furuno: SV control |
| 130818 | Simnet: Reprogram Data; Furuno: Sensor setup |
| 130819 | Furuno: Dead Reckoning Configuration |
| 130820 | Simnet: Reprogram Status; Furuno: Unknown 130820 |
| 130821 | Navico: ASCII Data; Furuno: Unknown 130821 |
| 130822 | Navico: UDB Database, Object Ping; Navico: UDB Database, Source Message; Navico: UDB Database, Bulk Message 2; Navico: Configuration Set; Navico: UDB Database, Bulk Message 4; Navico: UDB Database, Short Message 5; Navico: UDB Database, Object Dump; Navico: UDB Database, Short Message 7 |
| 130823 | Navico: Data Type Source Directory; Navico: Data Type Source Directory, Full Message; Navico: Boat Speed Polar Table |
| 130824 | B&G: key-value data |
| 130825 | Navico: Alarm |
| 130827 | Lowrance: unknown; Furuno: NavPilot Status |
| 130833 | B&G: User and Remote rename; Furuno: Ship Parameters and Antenna Position |
| 130834 | Furuno: Speed-calculation Position |
| 130836 | Simnet: Fluid Level Sensor Configuration |
| 130840 | Simnet: Data Source Selection |
| 130842 | Simnet: AIS Class B static data (msg 24 Part A); Furuno: Six Degrees Of Freedom Movement; Simnet: AIS Class B static data (msg 24 Part B); Simnet: AIS Silent Mode |
| 130843 | Furuno: Heel Angle, Roll Information |
| 130845 | Furuno: Multi Sats In View Extended; Simnet: Key Value |
| 130846 | Simnet: Key Value - Long; Furuno: Motion Sensor Status Extended |
| 130847 | Navico: ASCII Identifier; SeaTalk: Node Statistics |
| 130848 | SeaTalk: Waypoint Information |
| 130849 | Furuno: Remote Host |
| 130850 | Simnet: Command AP Standby; Simnet: Command AP NoDrift; Simnet: Command AP Wind; Simnet: Command AP Nav; Simnet: Command AP Heading; Simnet: Command AP Tack; Simnet: Command AP Follow Up; Simnet: Command AP Change Course; Simnet: Event Command: Timer; Simnet: Alarm; Simnet: AP command; Simnet: Event |
| 130851 | Simnet: AP command Reply: Change Course; Simnet: AP command Reply |
| 130852 | Navico: Diagnostic Data |
| 130856 | Simnet: Alarm Message |
| 130860 | Simnet: AP Unknown 4 |
| 130918 | SeaTalk: Route Information |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **Commands are read and never sent.** Several of these messages command an autopilot; reading one does nothing (ADR-0003).

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database, whose layouts of manufacturer messages were worked out from observed devices. No NMEA standard or manufacturer's confidential document was read.
