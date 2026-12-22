# SPEC-0050: NMEA 2000: typed decoders for the alert PGNs

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew which alerts the boat's devices have raised, I want the state of an alert, the
answer someone gave to it, its configuration and the thresholds and values it was raised for as plain values, so
that an alert list can show whether an alert is active, silenced or acknowledged, who acknowledged it, and never
shows a state, a time or a level the sender did not give as if it were zero.

## Coverage goal

Part of #81, fourteenth group: the alert PGNs other than the text (126985, typed by SPEC-0043).

| PGN | Name | Value |
|---|---|---|
| 126983 | Alert (fast packet) | `Alert` |
| 126984 | Alert response (fast packet) | `AlertResponse` |
| 126986 | Alert configuration (fast packet) | `AlertConfiguration` |
| 126987 | Alert threshold (fast packet) | `AlertThreshold` |
| 126988 | Alert value (fast packet) | `AlertValue` |

Reading an alert, a response or a configuration starts nothing. Raising, silencing, acknowledging and escalating
an alert belong to the alert manager, and nothing here sends a message or reaches an alarm output, an autopilot or
a command (the safety rules): these are values read from the bus.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the five numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **The alert's identity.** Every one of the five has `id: AlertId { alert_type, category, system, sub_system,
   alert_id, data_source, data_source_instance, data_source_index, occurrence }`, the nine fields that 126985
   already has (SPEC-0043): `alert_type` an `AlertType` and `category` an `AlertCategory` (a code outside the
   table is `None`), the system, sub-system, instance, index and occurrence as numbers as sent, `alert_id` a `u16`,
   `data_source` the ISO NAME as one little-endian `u64` and `None` when all 64 bits are ones.
3. **126983.** `Alert { id, temporary_silenced, acknowledged, escalated, silence_supported, acknowledge_supported,
   escalation_supported, acknowledge_source, trigger, threshold_status, priority, state }`: the six flags are
   `Option<bool>` (0 no, 1 yes); `acknowledge_source` an ISO NAME as for the data source; `trigger` an
   `AlertTrigger` (0 manual, 1 auto, 2 test, 3 disabled); `threshold_status` an `AlertThresholdStatus` (0 normal, 1
   threshold exceeded, 2 extreme threshold exceeded, 3 low threshold exceeded, 4 acknowledged, 5 awaiting
   acknowledge); `priority` as sent; `state` an `AlertState` (0 disabled, 1 normal, 2 active, 3 silenced, 4
   acknowledged, 5 awaiting acknowledge). A code outside a table is `None`.
4. **126984.** `AlertResponse { id, acknowledge_source, command }`: `command` an `AlertResponseCommand` (0
   acknowledge, 1 temporary silence, 2 test command off, 3 test command on), `None` for any other. A response is a
   value that was sent by someone; decoding it does not apply it.
5. **126986.** `AlertConfiguration { id, control, user_defined_assignment, reactivation_period,
   temporary_silence_period, escalation_period }`: all as sent (Decision 3).
6. **126987.** `AlertThreshold { id, parameter_count, parameters }`: `parameter_count` as sent; `parameters` one
   `ThresholdParameter { number, trigger_method, data_format, level }` for each repetition that is in the payload,
   in order, and no more than the sender's count (`pgn::decode`, SPEC-0027 Decision 4: the count, the payload and
   255 bound it; a repetition that the payload cuts is not returned; an unknown count is the number that fits);
   `level` the 64 bits as one `u64` as sent, whose meaning is the data format's (Decision 2).
7. **126988.** `AlertValue { id, parameter_count, values }`: `values` one `ValueParameter { number, data_format,
   data }` for each repetition in the payload, `data` as `level` above.
8. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero, never the last value. A 64-bit value has no unknown value in the database,
   so only a payload that ends before it makes it `None`.
9. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
   (`pgn::definitions`), not from a second copy of it.
10. The `n2k_typed` fuzz target covers the five numbers: a repeated list is never longer than the payload,
    and no `AlertState` or other code is outside its table.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The database marks all five as incomplete, and they are typed anyway.** The vendored canboat 9.2.0 says
   "Complete: false" for each (missing: some fields, field lengths, resolution, interval), the same as for 126985,
   which SPEC-0043 typed. What is listed is read; what the database does not list (units, meaning of the data
   format) is not guessed. Alternative: wait for a complete definition or for a captured log. Trade-off: an alert
   list is wanted for the Monitor job now, and the typed values are only as exact as their layout, which the
   tests pin; a wrong layout shows as `None` or a wrong number, never as an alarm, because nothing here acts.
   Recommendation: type them, say so in the doc comments, and revisit when a log is available. Cost if wrong: a
   layout change in a generated table and the tests that build from it.
2. **A threshold level and a value are `u64` as sent, with their data format beside them.** The database gives a
   64-bit number and a one-byte "data format" and does not say what the formats are. Alternative: guess that format
   0 is an integer, 1 a float and so on. Trade-off: a guess shows a wrong level; as sent, a consumer that knows the
   format of a device can read it, and none is misled. Recommendation: as sent. Cost if wrong: a typed enum of
   formats once one is documented (an API addition, not a break).
3. **The periods and the control fields are numbers as sent, without units.** The database lists
   `reactivationPeriod`, `temporarySilencePeriod` and `escalationPeriod` with a resolution of 1 and no unit, and
   `alertControl` and `userDefinedAlertAssignment` with no table. Alternative: call them seconds. Trade-off: a wrong
   unit is wrong by a factor; as sent it is a number a head cannot misuse. Recommendation: as sent. Cost if wrong:
   a unit in a doc comment and a `Duration`.
4. **The identity is one shared struct (`AlertId`)** and not nine fields in five structs. `AlertText` keeps its
   nine fields (SPEC-0043 is merged); changing it is not part of this item. Alternative: change `AlertText` too.
   Trade-off: an API break for a pure tidy-up. Recommendation: leave it, and open no issue for it. Cost if wrong: a
   later refactor.
5. **Five PGNs in one pull request**, all of one family with one identity. Cost if wrong: split it.

## Design

No UI. `ingest::n2k::typed::alerts`, re-exported from `ingest::n2k::typed`: `AlertId`, `Alert`, `AlertState`,
`AlertTrigger`, `AlertThresholdStatus`, `AlertResponse`, `AlertResponseCommand`, `AlertConfiguration`,
`AlertThreshold`, `ThresholdParameter`, `AlertValue`, `ValueParameter` and one function per PGN.
`AlertType` and `AlertCategory` stay in `texts` (SPEC-0043); the ISO NAME reader of `texts` becomes visible to the
sibling module.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/alerts/tests.rs`: a payload built with `pgn::definitions` for each PGN; every code of the lookups and
the codes beyond them; every field's unknown, out-of-range and reserved values; the repeated sets with zero, one and
several repetitions and with a cut payload; short payloads; a loop over the five numbers for panics.

