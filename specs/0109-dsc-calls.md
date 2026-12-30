# SPEC-0109: A received DSC call reaches the crew

- **Charter job:** Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (the engine decides what a call raises), ADR-0027
- **Issue:** #287
- **Builds on:** SPEC-0034, 0078 (DSC, DSE and pairing), SPEC-0099 to 0101, SPEC-0104, SPEC-0114 (`end_alert`)

## User story

As a skipper whose VHF hears a distress call, I want the plotter to tell me who, where and what at once,
and to keep telling me until I deal with it.

## Behaviour

The engine runs one `DscAssembler` for each connection and gives its events to the alerts. Origin `dsc`,
subject the MMSI in distress (for a distress call or relay), else the caller. A relay or
acknowledgement that names nobody in distress is *unknown, relayed by* its sender.

| Call | Kind | Priority | Ends when |
| --- | --- | --- | --- |
| distress alert, distress relay, distress acknowledgement | `dsc.distress` | emergency | a person ends it (`end_alert`), or it is cancelled |
| category urgency | `dsc.urgency` | warning | it is acknowledged |
| category safety | `dsc.safety` | caution | it is acknowledged |
| routine and others | none | | |

A **repeat** updates the alert and raises nothing more. A **cancel** by the vessel in distress itself (its
distress alert naming itself, or its own distress acknowledgement) ends the condition; an unacknowledged
alert stays. Another station's call cancels nothing, as no field of the sentence says so.

After a person **ends** a distress, repeats that add nothing (nature, time, position) stay quiet for 10
minutes from that end; then it is raised again. A call that names no vessel is never quiet. A distress
call with **another nature** sounds again although acknowledged. A distress **relay or acknowledgement** with no
alert yet raises one: we may have missed the first call.

The call is raised at once. The **expansion** updates the position when it arrives, and the alert says when
one was expected and did not come.

**Datum.** A position in another datum than WGS 84 can be some hundred metres from where it is drawn.
When the expansion names such a datum (SPEC-0089, code 01), the call says which: WGS 72, or another.
The position is given as sent, not converted (#473). The mark goes with the position: a repeat that does
not move the position keeps it.

**What a client reads.** The alert's details gain `call`: format, category, nature, the caller, the MMSI in
distress, the position and time as sent, whether it is a relay, an acknowledgement or cancelled, and the
expansion state (none, waiting, added, missing). The position of the alert is the call's. The command-line
tool prints it, so a client with no screen gets call and alert.

## Acceptance criteria

1. **Given** a distress alert, **then** one emergency with the MMSI, nature, position and time; a repeat adds none.
2. **Given** then its DSE, **then** the position is the finer one and the state is *added*.
3. **Given** a call expecting an expansion that never comes, **then** the alert is there at once and, after 3 s,
   says *missing*.
4. **Given** a self-cancel, **then** the condition ends and an unacknowledged alert stays, marked cancelled.
5. **Given** a cancel with no alert, **then** nothing is raised.
6. **Given** a relay or acknowledgement for a call not heard, **then** an emergency is raised.
7. **Given** an urgency and a safety call, **then** a warning and a caution; acknowledged, each is gone.
8. **Given** a routine call, **then** nothing.
9. **Given** a call with no position, or no MMSI, **then** it still raises.
10. **Given** a flood of calls from many MMSIs, **then** the manager's limit applies and a distress is not
    refused while a caution or an ended alert can make room.
11. **Given** a replayed log of a distress call, its expansion and its cancel, **then** the above, and the tool
    prints it.
12. **Given** an expansion that names a datum other than WGS 84, **then** the call says WGS 72 or another
    datum, also after a repeat of the call, and the command-line tool prints it beside the position.
13. **Given** an expansion that names WGS 84 or no datum, **then** the call has no mark.

12. **Given** a distress a person ended, **then** repeats and bare relays are quiet for 10 minutes, and
    after that it is active again with the position known before.
13. **Given** an acknowledged distress and a call of the same vessel with another nature, **then** it is
    unacknowledged again.
14. **Given** a list full of cautions, **then** an emergency takes the oldest one's place.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 9 | `navcore::dsc_calls::tests` | unit, manual clock |
| 10 | `navcore::alerts::tests` | unit |
| 1 to 3, 11 | `engine` pipeline tests, `crates/cli/tests/binary.rs` | replay, integration |

The DSC decoder and assembler have their fuzz targets (SPEC-0034, 0078).

## Out of scope

- DSC over NMEA 2000 (PGN 129808): #420.
- Sending a DSC call or acknowledgement; screens.
- A log of routine calls, and keeping calls over a restart: #403.
- Keeping the datum mark on a relayed call: #931.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The call travels in the alert's details**, not in a list of its own. Alternative: a calls list in
   `engine-api`; more to build, and routine calls are not wanted yet. Cost if wrong: an API change.
2. **Urgency and safety calls are over once acknowledged**: nothing says when they end. Alternative: end after
   a time, which can remove one nobody saw. Cost if wrong: one rule.
3. **A relay or acknowledgement alone raises an emergency.** Alternative: only the original alert. Cost if
   wrong: an emergency for a distress already handled by others.
4. **An ended distress is heard again after 10 minutes.** Alternative: quiet for as long as it repeats;
   that can silence a casualty that still calls. Cost if wrong: the crew ends it more than once.
5. **An emergency takes the place of a caution nobody has seen** when the list is full. Alternative:
   refuse the distress. Cost if wrong: a source caution is lost.
6. **A distress acknowledgement does not end ours.** A shore station answering does not mean the casualty is
   safe or that we have no duty. Cost if wrong: the crew ends it by hand.
