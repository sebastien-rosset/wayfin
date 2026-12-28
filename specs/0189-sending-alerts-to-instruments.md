# SPEC-0189: Sending alerts to the boat's instruments

- **Charter job:** Monitor, Anchor, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (outputs), ADR-0003
- **Issue:** part of #368
- **Builds on:** SPEC-0099 and SPEC-0100 (alerts), SPEC-0144 (writing), SPEC-0147 (switching on per
  connection), SPEC-0149 and SPEC-0151 (NMEA 2000 writing)

## User story

As a sailor in the cockpit or a bunk, I want the app's anchor, collision and man overboard alarms to reach
the instruments and buzzers on the boat, so that I hear them where I am and not only at the computer.

## Coverage goal

All of #368. This spec sends. Taking an instrument's answer and Signal K notifications stay in #368.

## The field

A connection document gets `alert_output`, a list. Absent or empty, the default, sends nothing.

| Connection | Names | What is written |
| --- | --- | --- |
| NMEA 0183 (tcp, serial, udp with `send_to`, listen) | `alr`, `alf` | ALR sentences, ALF sentences |
| `format = "actisense-binary"` | `alert` | PGN 126983 (state) with 126985 (text) |

## Behaviour

**Which alerts.** Those the engine raised itself, or a client raised through it (man overboard), of
priority emergency, alarm or warning. Cautions are not sent. An alert of another device (`device.alert`)
is never sent.

**What they say.** The priority, a number that stays the alert's while it lives, whether the condition is
active or over, whether it is acknowledged or silenced (where the format can say so), and a short English
text made by the engine from the kind and subject. An alert whose condition is unknown is sent as active.
Nothing says that the app takes an answer.

**When.** At once when an alert is raised or changes, and every 10 s while it lives. The end of the
condition is sent at once and again 10 s later.

**Faults.** A failed write or a connection that cannot be opened raises the caution `output.stopped`.
Nothing is sent from a replayed log.

**Not delivery.** Writing to a wire does not show that anything sounded, so it does not count for
`alert.undelivered` (SPEC-0101).

## Acceptance criteria

Not implemented: #368

1. **Given** no `alert_output`, **then** nothing is written for any alert.
2. **Given** `alr`, `alf` or `alert` and a raised alarm, **then** it is written within 1 s, and our own
   decoder reads it as an alert with the same priority (where the format has one), state and text.
3. **Given** it is acknowledged or silenced, **then** the next report says so where the format can, and
   otherwise still says active.
4. **Given** its condition ends, **then** the format's end is written twice, 10 s apart, and nothing more.
5. **Given** it lives for 60 s with no change, **then** a report was written at least every 10 s.
6. **Given** an unknown condition, **then** it is still written as active.
7. **Given** a caution, or a `device.alert`, **then** nothing is written.
8. **Given** two live alerts, **then** their numbers differ, and each keeps its number.
9. **Given** what was written comes back on an input, **then** no alert is raised from it and nothing more
   is written because of it.
10. **Given** a failed write, **then** `output.stopped` is raised once and ends when writing works again.
11. **Given** a replayed log, **then** nothing is written.
12. **Given** `alert_output` on a connection that cannot carry it, or another name, **then** the document
    is refused with a message naming the field.
13. **Given** a text that is too long for a sentence or message, or has characters it cannot carry,
    **then** it is shortened or those characters are replaced, and the alert is still written.
14. No alert makes a writer panic (fuzz target `alert_output`).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Emergency, alarm and warning, not caution.** Alternative: the user lists priorities for each
   connection. Cautions are things to know, such as a change of source, and would make instruments beep
   often. Cost if wrong: a second field.
2. **The user names the format.** Which instruments read ALR, ALF or 126983 is not established in any
   source we may use, and none has been tried. Alternative: send all of them, which risks two alarms for one
   alert. Cost if wrong: an alarm that no instrument shows, so no instrument is claimed to work until tried.
3. **Alerts of other devices are not sent on.** ADR-0013 rule 7 lists the records that may be relayed, and
   alerts are not among them. Alternative: amend the ADR to pass a sounder's alarm from one network to
   another. Cost if wrong: an alarm heard only on its own network, as today.
4. **Send only.** An answer from a device would acknowledge an alarm, which the user's policy must grant
   (#317). Alternative: take any answer. Trade-off: the crew acknowledges twice, against a device silencing
   an alarm that nobody granted. Cost if wrong: one more acknowledgement.
5. **Every 10 s.** Our own reader calls a device's alert unknown after 60 s of silence (SPEC-0111), so
   several lost reports are tolerated. At most 256 alerts live at once. Cost if wrong: a number.
6. **Also for NMEA 2000 through an Actisense gateway only.** It is the one gateway the engine writes
   messages to (#74). Cost: none more when another is added.

## Design

No UI (#620 is the screen for switching outputs). `ingest`: ALR and ALF encoders and the messages' values,
behind the output guard. `engine`: the field, and the sender from alert transitions and the published list.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 2, 3, 13 | `ingest::output::alerts::tests` |
| 1, 4 to 11 | `engine::inputs::alert_output::tests`, manual clock |
| 12 | `engine::inputs::documents::tests` |
| 14 | `crates/ingest/fuzz/fuzz_targets/alert_output.rs` |

## Out of scope

- Answers from instruments (126984, `ACK`, `ACN`): #368, after #317.
- Signal K `notifications.*`: #368.
- Switching `alert_output` through `engine-api`: #150.
- Other NMEA 2000 gateways: #74.
