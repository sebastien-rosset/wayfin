# SPEC-0094: NMEA 2000 inside NMEA 0183 sentences (`$MXPGN`, `$PCDIN`)

- **Charter job:** navigate, monitor
- **Issue:** part of #82
- **Builds on:** SPEC-0024 (frames), SPEC-0051 (receiving a line), SPEC-0064 (NMEA 2000 to the store),
  SPEC-0065 (gateway connections)

## User story

As a sailor with a multiplexer that sends my NMEA 2000 instruments over the same NMEA 0183 connection as
everything else (ShipModul MiniPlex `$MXPGN`, SeaSmart `$PCDIN`), I want their values without setting
anything up.

## Behaviour

On an NMEA 0183 connection, a `$MXPGN` or `$PCDIN` sentence is read as the NMEA 2000 traffic it carries and
gives what a gateway line of that traffic would, from the sources `nmea2000:<connection>:...`. A tag block
before it changes nothing.

- `$MXPGN,<PGN>,<attribute>,<data>*<checksum>` carries **one CAN frame**. The attribute word is, from the
  top bit: sent (1 bit), priority (3), number of data bytes (4), address (8), which is the sender of a
  received frame. The data is written **last byte first**. Fast packets are put together from their frames.
- `$PCDIN,<PGN>,<time>,<source>,<data>*<checksum>` carries **one whole message**, its data in order, at most
  223 bytes, so the sentence may be longer than an NMEA 0183 one. The time is not used.

## Acceptance criteria

1. An `$MXPGN` frame gives its identifier and its data in wire order; a fast packet of several gives one
   message; a sent frame gives nothing.
2. A `$PCDIN` sentence of up to 223 data bytes gives its message.
3. A wrong checksum, field, length or count is refused as invalid, and nothing panics (fuzz target
   `n2k_wrapped`).
4. On an NMEA 0183 connection both give the values, AIS targets, courses and address claims that the same
   traffic gives on a gateway connection, beside the NMEA 0183 sentences.
5. A MiniPlex's own recording gives the position that its NMEA 0183 sentences give.

## Sources

- `$MXPGN`: canboatjs 3.20.0 (`stringMsg.js`, Apache-2.0) for the fields; the byte order is that of the
  MiniPlex-3 recording of canboat in `third-party-data/nmea2000` (SPEC-0064 recordings), read beside its
  own RMC.
- `$PCDIN`: canboatjs 3.20.0 and canboat's `seasmart.in` test.

## Out of scope

- `$PSMD` and other multiplexer sentences (#82); sending either sentence (#74).

## Decisions

1. **Byte order of `$MXPGN`.** Last byte first, as the recording of a real MiniPlex-3 shows: read that way it
   gives the position of the boat in its own NMEA 0183 log. The alternative is in order, as canboatjs reads
   it unless told otherwise and as canboat's `actisense-mxpgn.in` is written. Recommended: last byte first,
   the only one backed by a device's own recording. Cost if wrong for some source: its values are nonsense,
   mostly out of range.
2. **On without a setting.** The sentences say what they are. The alternative is a setting per connection,
   which nobody would know to turn on. Cost if wrong: a user who receives the same instruments both ways
   sees two sources; at equal priority and rank NMEA 2000 comes first (SPEC-0169).
3. **What the sentences leave out.** `$PCDIN` carries no priority or destination: it is read as priority 6,
   the usual one for device information, sent to everybody. An `$MXPGN` frame of an addressed group has no
   destination in its attribute word: it is read as sent to everybody too. The alternative is to refuse
   those, which loses address claims. Cost if wrong: a message meant for one device is read by us as well.
