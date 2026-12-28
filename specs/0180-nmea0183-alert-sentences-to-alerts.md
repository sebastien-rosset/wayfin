# SPEC-0180: Alerts from ALF, ALC and ALA

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0027
- **Issue:** #459 (part of #373)
- **Builds on:** SPEC-0111 (alerts of other devices), SPEC-0119 (decoding)

## User story

As a skipper whose radar, AIS or GNSS reports its alarms with the newer alert sentences, I want them in the
same list as every other alarm, so that none is missed because of the sentence it came in.

## Behaviour

The sentences become alerts of other devices (`device.alert`, SPEC-0111). The device is the connection and
talker. All of SPEC-0111 applies: silence for 60 s makes an alert unknown, the limits, text cleaning,
renaming and acknowledgement.

| | ALF | ALA |
| --- | --- | --- |
| Identity | device, manufacturer, alert identifier, instance | device, system, subsystem, instance, alarm type |
| Raised when | state `V`, `S`, `A` or `O` | condition present and not `N` |
| Ends when | state `U` or `N` | condition `N` |
| Acknowledged by the device | state `A` or `O` | acknowledge state `A` |
| Priority | `E` emergency, `A` alarm, `W` warning, `C` caution; absent is alarm | alarm (none is stated) |
| Text | the alert text | the message |

**Two-sentence ALF.** The first sentence raises the alert at once with the text it has. The second is matched
to it by device, message identifier and alert identifier, and replaces the text with both parts joined. It
changes nothing else: its own empty priority and state are ignored. Matching comes before the check for a missing
state. A second sentence with no first, or one that arrives more than 3 s after it, is dropped.
At most 8 first sentences wait on a connection.

**ALC** lists what a device still has. It counts as hearing the alerts it lists, and only those, so one that it
leaves out becomes unknown after 60 s unless something else is heard. It raises nothing and ends nothing: its
entries carry no priority or state. (An ALF or ALR of the same device still counts for all its alerts, as
SPEC-0111 says.)

**ARC, ACN, ACK** are not used. Nothing is ever sent (#368).

An ALF with no alert identifier or no state, and an ALA with no alarm type or condition, raise nothing.

## Acceptance criteria

1. **Given** an ALF in state `V`, **then** one `device.alert` with its device, number, priority and text.
2. **Given** the same again, **then** no new alert; **given** state `A`, the alert shows the device's
   acknowledgement and stays unacknowledged in the engine.
3. **Given** state `N` or `U`, **then** the condition ends.
4. **Given** each priority letter and none, **then** the priority of the table.
5. **Given** a two-sentence ALF, **then** the alert is there after the first and has the whole text after the
   second. **Given** only the second, nothing is raised.
6. **Given** two ALF alerts that differ only in manufacturer or instance, **then** two alerts.
7. **Given** 60 s with nothing from the device, **then** unknown; **given** ALCs that list it, not; **given** ALCs that
   leave it out and nothing else, unknown.
8. **Given** an ALA with condition `H`, **then** an alarm; with `N`, it ends; repeated, one alert.
9. **Given** ARC or ACN, **then** no alert changes and nothing is written to any connection.
10. **Given** a replayed log with ALF, ALC and ALA, **then** the alerts above.
11. **Given** any sequence of these sentences, **then** nothing panics and the waiting list stays bounded. A first
    half sent again takes the place of the one that waits, and a second joins only the first of its own device,
    message identifier and alert.

## Design

No UI. All in `ingest` plus the existing alert path; `engine-api` does not change.

- `ingest::receive::Sentences` gains arms for `Alf`, `Alc` and `Ala` beside `Alr`, each giving
  `Received::Alert(DeviceReport)`. ALC gives a new `DeviceSays::Listed` for each entry.
- `about` of the report is `alf:<manufacturer>:<instance>` or `ala:<system>:<subsystem>:<instance>`; `number`
  is the alert identifier or alarm type.
- A small bounded joiner in `ingest::nmea0183` holds first sentences of a pair, with time as an argument.
- `navcore::device_alerts` takes `Listed`: it refreshes that one alert, if followed, and no other.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6, 8, 9 | `ingest::receive::tests::alerts` | unit |
| 2, 3, 7 | `navcore::device_alerts::tests` | unit, manual clock |
| 10 | `engine` pipeline tests | replay |
| 11 | the `receive` fuzz target | fuzz |

## Out of scope

- Answering or acknowledging a device (ACN, PGN 126984): #368.
- AKD: #467. Alert configuration and values over NMEA 2000: #426.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The same alarm sent as ALR and as ALF is two alerts.** Their numbers are not the same numbering, so
   matching them would be guesswork. Alternative: drop ALR from a talker that also sends ALF, which would
   lose alarms of a device that sends some only as ALR. Cost if wrong: one alarm to acknowledge twice.
2. **ALC ends nothing.** Alternative: end an alert that a complete list leaves out. A lost list sentence
   would then clear a live alarm. Cost if wrong: an alert whose ending ALF was lost is shown as unknown until a
   person deals with it.
3. **An ALA condition other than `N` is active.** Only `N` and `H` are documented. Cost if wrong: an alarm
   that should not have been raised.
4. **The first half of a long text raises at once.** Alternative: wait for both, which delays or loses an
   alarm when the second is lost.

## Sources

go-nmea 1.11.0 (MIT): `alf.go` (state and priority letters), `ala.go` (condition and acknowledge letters).
No GPL code was read.