## Corrections to the red tests

The red tests of `alerts/tests.rs` had one wrong assertion, found in green: the response test required special
values in the two fields of 126984 that have none in the database (an ISO NAME and a 2-bit lookup). It now asserts
that they have none, so a database that adds one fails the test, and the all-ones name has its own test.

## Changes to existing tests

Two lists of numbers that must stay untyped named alert PGNs, which are typed now; neither test loses an assertion
about a number that is still untyped:

- `typed/texts/tests.rs`, `each_number_gives_its_own_variant_and_the_others_are_not_changed`: the loop over
  126983, 126984, 126986, 126987 and 126988 takes 130060 and 130061 in their place.
- `typed/control/tests.rs`, `only_the_number_itself_is_typed`: 126983 is replaced by 130060.

## Out of scope

- Raising, silencing, acknowledging or escalating an alert, and any message that does so: the alert manager.
- What the data formats of a threshold and a value mean (Decision 2), and the units of the periods (Decision 3):
  the database does not say, and no standard is read (ADR-0026).
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 126983, 126984, 126986, 126987 and 126988 and the lookup
tables `ALERT_TYPE`, `ALERT_CATEGORY`, `ALERT_TRIGGER_CONDITION`, `ALERT_THRESHOLD_STATUS`, `ALERT_STATE`,
`ALERT_RESPONSE_COMMAND` and `YES_NO_1BIT` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or
copied.
