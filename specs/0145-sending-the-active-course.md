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

All bearings are true. Names are cut to 6 characters that a sentence can hold.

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
   `output.stopped` is raised once; when the position is back, sentences resume and the caution ends.
7. **Given** any connection that plays a log, **then** nothing is produced and the caution is raised.
8. **Given** a sentence that could not be handed to the connection or written, **then** the caution is raised,
   and it ends only after 5 s without a failure.
9. **Given** a connection that carries NMEA 2000 gateway messages, or one that is not there, **then** it
   cannot be chosen.
10. **Given** a chosen connection, **then** a course received on it is not taken (SPEC-0069).
11. **Given** a waypoint name with characters a sentence cannot hold, or longer than 6, **then** the sentence
    is still sent, with the name cleaned and cut.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One connection.** A sentence cannot be copied (SPEC-0144) and the guard counts per sentence kind.
   Alternative: a guard for each connection, for two autopilots. Trade-off: more state for a rare boat.
   Cost if wrong: a list where there is an option.
2. **After a restart nothing is sent until the course is touched.** ADR-0032 asks for confirmation; any
   course operation is it. Alternative: a separate confirm operation with a button. It can be added with
   the settings. No caution is raised, as nothing was being sent in this run. Cost if wrong: an operation.
3. **Any log connection stops the output.** A replayed position must never steer. Alternative: track which
   connection each position came from. Trade-off: a skipper who replays a log next to live GPS loses the
   output, against a replay reaching the helm. Cost if wrong: one condition.
4. **True bearings only, and heading to steer is the bearing to the point.** The autopilot corrects with
   the cross-track error. Alternative: magnetic, which needs the variation and a setting. Cost if wrong:
   an autopilot that wants magnetic ignores or misreads it: to check on real hardware before release.
5. **Names are cut to 6 characters**, the longest with which RMB and BWC always fit in 80 (SPEC-0022,
   Decision 4). No origin name is sent. Cost if wrong: a number.
6. **One caution for all sentences**, `output.stopped`. A failed write holds it for 5 s (the watchdog of
   the guard), so that it does not come and go every second. Cost if wrong: an alert kind.

## Design

No UI. `engine`: `inputs::course_output` (pure: course, age and time in; sentences and the caution out);
`Pipeline::set_course_output`, `take_output` and `output_unsent`; `Inputs` hands the sentences to the
connection after each tick and reports failures back.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 to 7, 9 to 11 | `engine::inputs::course_output::tests` |
| 8 | the same, and `engine::inputs::connections_tests` |

## Out of scope

- Settings, client operations and the choice of connection by the user: #150.
- UDP and TCP server connections (#535) and NMEA 2000 output.
- Bounding what TCP holds back: #536, to be done before the output can be switched on.
