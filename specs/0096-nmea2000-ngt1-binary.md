# SPEC-0096: The binary stream of the Actisense NGT-1 gateway

- **Charter job:** navigate, monitor
- **Issue:** part of #82
- **Builds on:** SPEC-0025 (gateway lines to messages), SPEC-0065 (the engine reads gateways)

## User story

As a sailor with an Actisense NGT-1 (or a gateway that speaks its protocol) between my NMEA 2000 bus and the
boat computer, I want the engine to read it as it comes, without a converter program in between.

## Behaviour

A connection may say `format = "actisense-binary"` (named `ngt1` until SPEC-0107, which also reads the
newer binary frames). Its stream is binary frames:

`DLE STX <command> <length> <body> <checksum> DLE ETX`

with `DLE` = `0x10`, `STX` = `0x02`, `ETX` = `0x03`. A `0x10` between the two marks is sent twice. The
command, the length, the body and the checksum add up to zero modulo 256; the length counts the body.

Command `0x93` is a received message: priority, PGN (3 bytes, low first), destination, source, a time
(4 bytes, not used), the number of data bytes (at most 223) and the data. A destination of 255 is everybody.
It gives what the same message on a line gateway gives. Every other command is the gateway talking about
itself and gives nothing.

Bytes outside a frame are skipped, so reading may start anywhere in a stream. A frame cut by the start of
another is dropped, and so is one longer than the framer's limit.

The kind `log` does not take this format: a recorded file is replayed line by line. The connection is only
read: the gateway is not told to pass every message, so it passes those of its own list.

## Acceptance criteria

1. The framer gives each frame once, with doubled `0x10` undone, however the bytes are cut into chunks; noise,
   a cut frame, a bad escape and an over-long frame are dropped and the next frame is read.
2. A `0x93` frame gives its message. Another command gives nothing and is counted as status, or as
   transmitted for `0x94`.
3. A wrong checksum, length or field is invalid, and nothing panics (fuzz target `n2k_stream`).
4. A recording of a real NGT-1's serial output gives positions.
5. `format = "actisense-binary"` parses for `tcp`, `udp`, `serial` and `listen`, and is refused for `log` with a
   message that names the field. The engine reads a connection of this format.

## Sources

canboat (Apache-2.0), `actisense-serial/actisense-serial.c` and `actisense.h`; the recording of an NGT-1 in
go-nmea-client (Apache-2.0), in `third-party-data/nmea2000`.

## Out of scope

Telling the gateway to pass every message, sending, the newer BST formats (`0x95`, `0xD0`), Actisense `.ebl`
logs and replaying binary files (#82).

## Decisions

1. **The name `ngt1`.** The format is that gateway's. The alternative is `actisense-binary`, which would also
   suggest the newer binary formats of the same maker, which are not read. Recommended: `ngt1`. Cost if
   wrong: a user of another gateway that speaks this protocol does not guess the name.
2. **The gateway keeps its own message list.** Passing every message means writing to the device, which the
   engine does not do yet (#74). The alternative is to send that one command on opening a serial connection,
   which would be the engine's first write to a device and needs its own rules. Recommended: read only. Cost:
   some PGNs may not arrive until the list is widened with the maker's tool.
