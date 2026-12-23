# SPEC-0060: NMEA 0183: satellite fault detection (GBS) and range residuals (GRS)

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper checking my GNSS receiver, I want its own fault report to be read (how wrong the fix may be,
and which satellite is suspect), so that a bad satellite can be told from a bad antenna.

## Coverage goal

Part of #80. It settles #232, which asked for the system id of GSA and the signal id of GRS and GST:

- **GSA** has had its system id since SPEC-0011. SPEC-0032 was wrong to say it did not.
- **GST** has neither id, in any version: the u-blox tables give both ids to GBS and GRS and none to GST,
  and no recorded GST has one.
- **GRS** was not decoded at all, and neither was **GBS**, the other sentence with both ids. This spec adds
  them.

## Acceptance criteria

1. **Given** a GBS, **then** the time, the expected errors in latitude, longitude and altitude (metres), the
   suspected satellite, its probability of missed detection, its bias and the deviation of the bias (metres)
   are read, and an empty field is absent.
2. **Given** a GBS or GRS of NMEA 4.10, **then** the system id is read as a number, as for a GSA, and the
   signal id as the text sent, as for a GSV. Without the two fields both are absent; with only one of them the
   sentence is `FieldCount`.
3. **Given** an error or a bias with a sign, **then** the sign is kept (Decision 1). A negative deviation or
   probability is `OutOfRange`.
4. **Given** a GRS, **then** the time, the mode (0: used for the fix, 1: computed after it) and twelve
   residuals in metres are read, each in its place, an empty one absent. Another mode is `InvalidIndicator`.
5. **Given** a GST with fields after its eighth, **then** it is `FieldCount`, as before.
6. **Given** the recordings of `third-party-data/gpsd`, **then** every GBS and GRS in them decodes.

## Decisions

1. **The errors of a GBS may be negative.** They are expected errors, and u-blox sends sizes, but Trimble's
   example has `-0.031`. Rejecting it would lose the sentence. Cost if wrong: a consumer has to take the size.
2. **A residual keeps its slot.** It belongs to the satellite in the same slot of the GSA, so the empty ones
   are kept, unlike the satellites of a GSA (SPEC-0011). Cost if wrong: an array becomes a list.
3. **Nothing fills the store.** Signal K has no path for any of it: #173.

## Design

No UI. `nmea0183::parse` gains `Gbs`, `Grs` and `GrsMode`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `parse::tests::gbs_with_and_without_the_ids_of_nmea_4_10`, `gbs_rejects_what_it_cannot_read` | unit |
| 3 | `parse::tests::gbs_errors_may_have_a_sign_and_no_suspect_is_absent` | unit |
| 2, 4 | `parse::tests::grs_keeps_the_place_of_each_residual`, `grs_modes_and_rejections` | unit |
| 5 | `parse::tests::a_gst_has_no_system_or_signal_id` | unit |
| 6 | `tests/recordings.rs::recorded_sentences_decode_or_are_rejected_for_a_known_reason` | integration |

The examples of `SUPPORTED` and the fuzz target `nmea0183_parse` cover both types like any other.

## Out of scope

- A place in the store: #173.

## Sources

Public references only (ADR-0026).

- u-blox F10 SPG 6.00 interface description: the fields and units of GBS, GRS and GST; the two ids came with
  NMEA 4.10.
- ArduSimple's page on GRS repeats the u-blox table. Trimble's page on GBS: the same fields, the ids from
  NMEA 4.10, and an example with negative errors.
- gpsd's recorded logs (BSD-2-Clause, committed): 203 GBS and GRS sentences.
