# SPEC-0145: Sending the active course

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (outputs to the boat's networks), ADR-0014, ADR-0032

## User story

As a sailor with a waypoint active, I want the app to tell my autopilot where it is, how far off the leg
we are and which way to steer, and to tell me at once when it can no longer do so.

## Coverage goal

The engine computes what is said, part of #150: from the active course (SPEC-0143), through the output
guard (SPEC-0022), to a connection (SPEC-0144). Switching it on from a client, and keeping that setting,
is the next step: until then only tests can switch it on, so nothing is sent by the app.

## The sentences

| Chosen as | Sentence | Carries |
| --- | --- | --- |
| APB | APB | cross-track error, side to steer, leg bearing, bearing to the point (also as heading to steer), arrival |
| RMB | RMB | cross-track error, the point and its position, range, bearing, closing speed, arrival |
| XTE | XTE | cross-track error and side |
| BOD | BOD | bearing of the leg |
| bearing | BWR on a rhumb line leg, BWC on a great circle leg | the point, its position, bearing and distance |
| waypoint | WPL | the point and its name, when it has one |

All bearings are true. The closing speed is left out when the speed or course over ground is older than
2 s. "Arrived" is what the course says, circle or line, and is set on both arrival flags of APB. Names are cut to 6 characters that a sentence can hold.

## Acceptance criteria

1. **Given** no connection chosen, **then** nothing is produced and no alert is raised.
2. **Given** a chosen connection and an active course with a fresh position, **then** each chosen sentence is
   produced with the values of the course, at most once a second (the waypoint once in 10 s).
3. **Given** a leg of the other method, **then** BWC and BWR are exchanged, and the one not used raises no
   caution.
4. **Given** no course, or the skipper stops it, **then** nothing is produced and no alert is raised.
5. **Given** a course restored from an earlier run, **then** nothing is produced until the skipper does
   something to the course (ADR-0032).
6. **Given** a position that is older than 2 s or gone, **then** nothing is produced and the caution
   `output.stopped` is raised once. When the position is back, sentences resume at once; the caution ends
   when nothing has been wrong for 11 s.
7. **Given** any connection that plays a log, **then** nothing is produced and the caution is raised. A
   course that was active while a log played is not sent until the skipper touches it, and the caution
   stays until then.
8. **Given** a sentence that could not be handed to the connection or written, **then** the caution is
   raised, and it ends only after 11 s without a failure. Criterion 13 is the exception.
9. **Given** a connection that is not a TCP client, a serial port, or (SPEC-0157) a UDP connection with a
   destination or a TCP server, carrying NMEA 0183, **then** it cannot be chosen.
12. **Given** the chosen connection is removed, or opened anew, **then** nothing is sent, also not to a
    connection that takes its number, and the caution stays until a connection is chosen again.
10. **Given** a chosen connection, **then** a course received on it is not taken (SPEC-0069).
11. **Given** a waypoint name with characters a sentence cannot hold, or longer than 6, **then** the sentence
    is still sent, with the name cleaned and cut.
13. **Given** a chosen connection that is being opened for the first time (it has neither connected nor
    failed; a TCP server is open once it listens), **then** a sentence that is due within 1 s of the start of the open is left out and raises no
    caution. One due later, or after the open failed, is as in criterion 8.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One connection.** A sentence cannot be copied (SPEC-0144) and the guard counts per sentence kind.
   Alternative: a guard for each connection, for two autopilots. Trade-off: more state for a rare boat.
   Cost if wrong: a list where there is an option.
2. **After a restart nothing is sent until the course is touched.** ADR-0032 asks for confirmation; any
   course operation is it. Alternative: a separate confirm operation with a button. It can be added with
   the settings. No caution is raised, as nothing was being sent in this run. A course that a replayed
   log could have moved waits in the same way, with the caution. Cost if wrong: an operation.
3. **Any log connection stops the output.** A replayed position must never steer. Alternative: track which
   connection each position came from. Trade-off: a skipper who replays a log next to live GPS loses the
   output, against a replay reaching the helm. Cost if wrong: one condition.
4. **True bearings only, and heading to steer is the bearing to the point.** The autopilot corrects with
   the cross-track error. Alternative: magnetic, which needs the variation and a setting. Cost if wrong:
   an autopilot that wants magnetic ignores or misreads it: to check on real hardware before release.
5. **Names are cut to 6 characters**, the longest with which RMB and BWC always fit in 80 (SPEC-0022,
   Decision 4). No origin name is sent. Cost if wrong: a number.
6. **One caution for all sentences**, `output.stopped`, which ends after 11 s without anything wrong, so
   that a poor position source or a dead cable does not raise it again and again (11 s is longer than the
   10 s between two waypoints). Cost if wrong: an alert kind and a number.

## Design

No UI. `engine`: `inputs::course_output` (pure: course, age and time in; sentences and the caution out);
`Pipeline::set_course_output`, `take_output` and `output_unsent`; `Inputs` hands the sentences to the
connection after each tick and reports failures back.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 to 12 | `engine::inputs::course_output::tests` |
| 7 to 9 | also `engine::inputs::connections_tests` |
| 13 | `engine::inputs::connections_tests::tests` |

## Out of scope

- Settings, client operations and the choice of connection by the user: #150.
- UDP and TCP server connections (SPEC-0157) and NMEA 2000 output.
- Bounding what TCP holds back: #536, to be done before the output can be switched on.
