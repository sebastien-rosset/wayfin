# connection

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## address

### `interface`

The CAN interface of socketcan, or the one interface of a candump log to read.

Names the CAN interface for socketcan, or picks one interface of a candump log. All interfaces of a log are read when it is not stated.

- Type: text matching `^\S{1,15}$`
- Not stated: every interface of a candump log
- Related: kind, format

### `host`

tcp: the host to connect to; udp: the address to listen on.

Where tcp connects to, or the local address that udp listens on.

- Type: text matching `^\S+$`
- Not stated: needed for tcp and udp
- Related: kind, port

### `port`

tcp, udp, listen: the port.

The port of tcp, udp and listen connections.

- Type: whole number, 1 to 65535
- Not stated: needed for tcp, udp and listen
- Related: host

### `send_to`

udp: the IP address and port that the outputs are sent to.

Where a udp connection sends what course_output, relay and alert_output write. It may be a host, or a broadcast or multicast address.

- Type: text matching `^\S+:[0-9]{1,5}$`
- Not stated: nothing is sent over udp
- Related: course_output, relay, alert_output

### `path`

serial: the port.

The serial port to open.

- Type: text matching `^.+$`
- Not stated: needed for serial
- Related: speed

### `speed`

serial: bits per second; detected when absent.

The speed of the serial port.

- Type: whole number, 1 to 4294967295
- Not stated: it is detected
- Related: path

### `file`

log: the file to replay.

The log that is replayed.

- Type: text matching `^.+$`
- Not stated: needed for log

### `allow`

listen: the addresses and ranges that may connect.

Which computers may connect to a listen connection.

- Type: at most 64 texts, each matching `^[^,]+$`
- Not stated: needed for listen
- Related: port

### `engine_bus`

socketcan: whether the interface is an engine's own bus.

On, the interface is read as an engine's own bus and nothing is written to it, so course_output, relay and alert_output are refused here. An NMEA 2000 connection asks for its engine values with the relay kind engine.

- Type: true or false
- Default: false
- Related: kind, relay

## connection

### `name`

What the crew calls it.

Shown for the connection; its sources are called by the file name, not by this.

- Type: text matching `^.{1,64}$`
- Not stated: the name of the file

### `kind`

How it is reached.

Decides which of the other fields say where the bytes come from.

- Type: one of tcp, udp, serial, log, listen, socketcan
- Required
- Related: host, port, path, file

### `enabled`

Whether it is opened.

A connection that is off is not opened.

- Type: true or false
- Default: true

### `priority`

Lower is preferred.

When several connections give the same value, one that is not late is used before a late one, then the one with the lowest number.

- Type: whole number, 1 to 1000
- Default: 100

### `format`

What the lines or frames that arrive are.

Says how the lines or frames that arrive are decoded, and so what can be written back. nmea0183 is sentences; ydraw, actisense and ikonvert are the NMEA 2000 lines of a gateway; candump is a log; actisense-binary is Actisense's binary frames.

- Type: one of nmea0183, ydraw, actisense, ikonvert, candump, actisense-binary
- Default: nmea0183
- Related: course_output, alert_output

### `late`

How many seconds late its data is known to be.

Tells the engine that this data is old when it arrives, so that its age is right. A connection with any lateness ranks after every one with none, whatever the priority. Larger counts its data as older.

- Type: whole number, 0 to 600
- Default: 0

### `late_from_tags`

Whether the time in a line's tag block says how late it is.

For a feed that puts its own time before each sentence. Once satellite time has confirmed the date, such a line is as old as that time says, instead of the late figure. Turn it on only for a sender whose clock is right. The connection ranks after every live one.

- Type: true or false
- Default: false
- Related: late

## output

### `course_output`

What of the active course to write to it.

Writes the active course to this connection, so that an autopilot or display can follow it. Off unless listed. It applies to tcp, serial, udp, listen and socketcan. Sentences take sentence names; socketcan, and format actisense-binary or ydraw on tcp and serial, take xte, navigation and route.

- Type: at most 16 texts, each matching `^(apb|rmb|xte|bod|bearing|waypoint|navigation|route)$`
- Not stated: nothing of the course is written
- Related: course_bearings, send_to

### `course_bearings`

with course_output: the reference of the bearings that can say only one; magnetic when absent.

Chooses magnetic or true for the written sentences that can carry only one reference.

- Type: text matching `^(magnetic|true)$`
- Default: magnetic
- Related: course_output

### `relay`

Measured values of other connections to pass on to it.

Passes measured values of other connections on to this one. A value is never written back where it came from. It applies to tcp, serial, udp, listen and socketcan; only what the connection can carry is taken. The kind engine passes engine bus values to NMEA 2000 connections.

- Type: at most 16 texts, each matching `^(position|cog-sog|heading|depth|speed|wind|water-temperature|rudder|engine)$`
- Not stated: nothing is passed on
- Related: send_to

### `alert_output`

What to write alerts to it as.

Writes the engine's alerts to this connection in these forms. It applies to tcp, serial, udp and listen, not socketcan. alr and alf are sentences; alert needs format actisense-binary on tcp or serial.

- Type: at most 16 texts, each matching `^(alr|alf|alert)$`
- Not stated: no alert is written
- Related: send_to

## transducers

### `transducer.type`

The type letter of the group.

The type letter of the XDR group that names the transducer.

- Type: text matching `^.$`
- Required
- Related: transducer.name, transducer.path

### `transducer.name`

Its name exactly; it may be empty.

The transducer's name as the sentence has it, which may be empty.

- Type: text matching `^.*$`
- Required
- Related: transducer.type, transducer.path

### `transducer.path`

The path of what it measures.

What the transducer measures, so that its value is used under that path.

- Type: text matching `^.+$`
- Required
- Related: transducer.type, transducer.name
