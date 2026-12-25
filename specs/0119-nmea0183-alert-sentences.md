# SPEC-0119: NMEA 0183: alert sentences (ALF, ALC, ARC, ACN, ALA)

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper whose radar, GNSS and other bridge equipment report their alerts over NMEA 0183, I want those
sentences read, so that the application can later show them beside its own alerts.

## Coverage goal

Part of #80. SPEC-0018 left these out because no public source had been read; go-nmea now gives one for each.
AKD still has none and stays on #80.

## Acceptance criteria

1. **Given** an ALF of 13 fields or more, **then** the total (1 to 2), sentence number (0 to 2), the sequential
   message identifier (0 to 9), time, category (A, B, C), priority (emergency `E`, alarm `A`, warning `W`,
   caution `C`), state (`A`, `S`, `O`, `U`, `V`, `N`), manufacturer code, alert identifier, instance, revision
   counter (1 to 99), escalation counter (0 to 9) and text are read, each absent when empty. Commas in the text
   are kept.
2. **Given** an ALC, **then** the total and sentence number (1 to 16), message identifier (0 to 99), entry count
   and that many entries of manufacturer, identifier, instance and revision are read. A field count that does
   not match the entry count is `FieldCount`.
3. **Given** an ARC of five fields, **then** the time, manufacturer, identifier, instance and the refused command
   (acknowledge `A`, request `Q`, transfer `O`, silence `S`) are read.
4. **Given** an ACN of six fields, **then** the same are read, and the sentence status flag as text.
5. **Given** an ALA of eight fields or more, **then** the time, system and subsystem indicators, instance
   (0 to 99), type (0 to 999), condition and acknowledge state as sent, and the message are read.
6. **Given** a category, priority, state or command letter that is not listed, **then** `InvalidIndicator`.
7. **Given** an alert identifier above 99999, or any other number outside its range, **then** `OutOfRange`.
8. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all five.

## Decisions

1. **Unknown letters reject the sentence**, as elsewhere in the decoder.
2. **ALF sentences are not assembled** and nothing raises an alert from them (Out of scope).
3. **Commas in the free text of ALF and ALA are kept**, as for TXT.
4. **An ALF sentence number of 0 is accepted.** The one reference says 1 to 2, and its own example sends 0.
   Refusing it would drop an alert. It is kept as sent.

## Design

No UI. `nmea0183::parse` gains `Alf`, `Alc`, `Arc`, `Acn`, `Ala`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::alert::`) | Kind |
| --- | --- | --- |
| 1 | `alf_reads_an_alert`, `alf_keeps_commas_in_the_text`, `alf_accepts_sentence_number_zero`, `alf_reads_every_category_priority_and_state` | unit |
| 2 | `alc_reads_every_entry`, `alc_count_must_match_its_entries` | unit |
| 3, 4 | `arc_and_acn_read_the_command` | unit |
| 5 | `ala_reads_a_system_alarm` | unit |
| 6, 7 | `alert_letters_and_numbers_are_checked` | unit |
| 8 | the existing table tests over `SUPPORTED` | unit |

## Out of scope

- Raising the alerts of other devices from these sentences (SPEC-0111), assembling a two-sentence ALF and
  sending ACN: #459.

## Sources

Public references only (ADR-0026). No GPL code was read.

- go-nmea 1.11.0 (MIT): `alf.go`, `alc.go`, `arc.go`, `acn.go`, `ala.go`, which cite the public manuals of the
  Furuno FAR-15XX radar and FA-170 AIS and the Autronica AutroSafe.
