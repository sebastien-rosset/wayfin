# SPEC-0238: Replaying a log beside the live engine

- **Charter job:** Review, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0016, ADR-0035, ADR-0014, ADR-0003
- **Issues:** #123
- **Builds on:** SPEC-0021 (log replay), SPEC-0067 (gateway logs), SPEC-0234 (values to watches)

## User story

As a skipper, I want to play a log of a cruise or a race while the boat goes on being watched and
recorded, so that I can look at what happened without losing or confusing what is happening now.

## A replay instance

A replay instance is an engine of its own, with its own data store, clock and state. It is read
through `engine-api` as the live engine is. An application may run it in the same process as the live
one or in another.

It is started with a log file and the boat's data directory. It reads from the boat what says how to
understand and show the data: the settings, the magnetic models, the time zones and the charts. It
reads nothing else into the replay and writes nothing to the boat's directory.

It has one input, the log, and no output: none of the boat's connections is opened, nothing is relayed,
no alarm or course output is written, no action of an alert is run and no recording is made. This is
by how it is built, not by a setting that a document could change.

## Time

The instance's clock runs at the speed of the replay, and stands while the replay is paused. Values
age by this clock, so a paused replay keeps the values of the moment it stopped, and a fast one does not
call old values fresh.

## Acceptance criteria

1. **Given** a log, **then** a replay instance reads it, and what it read is served through `engine-api`.
2. **Given** a client of `engine-api`, **then** it can ask whether the instance is a replay: a replay
   instance says so for as long as it runs, the live engine never does.
3. **Given** a replay that has ended or been closed, **then** every file of the boat's data directory is
   as it was, and no file is added to it.
4. **Given** a boat whose directory asks for connections, outputs, recording or actions, **then** a replay
   instance opens, writes and runs none of them.
5. **Given** a live engine and a replay instance in one process, **then** neither reads a value, an alert or
   a course of the other.
6. **Given** a speed, **then** the log is played that many times as fast as it was recorded, and ages and
   alert times count in the log's time.
7. **Given** a pause, **then** no line is read and no value ages until the replay is resumed.
8. **Given** the end of the log, **then** the instance stays, holds its last state as if paused, and says
   that the replay has ended.
9. **Given** the command-line head and a log, **then** it replays the log with a given speed, and sends it to
   watches as replayed values when the boat's settings ask for `send` (SPEC-0234).
10. **Given** any bytes as a log, **then** nothing panics.
11. **Given** a log whose lines carry no time of their own but whose sentences say one (RMC and ZDA; in
    NMEA 2000, PGN 126992 and 129029), **then** the replay keeps those intervals, and the lines between
    two times are spread evenly between them. A step back, or forward by more than 60 s, is not waited
    for, as in SPEC-0067; where no next time comes, lines are the default gap apart.

## Budgets

None in `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `engine` `tests/replay.rs` | replay |
| 6 to 8 | `engine` `tests/replay.rs`, `transport::clock::tests` | replay |
| 9 | `cli` `tests/binary.rs` (sending to watches comes with SPEC-0234) | replay |
| 10 | the `replay_log` fuzz target of SPEC-0020 | property |
| 11 | `transport::file::tests` | unit |

## Out of scope

- Seeking and stepping through a log, and a time index: #122, #123.
- Replaying from the value history instead of a log: #123.
- Screens, tabs and canvases that show a replay: #123 and later UI issues.
- Simulation with the autopilot and alarm outputs recorded instead of sent: #123.

## Decisions

Merging accepts them.

1. **A replay is a separate engine instance**, not a mode of the live one (the maintainer, 2026-12-30).
   A flag on the live engine would have to be honoured by every part that acts.
2. **It takes a log file.** Recordings the engine made (SPEC-0095) are logs, gzip included. Replaying the
   value history is another source, later.
3. **State it needs while running is kept apart and removed with it** (alerts, a course set during the
   replay). A review starts the same every time. Cost: what a crew sets during a review is gone after it.
4. **The boat's settings are read once, at the start.** A change made during a replay is not followed.
5. **Today's `log` connection stays.** It feeds the live engine, which is how a boat without instruments
   tests its setup. Watches get its values marked (SPEC-0234).
