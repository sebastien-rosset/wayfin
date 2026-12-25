# SPEC-0125: NMEA 0183: vendor sentences (PGRMM, PNKEP, PRDID, PHTRO, PSKPDPT, PSXN, PTNL,AVR, PFEC)

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper or racer with instruments that speak their maker's own sentences, I want what they measure
read, so that it is not reported as unknown.

## Coverage goal

Part of #80. The vendor sentences read are those that carry something a boat measures or aims for (datum,
heading, attitude, heave, depth, performance targets) and have a public definition.

## Acceptance criteria

1. **Given** a PGRMM, **then** the name of the map datum is read as sent.
2. **Given** a PNKEP `01`, `02` or `03`, **then** the target speed (metres per second, from knots, or from
   km/h when knots are absent), the course on the next tack, or the optimum angle and the two performance
   figures (percent, as ratios) are read.
3. **Given** a PRDID, PHTRO, PSXN `23`, PTNL `AVR` or PFEC `GPatt`, **then** its angles are read signed, and
   heave in metres. PHTRO's direction letters give the sign: pitch is positive bow up (`M`) and roll
   positive port up (`T`).
4. **Given** a PFEC `GPhve` whose status is not `A`, **then** it is void.
5. **Given** a PSKPDPT, **then** depth, offset and range scale (metres), echo strength, channel and
   transducer location are read. **Given** a PSXN `20`, **then** the four quality codes (0 to 2) are read.
6. **Given** another message of the same maker, **then** it is reported as not decoded.
7. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all twelve.

## Decisions

1. **The values are read and go nowhere.** Which of these should fill the store, and with what priority
   against the standard sentences, is #460.
2. **Signs are as each sentence defines them.** PSXN's heave is positive down. PFEC's and PRDID's public
   references do not say what a positive angle means; the sign is kept as sent.
3. **Not read, with the reason:**
   - GNSS chip setup and diagnostics (PMTK, PSRF, PSTM, PSTI, PQ, PGLOR, PERC, PERD, PAIR, PUBX, PMGN,
     PORZD, PGRMF, PGRMV, PJLT, PTFT, PDGY): the position, time and velocity they carry come in the standard
     sentences.
   - Status of a receiver rather than a measurement of the boat: PGRMB (beacon receiver), PGRMT (sensor
     tests) and the PTNL receiver messages.
   - PTNL,VHD: it describes the same line between two antennas that AVR does.
   - Land radios (PKL, PKN, PKW), a single maker's engine gauge (PBVE) and raw sensor data (PSONCMS).
   - PTNTHTM: no public definition under a permissive licence was found.
   - Multiplexer wrappers (PSMD, PCDIN): #455. SeaTalk (PSMDST, STALK): #468.
4. **Existing test changes.** PGRMM was the example of an unsupported Garmin sentence; PGRMF is now. The
   table size asserted by `proprietary_sentences_have_examples` grows from 3 to 15, and the counts over the
   public recordings move by the 18 PGRMM sentences now read. `proprietary_field_counts` gives a
   one-field sentence its bare address as too few; where the first field
   names the message, it asserts that the bare address is not decoded. `only_three_proprietary_sentences_are_decoded`
   is renamed to `only_listed_proprietary_sentences_are_decoded`.

## Design

No UI. `nmea0183::parse` gains a type per sentence; an entry of `PROPRIETARY` may name the first field as
well as the address.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::vendor::`) | Kind |
| --- | --- | --- |
| 1 | `pgrmm_names_the_datum` | unit |
| 2, 6 | `pnkep_gives_performance_targets` | unit |
| 3 | `attitude_sentences_give_signed_angles` | unit |
| 4 | `a_heave_that_is_not_valid_is_void` | unit |
| 5 | `depth_and_quality_are_read` | unit |
| 7 | the existing table tests over `PROPRIETARY` | unit |

## Out of scope

- Storing or showing any of it: #469.
- Acting on a datum other than WGS84: #444.
- AKD and ASD: #467.

## Sources

Public references only (ADR-0026). No GPL code was read.

- PGRMM: pynmea2 1.19.0 (MIT) and the public recordings in `third-party-data/gpsd`.
- PNKEP: Signal K `nmea0183-signalk` 3.20.1 (Apache-2.0).
- PRDID, PHTRO, PSKPDPT: go-nmea 1.11.0 (MIT) and the manuals it cites; pynmea2 (PRDID).
- PSXN: pynmea2's description.
- PTNL,AVR: Trimble's public receiver help, "NMEA-0183 message: PTNL,AVR".
- PFEC: Furuno's public SC-50 operator's manual.
