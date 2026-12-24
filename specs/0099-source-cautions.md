# SPEC-0099: The alert manager, and cautions when a source is lost

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may acknowledge), ADR-0013 (failover raises a caution), ADR-0027
- **Issue:** #127
- **Builds on:** SPEC-0006 (the store and its `SourceChanged` events), SPEC-0063, SPEC-0082

## User story

As a skipper, I want to be told when the boat's data changes sender or stops, so that I do not steer by a GPS or
a log that I think is another one.

## Behaviour

A module `navcore::alerts` holds the alerts. It takes the store's `SourceChanged` events and a time, and reads
no clock of its own.

An **alert** has an id, a priority (`Alarm`, `Warning` or `Caution`), a condition, the time it was raised, the
time the condition ended if it has, and who acknowledged it and when. This spec raises cautions only.

**Conditions.** One condition for each pair of a lost source and what happened to it:

| Event of a key of the own vessel | Condition |
| --- | --- |
| reason `Timeout` or `NoValidData`, to another source | the source was replaced |
| reason `Timeout` or `NoValidData`, to none | the source was lost with nothing to replace it |

The events of one source in the same tick make one alert that lists their keys, so that a GPS that stops gives
one caution and not one for its position, speed and course. A later event of the same source adds its keys to
the alert while its condition lasts. `Failback`, `Selected`, `Followed` and `Reconfigured` raise nothing. A
source whose name starts with `derived:` raises nothing: its inputs raise their own.

**Life.** An alert is **active** until it is acknowledged, then **acknowledged**. Its condition **ends** when the
lost source is selected again for one of its keys, or a connection change removes it. An alert that has ended
and been acknowledged is removed. One that ended unacknowledged stays, marked as ended, so that the crew sees
what happened. A condition that comes back after its alert ended raises a new alert.

**Limits.** At most 256 alerts; when full, the oldest ended one goes, else the oldest acknowledged caution, else
the new one is refused and counted.

**Acknowledging.** `acknowledge(id, actor, time)` takes the name of the person or client. Nothing in the engine
calls it by itself. Which client may call it is the user's policy (ADR-0003), checked at the API boundary
(#317) and not here.

**Engine.** The pipeline gives the manager the events of each tick. Readers get the alerts as an immutable list
published like the store's snapshot.

## Acceptance criteria

1. **Given** two sources of the position and the preferred one goes silent, **then** one caution is raised that
   names the lost source and the new one, and it can be acknowledged once; a second acknowledgement changes
   nothing and says so.
2. **Given** the only source of a key sends no valid data, **then** one caution says that it is lost.
3. **Given** one source of position, speed and course that goes silent, **then** there is one alert with the
   three keys.
4. **Given** the source is selected again, **then** the condition ends: an acknowledged alert is removed, an
   unacknowledged one stays marked as ended.
5. **Given** a failback, a first selection, a followed or reconfigured change, or a lost derived source,
   **then** nothing is raised.
6. **Given** more conditions than the limit, **then** the rule above holds and refusals are counted.
7. **Given** a replay with the same events and times, **then** the same alerts with the same ids.
8. A property test: no sequence of events and acknowledgements panics or exceeds the limit.

## Budgets

No new entry. The manager does work only when there is an event or a request.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `navcore::alerts::tests` | unit, manual clock |
| 1 end to end | `engine::inputs::tests` | unit |
| 8 | `navcore::alerts::tests` | property |

## Out of scope

Sound, silencing and escalation, and delivery without a screen (#314); the screen (with its own spec);
`engine-api` operations (#309, #317); alarms of other devices (`ALR`, `ACK`, DSC) and of engines (#340);
stale-value warnings for a single value; collision alarms (#252); recording acknowledgements (ADR-0016).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One alert per lost source, not per value.** Alternative: one per key, which is simpler and says exactly
   what failed, at the price of about ten cautions when a GPS stops. Recommendation: per source. A source is
   named by connection, talker and sentence today, so a receiver that sends GGA and RMC can still give two;
   grouping by device would need the store to name devices in its events. Cost if wrong: the alert's identity
   changes.
2. **A lost source with no replacement is a caution too**, not a warning. ADR-0013 names failover only.
   Alternative: a warning for position and depth, where losing the value matters more. Recommendation: caution
   now; priority by quantity comes with the safety settings. Cost if wrong: an understated loss of position.
3. **An ended, unacknowledged caution stays.** Alternative: remove it when the source returns. Trade-off: a
   flapping GPS leaves a trail to clear, against the crew never learning of a dropout at night. Recommendation:
   keep it.
4. **256 alerts.** Well above what one boat raises, and small. Cost if wrong: one constant.
5. **Acknowledgement is not authorised here.** The manager records who; #317 decides who may. Cost if wrong: a
   client that can reach the manager can acknowledge. No client can today.

## Sources

ADR-0013 and ADR-0003; `docs/plan.md`, the section on alarms (one alert manager with alarm, warning and caution).
