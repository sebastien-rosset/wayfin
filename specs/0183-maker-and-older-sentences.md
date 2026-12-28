# SPEC-0183: Which maker and older sentences are used

- **Charter job:** Navigate
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0026
- **Issues:** #469, #460
- **Builds on:** SPEC-0031, SPEC-0069, SPEC-0120 to 0125

## User story

As a racer or cruiser with instruments that speak their maker's sentences, I want what they measure used, so
that attitude, depth and performance targets are not thrown away after being read.

## What is used

A value is used only when its meaning and sign are stated by the source it was decoded from.

| Sentence | Value | Path or place | Rank |
| --- | --- | --- | --- |
| PHTRO | pitch (positive bow up), roll (negated: the sentence is positive port up) | `navigation.attitude.pitch`, `.roll` | after NMEA 2000 and XDR |
| PSXN `23` | pitch (positive bow up), roll (negated: positive port up) | `navigation.attitude.pitch`, `.roll` | after NMEA 2000 and XDR |
| PSXN `23` | heave (negated: the sentence is positive down) | `environment.heave`, positive up | after NMEA 2000 |
| PSXN `23`, PRDID | true heading | `navigation.headingTrue` | after THS, HDT and VHW |
| PFEC `GPatt` | heading | `navigation.headingTrue` | after THS, HDT and VHW |
| PSKPDPT | depth below the transducer, transducer offset | `environment.depth.belowTransducer` and the offset paths | after DPT and DBT |
| PNKEP `01` | target speed | `performance.targetSpeed` | |
| PNKEP `02` | course on the next tack | `performance.tackMagnetic` | |
| PNKEP `03` | optimum angle, brought into -π to π (above 180° is to port) | `performance.targetAngle` | |
| VPW | speed parallel to the wind, negative downwind | `performance.velocityMadeGood` | |
| HSC | heading to steer, true and magnetic | the received course (SPEC-0069), with APB's | after APB |
| APA | cross-track error, arrival, track bearing, destination | the received course, as APB's | after APB |

`performance.*` values are new paths, each with a timeout of 5 s and a contract. PSKPDPT's offset follows the
rules of DPT's.

**PSXN quality.** A `20` of the same device heard in the last 5 s that says `2` (invalid) voids the `23`
values it covers: heading for the heading code, pitch and roll for the attitude code, heave for the height code. With no recent `20`, the
values are taken as sent.

## What is not used

| Sentences | Why |
| --- | --- |
| roll and pitch of PRDID and PFEC; PFEC `GPhve` | the public sources give no sign (SPEC-0125, Decision 2) |
| PTNL `AVR` | its angles are of the line between two antennas, whose mounting is not said |
| PNKEP `03` performance figures | a percentage of an unstated reference |
| BEC, XTR | dead reckoned, so not live |
| GLC, LCD, OLN, DCN, GXA, GTD, RMA, TRF | Loran-C, Omega, Decca and TRANSIT positioning, switched off |
| MSK, MSS, ALM, STN, FSI, SFI, ZFO | radio and receiver settings and tables; nothing here tunes a radio |
| HFB, ITS, TDS, TFI, TPC, TPR, TPT | trawl gear, not sailing |

PGRMM is already used (SPEC-0126).

## Acceptance criteria

1. **Given** each sentence of the first table, **then** its values, signs included, in its path or in the
   received course.
2. **Given** a standard sentence and a maker's for one path at equal connection priority, **then** the standard one is selected.
3. **Given** an absent PSKPDPT field, **then** no value. **Given** a PSXN `20` with an invalid code, **then** no
   value from the `23` fields it covers.
4. **Given** HSC or APA alone or with APB, **then** the rules of SPEC-0069 hold: it is only shown, never
   steered by or sent on.
5. **Given** each sentence of the second table, **then** the store does not change.
6. **Given** any input, **then** nothing panics.

## Design

No UI, and no `engine-api` change: paths are read as any other, and the received course has its fields.

- `ingest::mapping`: rows for the path values. `mapping::course` takes HSC and APA.
- `navcore::contract`: `performance.targetSpeed` 0 or more, `tackMagnetic` 0 to 2π, `targetAngle` -π to π,
  `velocityMadeGood` finite.
- HSC alone makes no course: it adds only to a leg another sentence gave.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 3, 5 | `ingest::mapping::tests::maker` | table |
| 4 | `navcore::received_course::tests` | unit |
| 6 | the `receive` fuzz target | fuzz |

## Out of scope

- Computing performance from polars: #9. Sending it to instruments: #18.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A value with no stated sign or reference is not used** (SPEC-0138, R3). Alternative: assume the common
   one, as for protocol ambiguities elsewhere. A heel shown to the wrong side is worse than none. Cost if
   wrong: an owner of such a sensor sees no attitude from it until a manual or capture settles it.
2. **`PNKEP,02` is taken as magnetic**, as Signal K's parser does; nke does not say. Cost if wrong: off by the
   local variation.
3. **The instrument's targets fill the standard `performance.*` paths.** When the engine computes its own (#9)
   they become one source among others. Cost if wrong: a rename.
4. **PGN 127252's heave is taken as positive up**, and PSXN's is negated to match (maintainer, 2026-12-28).
   No authoritative source states the sign: canboat, ttlappalainen's library and the Furuno SCX-20 manual name
   the field only. The public implementations found that state one say up, with no measurement. Alternative:
   leave PSXN heave unused until a sensor is lifted and read. Cost if wrong: flip PSXN's sign and say that
   127252 is positive down. This settles the sign that SPEC-0048, Decision 1, did not interpret, for heave only.
5. **Loran-C and older systems are recorded as not used**, which closes their part of #469 and #460.

## Sources

Heave sign: WaveHat (MIT) `lib/n2k`; signalk-nmea2000-emitter-cannon (Apache-2.0) `conversions/heave.ts`;
pynmea2 (MIT) `proprietary/sxn.py` for PSXN's.

Signal K `nmea0183-signalk` 3.20.1 (Apache-2.0): `VPW`, `HSC`, `proprietary/PNKEP`. SPEC-0120 to 0125 for
the rest. No GPL code was read.
