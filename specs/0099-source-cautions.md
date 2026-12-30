# SPEC-0099: The alert manager, and cautions when a source is lost

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (who may acknowledge), ADR-0013 (failover raises a caution), ADR-0027
- **Issue:** #127 (the alert model; all alert issues are listed in #373)
- **Builds on:** SPEC-0006 (the store and its `SourceChanged` events), SPEC-0063, SPEC-0082

## User story

As a skipper, I want to be told when the boat's data changes sender or stops, so that I do not steer by a GPS or
a log that I think is another one.

## Behaviour

A module `navcore::alerts` holds the alerts, with the model of #127 for every producer. It takes what
producers say and a time, and reads no clock of its own. The first producer is the store, through its
`SourceChanged` events.

**An alert** has:

| Field | Meaning |
| --- | --- |
| id | stable for the life of the alert, the same on replay |
| kind | stable code of the condition, here `source.replaced` and `source.lost` |
| subject | what it is about: own vessel, a source, a target, a device or engine instance, an output |
| origin | the producer in the engine, or the device that raised it with its own identifier |
| priority | emergency, alarm, warning or caution |
| condition | active, ended or unknown (the producer's input is stale or lost) |
| details | typed SI values, a position, and a sender's text, each if it has one |
| times | raised, last changed, ended |
| acknowledgement | by whom and when |

Kind, subject and origin identify a live alert: a producer that reports the same three again updates it and
adds none.

**Life.** A producer only says what is true: raise, update, end or unknown. It never acknowledges or removes.
`acknowledge(id, actor, time)` takes the name of the person or client; nothing in the engine calls it by
itself, and which client may call it is the user's policy (ADR-0003, #317). An alert is removed when its
condition has ended **and** it has been acknowledged. One that ended unacknowledged stays, and if its
condition comes back it is the same alert, returned. Unknown is never treated as ended.

**Transitions.** Every change is an event with a sequence number and the alert as it then was: raised, updated,
acknowledged, condition unknown, condition ended, returned, removed. Events are in the order of the changes.
Silencing and escalation add theirs (#365).

**Source cautions.** Both are cautions. The subject is the lost source and the origin is the store.

| Event of a key of the own vessel | Kind |
| --- | --- |
| reason `Timeout` or `NoValidData`, every such value of the source to another | `source.replaced` |
| reason `Timeout` or `NoValidData`, any of them to none | `source.lost` |

The details are the keys, each with the source that serves it now, if any; this is kept current while the
condition is active. The events of one source in the same
tick make one alert, so that a GPS that stops gives one caution and not one for its position, speed and
course. A later event of the same kind and source adds its keys; a key that is new to an acknowledged alert takes the
acknowledgement away, so that the crew sees it. `Failback`, `Selected`, `Followed` and
`Reconfigured` raise nothing. A source whose name starts with `derived:` raises nothing: its inputs raise
their own. A value that follows the position reports `Followed` even when its own source failed (SPEC-0063),
so such an event raises nothing but is named in the caution of its source, if the same tick raises one. An alert
that returns names only the values lost then. The condition **ends** when the lost source is selected again for one of its keys, or a connection
change removes it, or when it has **recovered**: for every value of the caution, it has given good data with
no gap longer than the value's timeout for the value's failback time, whether or not the store selects it. The
store reports that as a source event of its own, when the source recovers a value, and it names every value
recovered so far, so that all of a caution's values can be seen to be back at once. A source that an NMEA 2000 address claim renames (SPEC-0081) counts as removed: it raises
nothing. The store never says unknown.

**Limits.** At most 256 alerts. When full, the oldest ended one goes, else the oldest acknowledged caution,
else one that is less urgent than the new one: of the least urgent priority there is, an acknowledged one
before one that nobody has taken, then the oldest. An alert never goes for one of its own priority or a
less urgent one. If none can go, the new one is refused and counted, and `engine-api` gives the count
beside the alerts, so that a client can tell that there is more than it sees. The count is of refusals: a
condition that keeps being said and keeps finding no room counts each time. An alert that goes is reported
as removed. At most 1024 transitions
wait to be taken; older ones are dropped and counted, as the store does with its events.

**Engine.** The pipeline gives the manager the store's events of each tick. Readers get the alerts as an
immutable list published like the store's snapshot, and the transitions in order.

## Acceptance criteria

1. **Given** two sources of the position and the preferred one goes silent, **then** one caution is raised that
   names the lost source and the new one, and it can be acknowledged once; a second acknowledgement changes
   nothing and says so.
2. **Given** the only source of a key sends no valid data, **then** one caution says that it is lost.
3. **Given** one source of position, speed and course that goes silent, **then** there is one alert with the
   three keys, also when speed and course follow the position.
4. **Given** the source is selected again, **then** the condition ends: an acknowledged alert is removed, an
   unacknowledged one stays marked as ended, and is the same alert if the source is lost again.
5. **Given** an address claim that renames a source, or a failback, a first selection, a followed or reconfigured change, or a lost derived source,
   **then** nothing is raised.
6. **Given** more conditions than the limit, **then** the rule above holds and refusals are counted.
7. **Given** a replay with the same events and times, **then** the same alerts with the same ids.
8. **Given** a failover, an acknowledgement and the source's return, **then** the transitions are raised,
   acknowledged, condition ended and removed, in that order with rising sequence numbers.
9. **Given** a producer that says unknown, **then** the condition is unknown, the alert is not removed even when
   acknowledged, and a later raise of the same three makes it active again.
10. A property test: no sequence of producer calls and acknowledgements panics or exceeds a limit.
11. **Given** a lost source that is heard again and is not selected, because the crew now prefers the
    replacement, **when** it has given each of its values for the failback time, **then** the condition ends;
    one value still missing, or a gap, and it does not.
12. **Given** a full list with no ended alert and no acknowledged caution, **when** a more urgent alert is
    raised, **then** the least urgent one goes, an acknowledged one first, then the oldest, and the new one is
    in the list; **when** none is less urgent, **then** it is refused.
13. **Given** a refused alert, **then** a client of `engine-api` reads how many were refused.
14. **Given** a lost source that was dropped from a key to make room for another (SPEC-0082), **when** it is
    heard again, **then** it is still the lost one for that key, and its recovery is told as in criterion 11.

## Budgets

No new entry. The manager does work only when there is an event or a request.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 9 | `navcore::alerts::tests` | unit, manual clock |
| 1 end to end | `engine::inputs::tests` | unit |
| 10 | `navcore::alerts::tests` | property |
| 11 | `navcore::store::tests`, `navcore::alerts::tests` | unit, manual clock |

## Out of scope

Silencing and escalation (#365); actions and delivery, with or without a screen (#314); `engine-api`
operations (#366, #317); screens; alarms of other devices and of engines (#340), stale-value warnings and
collision alarms (#252), and the other producers listed in #373; recording alerts (#346).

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
3. **An ended, unacknowledged caution stays, and returns as itself** (#127). Alternative: remove it when the source returns. Trade-off: a
   flapping GPS leaves a trail to clear, against the crew never learning of a dropout at night. Recommendation:
   keep it.
4. **256 alerts.** Well above what one boat raises, and small. Cost if wrong: one constant.
5. **Acknowledgement is not authorised here.** The manager records who; #317 decides who may. Cost if wrong: a
   client that can reach the manager can acknowledge. No client can today.

6. **A received course is treated like any value.** A plotter that cancels a route, or a pilot sender that
   stops saying a course, gives "lost" (`navigation.courseRhumbline`, SPEC-0069). Alternative: leave the course
   out, which spares a caution in normal use and also says nothing when the plotter dies on a leg.
   Recommendation: keep it until a screen shows how often it happens. Cost if wrong: a needless caution.
7. **A value that stops while its sentence goes on** (the differential age, say) is also "lost" for that source.
   Alternative: raise only for chosen quantities, which needs a list that this spec does not have. Recommendation:
   keep the plain rule; the details name the value. Cost if wrong: cautions that read as worse than they are.
8. **A new value takes the acknowledgement away.** Alternative: keep it, which hides the loss of a position
   behind an earlier minor one. Recommendation: take it away. Cost if wrong: one more acknowledgement.
9. **A source that has recovered ends its caution even when it is not selected** (#374). It must pass the
   failback time that selecting it again would need. Alternative: end it as soon as the source is heard once,
   which a flapping source would end and raise over and over. Cost if wrong: a caution that stays a few
   seconds longer than it need.
10. **1024 transitions wait at most**, the store's limit for its events, and four for each possible alert. Older
   ones are dropped and counted; the list of alerts stays right.

## Sources

ADR-0013 and ADR-0003; `docs/plan.md`, the section on alarms (one alert manager with alarm, warning and caution).
