# SPEC-0122: NMEA 0183: older navigation sentences (APA, BEC, XTR, ZFO, GTD, RMA, TRF)

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper with an older plotter, autopilot or Loran receiver still on the network, I want its sentences read,
so that it is not reported as unknown.

## Coverage goal

Part of #80.

## Acceptance criteria

1. **Given** an APA of ten to twelve fields with both statuses good, **then** the cross-track error (from
   nautical miles `N` or kilometres `K`) and the way to steer, both arrival flags, the bearing from origin to
   destination and the destination are read. With a status that is not `A` it is void.
2. **Given** a BEC, **then** it is read as a BWC is, with the same fields.
3. **Given** an XTR of three fields, **then** the cross-track error and the way to steer are read.
4. **Given** a ZFO, **then** the time, the elapsed time in seconds and the origin waypoint are read.
5. **Given** a GTD, **then** its five time differences are read in seconds, from microseconds.
6. **Given** an RMA with status `A` and a live or missing mode, **then** position, both time differences, speed
   (metres per second), course and variation are read. Otherwise it is void.
7. **Given** a TRF, **then** time, date, position, elevation angle (0 to 90 degrees), iterations, Doppler
   intervals, update distance (metres) and satellite number are read. With a last field that is not `A` it is
   void, after checking its time and date.
8. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all seven.

## Decisions

1. **Dead-reckoned and Loran-C values are read and go nowhere.** Nothing puts them in the store, so none can
   be shown as a live fix.
2. **The fields of an APA after its tenth are not read.** One reference's example has two more.

## Design

No UI. `nmea0183::parse` gains `Apa`, `Bec`, `Xtr`, `Zfo`, `Gtd`, `Rma`, `Trf`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::older::`) | Kind |
| --- | --- | --- |
| 1 | `apa_reads_the_leg` | unit |
| 2, 3, 4 | `bec_xtr_and_zfo_are_read` | unit |
| 5, 6 | `gtd_and_rma_read_time_differences` | unit |
| 7 | `trf_reads_a_transit_fix` | unit |
| 8 | the existing table tests over `SUPPORTED` | unit |

## Out of scope

- Storing or showing any of it: #460.

## Sources

Public references only (ADR-0026). No GPL code was read.

- gpsd's NMEA reference (`NMEA.adoc`, BSD-2-Clause): APA, XTR, ZFO, GTD, RMA, TRF.
- go-nmea 1.11.0 (MIT): `bec.go`. pynmea2 1.19.0 (MIT): APA, BEC, RMA, TRF.
