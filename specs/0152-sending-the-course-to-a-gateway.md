# SPEC-0152: Sending the course to an NMEA 2000 gateway

- **Charter job:** Navigate
- **Issue:** part of #150
- **Decision records:** ADR-0013 (rule 2; rule 3 as changed by #560)
- **Builds on:** SPEC-0147 (switching the output on), SPEC-0150 (the messages), SPEC-0151 (the frame)

## User story

As a sailor whose autopilot and instruments are on NMEA 2000, with a USB gateway on the computer, I want
the app to put the course I am following on the bus.

## The field

A `tcp` or `serial` connection with `format = "actisense-binary"` takes `course_output` too, with these
names:

| Name | Message | Every |
| --- | --- | --- |
| `xte` | cross track error, 129283 | second |
| `navigation` | navigation data, 129284 | second |
| `route` | route and waypoint information, 129285 | 10 s |

```toml
kind = "serial"
path = "/dev/ttyUSB0"
speed = 115200
format = "actisense-binary"
course_output = ["xte", "navigation", "route"]
```

## Acceptance criteria

1. **Given** such a connection, **then** the named messages of the active course are written to it, in the
   frame of SPEC-0151.
2. The messages say what SPEC-0145's sentences say: the side and size of the cross track error, the
   distance, both bearings, the destination, the leg's method, arrival and closing speed.
3. **Given** a fresh date and time and a boat that is closing, **then** navigation data carries the time of
   arrival; otherwise it carries none.
4. Age, restored courses, replayed logs, failed writes and the caution behave as for sentences
   (SPEC-0145).
5. **Given** `navigation` or `route` on an NMEA 0183 connection, another name than the three on a gateway
   one, or a gateway format other than `actisense-binary`, **then** the document is refused.
6. **Given** a course is sent on a gateway, **then** none is taken from it (SPEC-0069).

## Decisions

1. **The same field and the same switch.** Alternative: a second field for messages. Cost if wrong: a
   rename, which pre-alpha does not owe.
2. **The ends of the leg only**, as SPEC-0150. The start has no name.
3. **The time of arrival is the last date and time received, plus its age, plus the time to go.**
   Alternative: the computer's clock, which may be wrong on a boat. Cost if wrong: an arrival time off by
   the clock's error.

4. **"Sent" means written to the port.** A gateway in another mode, without power on the bus or not set
   to transmit these numbers drops them with no caution. Alternative: ask the gateway, which differs by
   make. No gateway is claimed to work until tried (#150). Cost if wrong: a silent autopilot, found when
   the autopilot says it has no course.
5. **The date and time come from NMEA 0183 only**, because the engine does not yet take them from
   NMEA 2000, so a boat with only NMEA 2000 gets no time of arrival (#561).

## Tests

| Criterion | Test module |
| --- | --- |
| 1 to 4 | `engine::inputs::course_output::tests::gateway` |
| 6 | `engine::inputs::course_output::tests::gateway` |
| 1 | `transport::connection::output_tests` |
| 5 | `engine::inputs::documents::tests` |

## Out of scope

Other gateways (Yacht Devices RAW, CAN adapters), and a test on hardware (#150).
