# SPEC-0080: NMEA 2000: the rest of the AIS messages

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As a skipper whose AIS receiver is on the NMEA 2000 bus, I want the search-and-rescue aircraft, safety texts and
long range reports it hears to reach the app as they do from a NMEA 0183 receiver, so that what I am told does
not depend on the cable the receiver is on.

## Coverage goal

The end of #81's AIS PGNs: every AIS PGN of the vendored database is typed or has a reason why not.

| PGN | Name | Value | AIS type |
| --- | --- | --- | --- |
| 129798 | SAR aircraft position report | `AisSarPosition` | 9 |
| 129801 | addressed safety related message | `AisAddressedSafety` | 12 |
| 129802 | safety related broadcast message | `AisSafetyBroadcast` | 14 |
| 129813 | long range broadcast message | `AisLongRange` | 27 |

Not typed, and why:

| PGN | Reason |
| --- | --- |
| 129795, 129797, 129814, 129815 | Binary messages, which carry application data. Deferred: see "Out of scope". |
| 129796, 129816, 129800, 129803 to 129807 | How transponders manage the radio link and ask each other for reports. A chartplotter does nothing with them and the targets they would fill are filled by the reports themselves. Never. |
| 129792 | DGNSS corrections for positioning receivers. A chartplotter does not apply them. Never. |
| 129811, 129812 | Deprecated by the database in favour of 129814 and 129815. Never. |

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the value of the first table for its PGN, with the header, position,
   time stamp, course, speed and flags as for SPEC-0045 and SPEC-0047: anything absent, unknown, reserved or out of
   range is `None`, never zero. Also:
   - 129798: `altitude` in metres as sent and `dte_available`;
   - 129801: `sequence_id` (the database's `sequenceNumber`), `destination`, `retransmit` and `text`;
   - 129802: `text`;
   - 129813: `nav_status` and `current_position`, true when the position is less than 5 s old.
   A safety text ends at its first `@` and loses the spaces that pad it, as from NMEA 0183. It is `None`
   when empty, cut off or in an unknown encoding.
2. **Transceiver information** (#193). Every AIS value, old and new, says `transceiver`: a reception on channel A or
   B, a transmission on channel A or B, or own information not broadcast. Any other code is `None`.
3. **Communication state** (#193). 129038, 129039, 129793 and 129798 give `communication_state`, the 19 bits as
   sent, and `None` when the payload does not hold them all.
4. **Position fixing devices** (#258). The codes 9 (BeiDou), 12 (integrated PNT) and 13 (inertial) give the same
   values as from NMEA 0183, and 10 and 11 are reserved there as here. 14 and 15 are `None` (Decision 1).
5. **Targets.** By the rules of SPEC-0066 and SPEC-0072, each of the four messages tells the store what the NMEA
   0183 message of its type tells it: an aircraft target; a safety text, to its destination when addressed; a
   beacon state; a coarse long range position, marked outdated unless it is known to be current.
6. A message of these four that the own transponder sends makes no target and gives no own MMSI.
7. No payload panics (property test and fuzz targets).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Position fixing codes 14 and 15 stay absent on the bus.** ITU-R M.1371-6 names them (terrestrial radio,
   internal GNSS), but in the 4-bit field of the bus the database makes them "out of range" and "unknown", and
   canboat is the only definition source (ADR-0026). Alternative: read 14 and 15 as the radio codes. Trade-off: a
   sender with nothing to say fills the field with ones, which would then be shown as "internal GNSS". Cost if
   wrong: two codes are not named.
2. **The communication state is the raw number.** It is the slot bookkeeping of the transponder and nothing draws
   it; decoding SOTDMA and ITDMA needs a consumer. Cost if wrong: a type later.
3. **The application data of binary messages is deferred, not dropped.** The NMEA 0183 path reads it
   (SPEC-0070) and nothing keeps or shows it yet (#260). Cost if wrong: weather and notices heard on the bus are
   not read until it is done.
4. **A long range report with no latency flag is outdated**, not current: nothing shows as live on a guess.

5. **An addressed text whose destination is unknown is kept, addressed to MMSI 0**, which is no station.
   Alternatives: drop it (a safety text is lost), or keep it as a broadcast (it reads as meant for everybody).
   Cost if wrong: a consumer shows "to 000000000".

## Design

No UI. `ingest::n2k::typed::ais_other` holds the four values; `ingest::mapping::ais::said_n2k` maps them.
What a beacon's text says is one function for both networks.

## Budgets

None of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::n2k::typed::ais_other::tests` | unit, property |
| 4 | `ingest::n2k::typed::ais_extra::tests`, `ais_static::tests` | unit |
| 5, 6 | `ingest::mapping::ais::n2k::tests` | unit |
| 7 | the `n2k_typed` and `n2k_map` fuzz targets | fuzz |

## Changes to existing tests

- The lists of AIS numbers that are not typed (SPEC-0045, 0046, 0047) lose 129798, 129802 and 129813, which are
  typed now, and hold other numbers of the second table above.
- The tests of the position fixing codes expected `None` above 8 (SPEC-0046 Decision 2). Criterion 4 changes that
  for 9 to 13.
- The test helper of the header of SPEC-0047 gives the transceiver information, a new field.

## Out of scope

- The application data of the binary messages on the bus: #291.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the PGNs and the lookup tables `AIS_TRANSCEIVER`,
`POSITION_FIX_DEVICE` and `NAV_STATUS`. The meaning of the AIS values is that of the repository's NMEA 0183 AIS
decoder (SPEC-0019, SPEC-0023, SPEC-0071).
