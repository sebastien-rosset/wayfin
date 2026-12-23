# SPEC-0011: NMEA 0183 sentences, group 4: GSA, GST, OSD

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the navigation state, I want to know how good the position is (which satellites are used, the
dilution of precision, the error estimate of the fix) and what an ECDIS or radar says about the own
ship's heading, course, speed, set and drift, as typed values in SI units with their validity kept,
so that later features (position-quality display, alarms on a degraded fix, source comparison) have
the inputs and nothing is shown as more certain than the sender says it is.

## Coverage goal

Fifth increment of the tracking issue #80 (broad NMEA 0183 support, one spec per group). GSA and GST
complete the position-quality picture next to GGA, GLL and GNS (SPEC-0005, SPEC-0007); OSD is the own
ship data an ECDIS or radar sends. GSV (satellites in view) needs multi-sentence assembly (#72) and
stays deferred with it. Later groups are listed in Out of scope.

## Scope

Extends `ingest::nmea0183::parse` with three table entries. Everything in SPEC-0005 and SPEC-0009
applies unchanged: framing (SPEC-0002), absent fields as `None` (criterion 4), number rules (9),
talker independence (11), field counts (12), panic-freedom (13), the table test (15), the status
rule (16: data is used only when the sender says it is valid) and the unit-letter rule (18). A
criterion below is only about what is new.

| Sentence | Gives |
| --- | --- |
| GSA | selection mode, fix mode, the satellites used, PDOP, HDOP, VDOP, GNSS system |
| GST | time, range residual, error ellipse, latitude, longitude and altitude deviation |
| OSD | heading and its status, course, speed, set and drift with their references |

Output types are `geodesy::Angle`, metres, metres per second and plain numbers (ADR-0013).

## Acceptance criteria

Examples are hand-built, not copied from another project's tests (ADR-0026).

**GSA**

1. **Given** `$GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7`, **then** the selection is `Automatic`, the
   fix `Fix3d`, the satellites used are 4, 5, 9, 12 and 24, in order, PDOP 2.1, HDOP 1.2, VDOP 1.7 and
   the system is absent. The sentence has 17 fields, or 18 with the GNSS system ID of NMEA 4.11 as the
   last one.
2. **Given** `$GNGSA,A,3,65,66,67,81,,,,,,,,,1.5,0.9,1.2,2`, **then** the system is 2, kept as the
   number sent (Decisions).
3. **Given** the selection letter, **then** `M` is `Manual` and `A` is `Automatic`, empty is absent,
   anything else is `InvalidIndicator(Mode)`. **Given** the fix mode, **then** 1, 2 and 3 are `NoFix`,
   `Fix2d` and `Fix3d`; empty is absent; a non-digit is `InvalidNumber(FixMode)` and any other whole
   number `OutOfRange(FixMode)`. A fix mode of 1 does not void the sentence: the values are the
   sender's (Decisions).
4. **Given** the twelve satellite fields, **then** the empty ones are skipped and each other one is a
   whole number from 0 to 999 (`OutOfRange(Satellite)` above, `InvalidNumber(Satellite)` for a sign, a
   point or a letter). **Given** the three dilutions, **then** each is a number that is not negative
   (`OutOfRange(Dilution)`, `InvalidNumber(Dilution)`); empty is absent, never zero. The system is a
   whole number from 0 to 255 (`OutOfRange(System)` above, `InvalidNumber(System)` for a sign, a point
   or a letter), empty is absent.

**GST**

5. **Given** `$GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,1.7,3.9`, **then** the time is 12:35:19, the RMS
   residual 1.6 m, the semi-major axis deviation 2.4 m, the semi-minor 1.5 m, its orientation 87°
   from true north, and the latitude, longitude and altitude deviations 2.1, 1.7 and 3.9 m. A GST has
   exactly eight fields.
6. **Given** a GST, **then** each value is read on its own and an empty one is absent, never zero; the
   three lengths (the RMS residual and the two axes) and the three deviations, six values in all, are
   not negative (`OutOfRange` with the field), the
   orientation is -360 to 360, returned in [0, 360) (see "From recorded output"); a non-number is `InvalidNumber`.
   The time follows SPEC-0005 criterion 3.

**OSD**

7. **Given** `$IIOSD,274.1,A,270.5,W,5.5,W,090.0,0.8,N`, **then** the heading is 274.1° true, the
   course 270.5° true with the reference `Water`, the speed 5.5 kn (2.8294 m/s) with the reference
   `Water`, the set 90.0° true and the drift 0.8 kn (0.4116 m/s). An OSD has exactly nine fields.
8. **Given** the heading status, **then** it applies to the heading only: a status other than `A`
   (`V`, empty, lower-case or unknown) gives no heading, whatever the heading field holds, and the
   other values are read as usual (Decisions).
9. **Given** the two reference letters, **then** `B` is `BottomTrack`, `M` `Manual`, `W` `Water`, `R`
   `Radar`, `P` `PositioningSystem`; empty is absent; any other letter is
   `InvalidIndicator(Reference)`.
10. **Given** the speed unit letter, **then** `K` (km/h), `N` (kn) and `S` (statute miles per hour)
    convert both the speed and the drift to m/s; an empty letter is `InvalidUnit(Speed)` when either
    value is present, and any letter that is not one of the three is `InvalidUnit(Speed)` even when
    both are empty; an empty letter next to two empty values is fine.
11. **Given** the values, **then** the heading, course and set are 0 to 360 (360 is 0), the speed and
    the drift are not negative; out of range is `OutOfRange` with the field (`Heading`, `Course`,
    `Set`, `Speed`, `Drift`), a non-number `InvalidNumber`; empty is absent, never zero.

**All**

12. **Given** the three sentences with any supported talker, **then** the result is the same apart from
    the talker; they never panic on any input; the table test and the corpus cover each, and the fuzz
    target (ADR-0023) has an address for each.
13. **Given** the existing tests, **then** they pass unchanged, except the fixtures that list the
    supported sentences, which are extended, and one change: four tests used a GSA as their example
    of a valid sentence of an unsupported type (`unsupported_and_proprietary_sentences`,
    `framing_errors_pass_through_unchanged`, and the address lists of `never_panics_on_any_field_layout`
    and `never_panics_on_arbitrary_fields`). GSA is supported now, so the example is a GSV, which stays
    unsupported until multi-sentence assembly (#72). Each checks what it checked before; no test is
    weakened.

### From recorded output (#225)

Seen in gpsd's test logs (`third-party-data/gpsd/`); these amend the criteria above.

- **GSA with 24 satellite slots** (29 fields) is decoded like one with 12. Other counts stay rejected.
- **A fourth dilution in the system field.** A value with a decimal point there is not a system ID:
  the system is absent. It must still be a non-negative number.
- **GST orientation** may be counted from -180: -360 to 360 is accepted and returned in [0, 360).

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Public type shapes.** `Gsa`, `Gst` and `Osd` and their enums (`GsaSelection`, `GsaFix`,
   `OsdReference`) are public, GSA's satellites are a `Vec<u16>` of the IDs present, not twelve
   slots, and the system ID is a `u8`. Eight new public `Field` variants name what was wrong: `FixMode`, `Satellite`, `Dilution`,
   `System`, `Deviation`, `Orientation`, `Set`, `Drift`. Alternatives: twelve optional slots that
   keep the position of each field; reuse existing `Field` names. Trade-off: the sentence's slots
   carry no meaning (receivers fill them from the left), and a list is what every consumer wants; a
   slot array needs no allocation, which does not matter at a few sentences per second. An error that
   names the field tells a user which value of which sentence was wrong; reusing `Speed` for a drift
   would mislead. Recommendation: the list and the specific names. If wrong: a public type or an enum
   variant changes, with every consumer (today only the tests; the store of #69 later). Making
   `Field` and `ParseError` `#[non_exhaustive]` would limit that cost; it is a separate change.
2. **The GSA system ID is kept as the number sent, not an enum.** Alternative: an enum of GPS,
   GLONASS, Galileo, BeiDou, QZSS, NavIC. Trade-off: the sources agree on 1 to 4 but gpsd notes that
   the same page also describes the field as a signal set, and receivers differ on 5 and 6; an enum
   would commit to a mapping that may be wrong, and a number loses nothing. Recommendation: the
   number, until a consumer needs the name. If wrong: add an enum and keep the number beside it,
   which breaks nothing that reads the number.
3. **A GSA with fix mode 1 (no fix) is not void; the fix mode is a typed value.** Alternative: void
   the whole sentence when the fix mode says there is no fix, as RMC does with status `V`. Trade-off:
   GSA has no validity flag, only a fix mode, and the dilutions of a receiver that has lost its fix
   are still what the receiver reports (some send the last ones, or a placeholder such as 99.99: my understanding from using such
   receivers, not from a source). Voiding would hide the
   fact that the receiver is alive and answering; keeping the value lets the store decide, and the
   store is where "this source has no fix" is combined with GGA, RMC and GLL (#69). The risk is a
   consumer that shows DOP as if it described a position. Recommendation: typed, not void, and the
   type's documentation says to read the fix first. If wrong: one function and its tests; and until
   it is changed, a consumer may have shown a stale dilution.
4. **OSD: the status voids the heading only.** The status field is the heading status (the Furuno
   manuals call it "heading status"), and the sentence has no flag for the course, speed, set or
   drift. Alternative: void the whole sentence when it is not `A`, as ROT and RPM do. Trade-off: a
   gyro failure with a working log would then lose a good speed; reading the rest as usual keeps it,
   at the risk that a sender that flags its heading invalid also sends bad speeds, which the
   references and the cross-checks of #69 are for. A heading field behind a status other than `A` is not parsed, so malformed text there is accepted
   (criterion 8), and "voided" and "absent" both end up as `None`, as for the rudders of RSA.
   Recommendation: the heading only, the same rule as the two rudders of RSA (SPEC-0010 Decision 3).
   If wrong: one function.
5. **Numbers I chose, and why.**
   - **A satellite ID is at most 999.** No source gives a range; as I understand it (unverified) the
     classic numbering is two digits and receivers add a third for SBAS and the later systems, so 999
     is the widest that is still an ID. Alternative: 0 to 99, which would drop the three-digit IDs some receivers send for
     SBAS and QZSS, a real sentence lost for a corruption check that a checksum mostly does already.
     Larger is a corrupt field and is rejected, not clamped. A named constant moves the limit.
   - **The system ID is 0 to 255.** A real value is one digit; the byte is the type of Decision 1, and the
     wider range avoids rejecting a sender that uses a number beyond the six systems.
   - **GST has no upper bound on its values.** The sources give no status field and no range. A
     deviation of 1000 m decodes. Alternative: a generous limit. Trade-off: a corrupt field that
     passes the checksum is rare, and judging whether an error estimate is plausible is the store's
     job (#69), which marks a value suspect rather than losing it; a limit would drop a real, bad
     fix, which is the one a navigator most wants to see. Recommendation: none here. If wrong: add
     constants.
   - Recommendation: as chosen. If wrong: one named constant and one test each.
6. **OSD `S` (statute miles per hour) is accepted as a speed unit.** Only one manual lists it.
   Alternative: reject it as `InvalidUnit`. Same reasoning as MWV `S` (SPEC-0009 Decision 9):
   accepting costs one constant, rejecting loses real sentences. If wrong: remove one arm.

## Sources

Public references only (ADR-0026). Excerpts from web search results and one fetched page, not whole
documents; the standards were not consulted. Nothing was copied from any project's code or tests, and
no open-source parser's code was read for its logic; some search excerpts showed field-name comments
from open-source files, which were used only to confirm field order, not as a source for a rule.

- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html): the layouts of GSA (selection mode `M`/`A`,
  fix mode 1 to 3, twelve satellite IDs with empty fields allowed, PDOP, HDOP, VDOP, the NMEA 4.11
  system ID as an optional last field), GST (time, RMS, error ellipse, latitude, longitude and altitude
  deviations; no status given) and OSD (nine fields, status `A`/`V`, reference letters `B`/`M`/`W`/`R`/`P`
  undefined there, units `K`/`N`). The page notes that GSA system IDs 1 to 4 are listed both as systems
  and as signal sets.
- Furuno FA-150 and FAR-28x7 and FAR-2107 manuals: OSD layout and the meaning of the reference letters
  (bottom tracking log, manually entered, water referenced, radar tracking of a fixed target,
  positioning system ground reference); "heading status"; the speed unit letters `K`, `N`, `S`
  (the FAR-28x7 manual only).
- NovAtel OEM7, Trimble and u-blox (through ArduSimple) documentation: GSA with 17 fields and the
  system ID as the 18th from NMEA 4.11; GST field list and units (metres, orientation in degrees
  from true north).
- Leica GR10 and Xsens documentation: GSA examples with empty satellite fields; GST layout.
- **Resting on one source, not confirmed in a second:**
  - the OSD reference letters and their meaning, and the rule that the status is the heading's
    only: the Furuno manuals (gpsd leaves the letters undefined);
  - the OSD speed unit `S`: the FAR-28x7 manual only;
  - the GSA system ID values beyond 1 to 4: gpsd only;
  - the maximum satellite ID, the system ID limit, the non-negative rule for GST values and the
    dilutions, and the 0 to 360 orientation: choices (Decision 5), not sources; the numbering of
    satellite IDs is the author's understanding, not a source.
  If a receiver disagrees, the criterion changes before the code.

## Design

No UI. Results are checked as data. GSA's satellite list reuses one helper (`satellite_id`), and the
OSD reference letters one (`osd_reference`); the speed and drift of OSD share the unit rule of the
other speed fields.

## Budgets

`testing.mutation_score_min.ingest` (0.85) and the line-coverage floor of `ingest` apply, with the
mutation-on-diff job of ADR-0025. No performance budget.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`; the fuzz target is the existing one with three
addresses added. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `gsa_example` | unit |
| 2 | `gsa_system_id` | unit |
| 3 | `gsa_modes`, `gsa_no_fix_is_not_void` | unit |
| 4 | `gsa_satellites_and_dilutions`, `field_count_and_extensions` (existing, extended) | unit |
| 5 | `gst_example`, `field_count_and_extensions` | unit |
| 6 | `gst_values_are_independent`, `gst_ranges` | unit |
| 7 | `osd_example`, `field_count_and_extensions` | unit |
| 8 | `osd_heading_status` | unit |
| 9 | `osd_references` | unit |
| 10 | `osd_speed_unit` | unit |
| 11 | `osd_ranges` | unit |
| 12 | `every_supported_sentence_has_examples`, `talker_independent`, `never_panics_on_*` (extended), `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | unit / property / fuzz |
| 13 | every existing test, unchanged except the four named in criterion 13 (example sentence) | unit |

## Out of scope

Each is a deferred item of #80, one spec per group; none is dropped.

- GSV (needs multi-sentence assembly, #72), MDA, MTA, VWT, XDR, the navigation sentences (APB, BOD,
  BWC, BWR, RMB, RTE, WPL, XTE, WCV, ZTG, AAM), TXT, ALR, ACK, DSC, DSE, AIS and the vendor
  sentences: later groups of #80.
- What the store does with position quality, and a combined quality indicator: #69 and later specs.
