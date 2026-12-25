# SPEC-0123: NMEA 0183: trawl sentences (HFB, ITS, TDS, TFI, TPC, TPR, TPT)

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper of a boat that also trawls, I want what the net sensors send read, so that it is not reported as
unknown.

## Coverage goal

Part of #80.

## Acceptance criteria

1. **Given** an HFB, **then** the distances from headrope to footrope and to the bottom are read in metres.
2. **Given** an ITS or a TDS, **then** the door spread is read in metres.
3. **Given** a TFI, **then** each of its three catch sensors is off (`0`), on (`1`) or not answering (`2`).
4. **Given** a TPC, **then** the distance across the centre line and astern of the transducer (both signed) and
   the depth are read in metres. The letter after the distance astern is `M` or `P`.
5. **Given** a TPR or a TPT, **then** the range, the bearing (relative to the heading for TPR, true for TPT)
   and the depth are read. The separator after the bearing is not read.
6. **Given** a distance unit that is not `M`, **then** `InvalidUnit`; a negative range, spread or depth, or a
   bearing outside 0 to 360, is `OutOfRange`.
7. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all seven.

## Decisions

1. **The limits one reference gives (100 m, 300 m, 4000 m) are not enforced.** They describe one sensor.
2. **TPC takes `P` or `M` after the distance astern.** The reference's layout shows `P` and its field list says
   metres.

## Design

No UI. `nmea0183::parse` gains `Hfb`, `Its`, `Tds`, `Tfi`, `Tpc`, `Tpr`, `Tpt`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::trawl::`) | Kind |
| --- | --- | --- |
| 1, 2, 3 | `net_distances_and_catch_sensors` | unit |
| 4, 5, 6 | `trawl_positions`, `tpc_takes_p_or_m_after_the_distance_along` | unit |
| 7 | the existing table tests over `SUPPORTED` | unit |

## Out of scope

- Storing or showing any of it: #460.

## Sources

Public references only (ADR-0026). No GPL code was read.

- gpsd's NMEA reference (`NMEA.adoc`, BSD-2-Clause), which takes these from a GlobalSat description.
