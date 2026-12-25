# SPEC-0121: NMEA 0183: beacon receiver, almanac and radiotelephone (MSK, MSS, ALM, STN, FSI, SFI)

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper whose receiver reports its correction beacon and whose radio reports its frequencies, I want those
sentences read, so that the application can later show the state of that equipment.

## Coverage goal

Part of #80.

## Acceptance criteria

1. **Given** an MSK of five fields, **then** the beacon frequency (hertz, from kilohertz), its selection (auto
   `A`, manual `M`), bit rate, its selection, and the status interval in seconds are read.
2. **Given** an MSS of four or five fields, **then** signal strength (dB above 1 µV), signal to noise ratio
   (dB), beacon frequency (hertz), bit rate and channel are read.
3. **Given** an ALM of fifteen fields, **then** the message counts, satellite number (1 to 32), week, and the
   orbit and clock words as the unsigned numbers their hexadecimal digits spell are read.
4. **Given** an STN, **then** the talker number (0 to 99) is read.
5. **Given** an FSI, **then** the transmit and receive frequency and mode are read as sent, and the power level
   (0 to 9). **Given** an SFI, **then** the message counts and every frequency and mode pair are read, in order.
6. **Given** a value that is negative where it cannot be, out of range (including a sentence number above the total), or not hexadecimal, **then** the
   sentence is rejected.
7. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all six.
8. **Given** the recordings of `third-party-data/gpsd`, **then** every MSS in them decodes.

## Decisions

1. **ALM words are not scaled.** The reference gives no scale factors, and nothing computes orbits.
2. **FSI and SFI frequencies stay as sent.** Their digits encode either a frequency or a channel number, and
   the reference does not say how to tell them apart.
3. **Limits the reference does not give:** message counts 1 to 999 (three digits, far above what 32 satellites
   or a scan list need), the GPS week 0 to 9999, and orbit words of at most 24 bits (six digits, the widest
   the reference shows).

## Design

No UI. `nmea0183::parse` gains `Msk`, `Mss`, `Alm`, `Stn`, `Fsi`, `Sfi`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::radio::` unless a path is given) | Kind |
| --- | --- | --- |
| 1, 2 | `msk_and_mss_read_the_beacon`, `msk_reads_automatic_selection` | unit |
| 3 | `alm_reads_the_orbit_words` | unit |
| 4, 5 | `stn_fsi_and_sfi_are_read` | unit |
| 6, 7 | `radio_values_are_checked`, the existing table tests over `SUPPORTED` | unit |
| 8 | `tests/recordings.rs::recorded_sentences_decode_or_are_rejected_for_a_known_reason` | integration |

## Out of scope

- Storing or showing any of it, and tuning a radio or a beacon receiver: #460.

## Sources

Public references only (ADR-0026). No GPL code was read.

- gpsd's NMEA reference (`NMEA.adoc`, BSD-2-Clause): all six.
- pynmea2 1.19.0 (MIT): ALM, STN.
- gpsd's recorded logs (BSD-2-Clause, committed): MSS with five fields, the channel empty.
