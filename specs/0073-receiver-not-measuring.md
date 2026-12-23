# SPEC-0073: A receiver that says it is not measuring withholds its other sentences

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper, I want no position, speed or course on the screen from a GPS that says in one sentence that it is
simulating, estimating or has no fix, so that a sentence which does not say so is never read as a live one.

## Coverage goal

SPEC-0031 judges each sentence alone (its Decision 8). A simulator that marks its GGA as simulated and also
sends an RMC or a GLL without a mode field (before NMEA 2.3) had its position selected from those, and so had a
receiver whose GGA says `no GPS` beside a valid RMC (#174).

## Rules

- A GGA of quality 0 (no fix), 6 (estimated), 7 (manual) or 8 (simulator) says that its **talker** on its
  **connection** is not measuring. A GGA with any other quality, or none, ends that for its talker. An empty or
  unknown quality says nothing about the other sentences (some receivers send 3 or 9 with a good fix).
- While any talker of a connection is not measuring, the **measured paths** get "no valid data" from every
  sentence of that connection but a GGA, whatever it says: `navigation.position`, `navigation.speedOverGround`,
  `navigation.courseOverGroundTrue`, `navigation.courseOverGroundMagnetic` and
  `navigation.gnss.antennaAltitude`. A GGA judges itself (SPEC-0031).
- When a talker begins not to be measuring, the sources of the connection that have given a measured path get
  "no valid data" at once, so that a value received just before the GGA is not left on the screen. This
  includes the GGA of another talker, which its next good GGA restores.
- A talker that has sent no GGA for **30 s** is no longer held to what its last one said.
- At most 32 talkers and 64 sources are remembered on a connection; the one heard longest ago makes room.
- Nothing else changes: other paths of the sentence, other connections (so the position moves to a second
  receiver, SPEC-0006), and `navigation.gnss.methodQuality`, which the GGA wins by rank (SPEC-0053).

## Acceptance criteria

One connection, `gps1`, unless said. "Withheld" means "no valid data" on the measured paths.

1. **Given** a GGA of quality 8, **when** an RMC and a GLL without a mode and a VTG follow, **then** all their
   measured values are withheld. The same for the qualities 0, 6 and 7.
2. **Given** an RMC, then a GGA of quality 8, **then** the GGA's entries also withhold the RMC's source, and a
   store built by `store_config` has no live position after that GGA.
3. **Given** a GGA of quality 8 and then one of quality 1, 2, 3, 4, 5, 9 or none, **then** the next RMC is used.
4. **Given** a GGA of quality none, 3 or 9 alone, **then** the RMC is used.
5. **Given** a GGA of quality 0 and no further GGA, **then** an RMC 30 s later is withheld and one after that is used.
6. **Given** `GPGGA` of quality 0 and `GNGGA` of quality 1, **then** the `GNGGA` position is used and every RMC is
   withheld; when the `GPGGA` says 1, the RMC is used.
7. **Given** two connections, **then** what one says does not touch the other's sentences, and the store's
   position moves to the second.
8. **Given** a withheld RMC, **then** its paths that are not measured (variation, date and time) are as without
   the GGA.
9. **Given** any sentences at any times, **then** nothing panics and no more is remembered than the limits
   (property test).

## Design

No UI. `ingest::mapping::fix::Measuring` holds the state of one connection and filters the entries of
`entries`; `ingest::receive::Sentences`, which is already one for each connection, owns it. The store does not
change. NMEA 2000 is not touched: its messages carry their own method of the fix.

## Budgets

None. The state is looked up once for each sentence.

## Changes to merged specs

SPEC-0031 Decision 8 points here.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The connection is judged, not the talker alone.** A simulator or receiver often sends `GPGGA` with `GNRMC`.
   Alternative: only the sentences of the same talker, which keeps a good second receiver behind one multiplexer
   but lets the mixed talkers through. Cost if wrong: behind a multiplexer, one receiver without a fix hides the
   RMC, GLL, GNS and VTG of the other (its GGA still counts); put the good one on its own connection.
2. **Only the four qualities that say so.** Alternative: every quality that does not give a live position. That
   would drop the RMC of receivers that send 3 or 9 in a GGA. Cost if wrong: one list.
3. **30 s.** GGA is usually sent once a second, and some loggers every 5 or 10 s. Alternative: the 5 s of the
   position, which would let a slow simulator's RMC through between its GGAs. The cost is that a receiver which
   stops sending GGA after a "no fix" gets its position back only after 30 s. Cost if wrong: one number.
4. **32 talkers and 64 sources.** A receiver takes about nine of the sources (two a sentence for RMC, GLL, VTG,
   GGA and GNS), so 64 is room for seven talkers on a connection. Past that the one heard longest ago is not
   taken back and lives until its timeout (5 or 10 s). Cost if wrong: two numbers.
5. **In `ingest`, not the store.** The rule reads a sentence, and the store knows none. Cost if wrong: moving
   one type.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 9 | `ingest::mapping::fix::tests` | unit, property, store |
| wiring | `ingest::mapping::fix::tests::the_lines_of_a_connection_are_filtered` | unit |

## Out of scope

- A quality in the store for estimated, manual and simulated data, and showing it: #266.
- The received course (SPEC-0069): RMB, APB, XTE and the like from the same receiver still give the other
  device's cross-track error, range and bearing, which come from its position: #266.
- A mode letter of `E`, `M` or `S` on an RMC, GLL or VTG withholding the other sentences: the same issue.
