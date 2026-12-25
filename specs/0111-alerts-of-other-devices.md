# SPEC-0111: Alerts that other devices raise

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0027
- **Issue:** #367
- **Builds on:** SPEC-0018 (ALR), SPEC-0043 and 0050 (alert PGNs), SPEC-0099 to 0101

## User story

As a skipper, I want the alarms of my sounder, autopilot and engine panel in the same list as the engine's,
so that there is one place to look.

## Behaviour

The engine takes NMEA 0183 `ALR` and NMEA 2000 126983 (state) with 126985 (text). Kind `device.alert`,
origin the device and its own number.

| | ALR | 126983 |
| --- | --- | --- |
| Identity | connection, talker, alarm number | the device's NAME and the alert's system, sub-system, instance, index and number |
| Raised when | threshold exceeded | state active, silenced, acknowledged or awaiting acknowledge |
| Ends when | threshold not exceeded | state normal or disabled |
| Priority | alarm | from its alert type |
| Text | the description | 126985's, when it arrives |

- The sender's state is what the alert shows. The priority never changes with time (SPEC-0100).
- A repeat updates the alert and raises nothing new. A test alert (126983 trigger *test*) raises nothing.
- **Losing the device is not an end:** after its connection drops, or 60 s with nothing from it, the condition
  is *unknown*.
- Acknowledging in the engine does not acknowledge the device's alert, and nothing is sent. That the device
  says it is acknowledged is shown as a value, and takes no alert out of our list.
- Text is kept to 200 characters, without control characters.
- **A renamed device** (an address claim): what it raised is *unknown*, and ends when a device of the
  same connection says the same alert of the same data source. A dropped connection ends nothing.
- Only alert messages count towards the 60 s. A text alone does not make an unknown alert active.
- At the limit, the oldest alert that is unknown and acknowledged gives way. A full alert list is a
  notice too.
- One device holds at most 32 live alerts; more are counted and reported in a notice, so that one faulty
  device cannot fill the list.

`ACK` carries nothing to show and stays ignored.

## Acceptance criteria

For each of ALR and 126983:

1. **Given** an active alert, **then** one `device.alert` with the device, number, priority and text.
2. **Given** the same again, **then** no new alert; a changed text updates it.
3. **Given** its end, **then** the condition ends; unacknowledged, it stays.
4. **Given** the device falls silent, **then** the condition is unknown; heard again, active.
5. **Given** an engine acknowledgement, **then** nothing is sent and a repeat does not undo it.

And:

6. **Given** 126985 before or after 126983, **then** the alert has the text.
7. **Given** a test trigger, or an ALR with no alarm number or state, **then** nothing is raised.
8. **Given** 40 alerts from one device, **then** 32 and a notice.
9. **Given** any text, **then** what is kept has no control character and at most 200 characters.
10. **Given** a replayed log with both protocols, **then** the alerts above.

11. **Given** a connection that dropped, **then** nothing another device says ends its alerts.
12. **Given** a renamed device that says its alert again, **then** one live alert.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 9 | `navcore::device_alerts::tests` | unit, manual clock |
| 1, 6, 10 | `engine` pipeline tests | replay |

The decoders have their fuzz targets (SPEC-0018, 0043, 0050); the mapping from them gets one if it parses
anything itself.

## Out of scope

- **Signal K `notifications.*`:** the engine reads no Signal K input yet, so there is nothing to take them
  from: #70. That part of #367 stays open.
- Answering a device (126984, `ACK`): #368, #74.
- Configuration, thresholds and values of an alert (126986 to 126988): #426.
- Engine status words: #340 (SPEC-0112). DSC: #287.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One kind, `device.alert`, with the device's own number in its identity.** Alternative: a kind for each
   sort of alarm, which needs a table of every vendor's numbers. Cost if wrong: a client cannot act on the
   sort of alarm, only on priority and device.
2. **An ALR is an alarm.** It states no priority. Alternative: warning. Cost if wrong: a loud minor fault.
3. **60 s of silence makes it unknown.** Devices repeat alerts every few seconds to every minute. Cost if
   wrong: an alert shown as unknown while its device is fine.
4. **A device's acknowledgement does not acknowledge ours.** The crew at the chart may not have seen it.
   Cost if wrong: one more acknowledgement.
