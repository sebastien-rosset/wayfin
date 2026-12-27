# SPEC-0160: Relaying measured values between NMEA 0183 and NMEA 2000

- **Charter job:** Navigate
- **Issue:** #206 (part of #497)
- **Decision records:** ADR-0013 (rules 1 to 6), ADR-0035
- **Builds on:** SPEC-0022 (output guard), SPEC-0139 (statements), SPEC-0147 (switching an output on),
  SPEC-0149 (writing payloads), SPEC-0151 (the gateway frame)

## User story

As a sailor with old instruments on NMEA 0183 and new ones on NMEA 2000, I want the app to pass my depth,
wind or heading from one to the other, when I say so, and never to show a display an old or invented
number.

## The field

A connection that can be written to (tcp, serial, udp with `send_to`, listen; or tcp and serial with
`format = "actisense-binary"`) takes `relay`, a list of what to pass on to it. None when absent.

```toml
kind = "serial"
path = "/dev/ttyUSB0"
speed = 4800
relay = ["depth", "wind"]
```

| Name | Value in the store | NMEA 0183 | NMEA 2000 |
|---|---|---|---|
| `position` | `navigation.position` | GLL | 129025 |
| `cog-sog` | `courseOverGroundTrue` with `speedOverGround` | VTG | 129026 |
| `heading` | `headingTrue`, `headingMagnetic` | HDT, HDG | 127250 |
| `depth` | `depth.belowTransducer`, with the offset when known | DPT | 128267 |
| `speed` | `speedThroughWater` | VHW | 128259 |
| `wind` | `wind.angleApparent` with `speedApparent` | MWV | 130306 |
| `water-temperature` | `water.temperature` | MTW | 130316 |
| `rudder` | `rudderAngle` | RSA | 127245 |

Sentences have the talker `EC`. Messages are sent with the gateway's address (ADR-0013 rule 3).

## Acceptance criteria

1. **Given** no `relay`, **then** nothing is relayed.
2. **Given** a kind switched on and a new measured value on another connection, **then** the value is
   written once, in the sentence or message of the table, and reads back to the same value.
3. **Given** a value that is not the selected one of its path, is stale, is not of good quality, or is
   not measured (computed, estimated, simulated, typed in), **then** nothing is written. The second value
   of a pair comes from the same source and is fresh too.
4. **Given** a value heard on the connection itself, on another place of its server or on a connection
   that hears what is sent there, **then** it is not written to it.
5. **Given** an NMEA 2000 input and an NMEA 2000 output, **then** nothing is written: they may be one bus.
6. **Given** a path written to a connection in the last 3 s, **then** what that connection (and what hears
   it) says of that path is not taken: it is the engine's own, coming back. For a gateway
   connection that is written to, every gateway connection hears it (SPEC-0169).
7. **Given** no new report, **then** nothing is written again. A report is written at most once, and at
   most 10 times a second for one kind.
8. **Given** `heading` or `wind` (autopilot data), **then** they are off unless named, and are watched
   like the other autopilot outputs.
9. **Given** a kind that has sent nothing for 5 s, or a write that failed, **then** the caution
   `relay.stopped` is raised once; it ends when nothing has been wrong for 11 s.
10. **Given** a log being played, **then** nothing is relayed.
11. **Given** `relay` on a connection that cannot be written to, or an unknown name, **then** the document
    is refused.
12. **Given** the connection is removed or cannot be opened, **then** nothing is written to another.

## What cannot be relayed

Signal K, in either direction: the engine neither reads it (#70) nor writes it (#312); #590. AIS and DSC are
SPEC-0164; routes are never relayed. Values with no row above; true wind, since instruments work it out and it is not measured.

## Decisions

Ordered by cost of changing later.

1. **A path the engine just wrote to a connection is not taken from there.** The alternative is to read
   everything and never relay from a connection that is a target, which makes two-way relaying of one
   kind impossible. Cost if wrong: a real sensor on a target connection is ignored while another source of
   the same value is being relayed to it.
2. **Nothing goes from NMEA 2000 to NMEA 2000.** The engine cannot tell whether two gateways are on one
   bus. Cost if wrong: two separate buses are not bridged.
3. **Eight kinds.** The ones instruments and autopilots read. More are a row each.
4. **10 a second per kind**, above any instrument's rate, so it only stops a flood.

## Tests

| Criterion | Test | Kind |
|---|---|---|
| 2, 3 | `ingest` `output::relay::tests` | unit |
| 7 to 9 | `ingest` `output::relay::tests` | unit |
| 1 to 7, 9, 10, 12 | `engine` `inputs::relay::tests` | unit |
| 11 | `engine` `inputs::documents::tests` | unit |

## Out of scope

Settings from a client (#150), hardware tests (#541).
