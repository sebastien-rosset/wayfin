# SPEC-0100: Silencing and escalating alerts

- **Charter job:** Navigate, Anchor, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may silence), ADR-0027
- **Issue:** #365
- **Builds on:** SPEC-0099 (the alert manager)

## User story

As a skipper, I want to quieten an alert while I deal with it and to be told again, more urgently, if nobody
takes it, so that noise does not make me dismiss it and a missed warning is not forgotten.

## Behaviour

`navcore::alerts` gains two things. Both work on time that is passed in: `tick(now)` does what is due, and a
replay with the same calls gives the same transitions.

**An alert** also has:

| Field | Meaning |
| --- | --- |
| silence | by whom, when and until when, while it lasts |
| escalated | when its priority last went up while it was live, if it did |

**Silencing** is not an acknowledgement: the alert stays unacknowledged and its condition is untouched.
`silence(id, actor, time)` lasts 30 s unless the user set another time, for every priority. Silencing again starts it again. An alert that
is acknowledged or has ended is refused. A silence is over when its time is up, and at once when the alert is
acknowledged, its condition ends, it escalates, or the SPEC-0099 rule takes an acknowledgement away (a new
value in a source caution). A silence whose time is up, or that escalation or a new value cancels, is a
transition `silence ended`; acknowledgement and the end of the condition already have their own.

**Escalation** by time: a **warning** of the engine's own producers that stays unacknowledged for 5 minutes,
or the time the user set, becomes an **alarm**. The time counts from when it became a warning (raised, returned, or changed by its
producer), and silencing does not stop them. A condition that is unknown counts as live. Cautions, alarms and emergencies do not change with time.
An alert whose origin is a device keeps the priority that the device gives it.

**Escalation by the producer:** a raise with a higher priority than the alert has escalates it, whoever the
origin is.

Either way the alert gets the new priority and the time in `escalated`, loses its acknowledgement and its
silence, and is reported as `escalated`. An escalation by time holds: a later raise of the same live alert
with the old priority does not lower it. A lower priority than the producer's last one lowers the alert and
keeps its acknowledgement. An alert that ends keeps its priority; if it returns, it starts again with the
producer's.

**The user's times.** Both are settings in `alarm.toml`, followed while the engine runs, as the limits of
SPEC-0108 are. A value outside its range, or a file that cannot be read, leaves the one in force.

| Setting | Says | Default | Range |
| --- | --- | --- | --- |
| `alarm.silence` | how long a silence lasts | 30 s | 10 to 120 s |
| `alarm.escalation` | how long a warning waits to be acknowledged | 300 s | 60 to 300 s |

A silence that has begun keeps its end. A warning that is already waiting is judged by the time in force,
counted from when it became a warning.

**Transitions.** SPEC-0099's list gains `silenced`, `silence ended` and `escalated`.

**Engine.** The pipeline ticks the manager on each of its ticks, after the store's events, and passes
`silence` through as it does `acknowledge`.

## Acceptance criteria

1. **Given** an unacknowledged alarm, **when** it is silenced and 30 s pass, **then** it is silenced until
   then and not after, stays active and unacknowledged, and the transitions are `silenced`, `silence ended`.
2. **Given** an acknowledged, ended or unknown id, **when** it is silenced, **then** nothing changes and the
   caller is told why.
3. **Given** a silenced alert, **when** it is acknowledged or its condition ends, **then** it has no silence
   and no `silence ended` follows.
4. **Given** an engine warning left unacknowledged for 5 minutes, **then** it is an alarm with one
   `escalated` transition, also when it was silenced meanwhile, and the silence is gone.
5. **Given** a warning acknowledged in time, a caution, or a device's warning, **when** an hour passes,
   **then** the priority is unchanged.
6. **Given** an acknowledged warning, **when** its producer raises it as an alarm, **then** it is escalated and
   unacknowledged; a later raise as a warning lowers it and changes no acknowledgement.
7. **Given** an escalated-by-time alert, **when** its producer raises it again as a warning, **then** it stays
   an alarm; after it ends and returns it is a warning with a new 5 minutes.
8. **Given** a silenced source caution, **when** a new value is added to it, **then** the silence ends.
9. **Given** the same calls and ticks twice, **then** the same alerts and transitions.
10. The property test of SPEC-0099 also covers silencing and ticks.
11. **Given** a caution that its producer makes a warning later, **then** its 5 minutes start then.
12. **Given** times the user set, **then** a silence and an escalation take them, also for a warning that was
    already waiting.
13. **Given** a time outside its range, **then** it is refused with a notice and the one in force stays.
14. **Given** `alarm.toml` of a running engine, **then** a client's silence lasts as long as it says.

## Budgets

No new entry. A tick looks at no more than 256 alerts.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 9, 11 | `navcore::alerts::tests` | unit, manual clock |
| 1 through the pipeline | `engine::inputs::tests` | unit |
| 10 | `navcore::alerts::tests` | property |

## Out of scope

Sounds, repeats and telling other places about an unacknowledged alarm (#314); `engine-api` operations (#366)
and who may call them (#317); a device's own silence and escalation
flags (#367).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only warnings escalate with time, to alarm.** Alternative: an unacknowledged alarm becomes an emergency.
   But emergency means danger to life, and an alarm is already the loudest a condition can be without it;
   reaching a crew that does not answer is delivery (#314). Cost if wrong: an alarm that nobody takes stays an
   alarm.
2. **A device's alerts do not escalate in the engine.** Alternative: escalate them like the engine's own,
   which catches an ignored instrument warning but shows a priority that the device does not. Recommendation:
   show the device's (#367). Cost if wrong: a device warning that is never taken stays a warning.
3. **30 s of silence, for every priority.** IMO MSC.302(87) 7.3.5 has an unacknowledged alarm sound again
   after 30 s; using it for warnings and emergencies too is this spec's choice. Alternative: minutes, which is kinder at anchor at night and lets a real alarm stay quiet that long.
   Recommendation: 30 s by default. Cost if wrong: a crew that silences again and again.
4. **5 minutes to escalate**, the longest that MSC.302(87) 7.6.2 allows. Alternative: shorter for a short
   crew. Cost if wrong: one constant.
5. **A producer's higher priority always takes the acknowledgement away.** Alternative: keep it, which hides
   that things got worse. Cost if wrong: one more acknowledgement.

## Sources

IMO MSC.302(87), bridge alert management, 7.3.5 and 7.6.2; `docs/plan.md`, the section on alarms;
`crates/navcore/CLAUDE.md`.
