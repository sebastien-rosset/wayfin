# SPEC-0138: What reaches the data store

- **Charter job:** Navigate
- **Issue:** #499, #501 (part of #497)
- **Decision records:** ADR-0013
- **Builds on:** SPEC-0006 (store), SPEC-0064 (NMEA 2000 to the store), SPEC-0137

## User story

As the crew, I want one set of rules for what may become a value on my screen or my autopilot, whichever
protocol or device it came from, so that a new device or a new mapping cannot slip past them.

## The rules

They hold for NMEA 0183, NMEA 2000, Signal K and anything the supplement adds.

| | Rule | Held today by |
| --- | --- | --- |
| R1 | What a message does not say is not reported. No default, no zero, no last value. | decoders and mappings |
| R2 | Only a measurement made now is reported as a value. A sender that says its data is void, estimated, simulated, typed in or not live is reported as "no valid data", so the source fails over at once. A mode or status that is not recognised is not live. A receiver's own quality figures (satellites, dilution, separation, age of corrections) are reported beside its method and are not voided. | mappings |
| R3 | A value is filed only when its meaning is known: the reference of an angle, the source of a temperature, the instance of a tank. Without it, it fills nothing. | mappings |
| R4 | Every value keeps its source. An AI model or a plugin is never a source (ADR-0003, ADR-0013). | the store keeps the source; only inputs write to it, which the store does not check |
| R5 | A value older than its path's timeout is not shown as live, and one from the future is not taken (SPEC-0006). | store |
| R6 | Every path has a contract: its type, unit and range. A value outside it, or not finite, does not enter. | the store (`navcore::contract`) |

R1 to R4 need the message, so they stay in the mappings. R5 and R6 need only the report, so they belong to
the store, where no mapping can forget them.

## Time

A report reaches the live value only if it is measured or computed and true now. A late one, a predicted one
or a planned one never does; ADR-0035 says where those go. R2 and R5 are the live cases of that.

## The contract (R6)

Only limits that physics or the unit sets. Whether a believable number is wrong for this boat is
plausibility, which compares samples and marks values suspect (#120).

| Paths | Range (SI) |
| --- | --- |
| headings, courses over ground, wind directions, current set | 0 up to 2π rad |
| apparent wind angle and true wind angle (water and ground), rudder, deviation, variation | -π to π rad |
| attitude (roll, pitch, yaw) | -2π to 2π rad (transducers may count 0 to 360°) |
| speed over ground, wind speeds, current drift | 0 or more |
| speed through water, rate of turn | finite (going astern is negative) |
| depth below the transducer and below the surface, the two transducer offsets | 0 or more |
| depth below the keel, altitude, geoidal separation | finite (aground, or below the ellipsoid) |
| humidity, tank level, state of charge, state of health, engine load | 0 to 1 |
| engine torque, trim state | -1 to 1 |
| temperatures (K), atmospheric pressure, dilutions, satellite count, logs, capacities, salinity, run time, time remaining, age of corrections | 0 or more |
| frequency, tank volume | 0 or more |
| other pressures (a boost gauge reads vacuum), voltage, current, revolutions, fuel rate, trim tabs, date and time, station number | finite |
| method and integrity words, gear | one of the path's words |
| positions | held by the type |

A path that has no contract is refused, so a new mapping or a supplement device states one first.

## Acceptance criteria

Step 2 of SPEC-0137, this pull request (#499), changes nothing that reaches the store:

1. For every number with a hand-written decoder, what the mapper says over fixed payloads, with time passing,
   is the same as recorded in `tests/n2k_store_behaviour.txt`.
2. The paths, timeouts and ranks of the NMEA 2000 table are held by a test.
3. A not-live GNSS method voids that device's position messages for 10 s.
4. A number without a hand-written decoder tells the store nothing.

The store gate (#501), after this spec is merged:

5. A report outside its path's contract is not applied and is counted; the source's earlier value ages out by
   its timeout.
6. A report for a path without a contract is not applied and is counted.
7. Every path that a mapping can fill has a contract (a test walks the tables).
8. The recordings are replayed and the number of refused values per path is listed in the pull request.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `crates/ingest/tests/n2k_store_behaviour.rs` | characterisation |
| 5, 6 | `navcore` `store/tests.rs`, `contract/tests.rs` | unit |
| 7 | `crates/ingest/tests/contracts.rs`, `navcore` `wind/tests.rs` | unit |
| 8 | `n2k_recordings.rs`, `recordings.rs`: no value of any recording is refused | recorded logs |
| 9 | `crates/ingest/tests/n2k_course_behaviour.rs` | characterisation |
| 10 | `crates/ingest/tests/n2k_ais_behaviour.rs` | characterisation |

The lock of criterion 1 does not build the sequences that course completion and AIS freshness depend on.
Two tests beside it do (#502):

9. A destination is named only by a waypoint that the same device listed within 100 m of it, and a time to
   go needs a live fix at most 5 s old.
10. An AIS position stays live for the interval of its station, status and speed (SPEC-0066), and a coarse
    position or a base station's answer replaces only one that is not live.

## Decisions

Ordered by cost of changing later.

1. **The contract is checked by the store, not by each mapping.** The alternative is a check in every mapping,
   which a new protocol can leave out. Cost if wrong: the store knows the path list, so adding a path is two
   edits.
2. **A refused value is dropped and counted; it does not void the source.** The alternative is "no valid
   data", which fails over at once but lets one bad frame switch sources. Cost if wrong: an older good value
   is shown until its timeout, at most as long as if the frame had been lost.
3. **A path without a contract is refused.** The alternative is to admit any finite value, which is friendlier
   to extensions and Signal K vendor paths but unchecked. Cost if wrong: a user's vendor path is missing until
   a contract is added. Signal K input (#70) may need a looser class for unknown paths.
4. **A receiver's quality figures stay when its fix is not live.** They describe the receiver, and the method
   beside them says what the fix is. The alternative is to void them too. Cost if wrong: a dilution is shown
   for an estimated position.
5. **The ranges are physical only.** Tighter limits (a 100 kn boat speed) would catch more and could hide a
   real value. Those belong to #120.

## Out of scope

Plausibility across samples (#120), raw and calibrated values (#128), outputs (ADR-0013 rules 1 to 6).
