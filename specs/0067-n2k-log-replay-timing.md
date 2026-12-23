# SPEC-0067: Replaying an NMEA 2000 gateway log at its recorded speed

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023
- **Issue:** #248
- **Builds on:** SPEC-0020 (log replay), SPEC-0024 (gateway lines)

## User story

As a skipper or a developer with a recorded gateway log, I want it replayed at the speed it was recorded, so
that values arrive as they did on board and are not shown as stale.

## Rules

`Timeline` places a gateway line by its own time: a Yacht Devices RAW line (received or transmitted) and an
Actisense N2K ASCII line by their time of day, an iKonvert `!PDGY` message by its timer. Only a line that its
parser accepts has a time. Lines with an NMEA 0183 tag-block time are placed as before (SPEC-0020).

- The first timed line follows the line before it by the default gap; later ones keep their distances from it.
- A clock that wraps (midnight; the iKonvert timer at 100 000 s) goes on.
- A step back of up to 60 s is held at the previous offset and counted in `time_regressions`.
- A step of more than 60 s, forward or back, is a change of the clock, not a pause: the line follows the one
  before by the default gap and later ones keep their distances from it.
- A change from one kind of time to another (tag block, time of day, timer) starts afresh the same way.
- A line with no time follows the one before by the default gap.

## Acceptance criteria

1. **Given** Yacht Devices, Actisense or iKonvert lines, **then** their offsets are the differences of their
   times.
2. **Given** times that cross midnight, or an iKonvert timer that wraps, **then** the offsets go on rising by the
   difference; a line from just before the wrap that comes after it is held.
3. **Given** a step of more than 60 s, or a change of the kind of time, **then** the replay does not wait for
   it.
4. **Given** a small step back, **then** the line is held and counted; offsets never go down.
5. **Given** any bytes, **then** placing lines never panics (the `replay_log` fuzz target).
6. **Given** a log without gateway lines, **then** nothing changes (the tests of SPEC-0020 pass unchanged).

## Decisions

Merging accepts them.

1. **A step of more than 60 s is not waited for.** A Yacht Devices gateway's time of day starts from power-on and
   jumps when it gets the time from the bus (SPEC-0025, Decision 3); waiting for that jump would stall a replay
   for hours. Cost: a real pause longer than a minute in a gateway log is skipped. An NMEA 0183 tag-block time is
   absolute and keeps its pauses.
2. **The format is recognised line by line, not taken from the connection.** `log:` and `log+ydraw:` time lines
   alike, and no interface changes.

## Out of scope

- Seeking and changing the speed of a replay: #122.
- Binary gateway logs: #82.

## Sources

The line formats are those of SPEC-0024, from the manufacturers' public pages.
