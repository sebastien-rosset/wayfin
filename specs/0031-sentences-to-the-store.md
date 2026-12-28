# SPEC-0031: Sentences to the store: which field fills which path

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As the navigation state, I want every decoded NMEA 0183 sentence to fill the same Signal K paths in the same SI
units, with a staleness timeout that suits how often its sender repeats, so that the renderer, the alarms and
the heads read one boat, whichever device or sentence the data came from, and nothing that is not a live value
is shown as live.

## Coverage goal

SPEC-0006 left open which sentence fills which path (#121, part of #69). This is that table, as data, and the
rules around it: how several sentences that carry one quantity share a path, what a void sentence or a
simulated fix does, and how a source is named. It does not connect anything: reading lines (#71), building the
engine (#149) and the other protocols are other specs.

It covers the 25 sentence types whose fields are numbers or positions and have a Signal K path (the table
below). The rest is listed in "Out of scope" with an issue.

## Scope

New module `ingest::mapping` (`ingest` already depends on `navcore`; `navcore` must not know a sentence).
No dependency is added.

| Part | Gives |
| --- | --- |
| `ROWS` | the table: one `Row` per sentence field (sentence type, path, staleness timeout, rank, how to read the field) |
| `entries(&Sentence, &Origin) -> Vec<Entry>` | what the store is told for one sentence: key, source and report |
| `store_config(&[Origin]) -> navcore::store::Config` | the per-path timeouts from the table and, for each path, the priority of the sources by rank |

`Origin` is the connection's name (a short text the settings give it). `Entry` is a `Key` (the own vessel and
a path), a `SourceId` and a `Report`. Time is not here: the caller applies the entries at its receive time
(Decision 4).

## The table

Units are SI already (the decoders convert, SPEC-0005 to SPEC-0012), so no row converts a unit; the two MWV
angle rows change the range of the angle and the HDG heading row adds the deviation (see "Wind angle" and
"Compass" in the rules). Paths are the
names of the Signal K specification (see Sources). `Rank` orders the sources of one path when several
sentences carry it: 1 is preferred.

**Position and motion over the ground**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| GGA | position | `navigation.position` | 5 s | 1 |
| GNS | position | `navigation.position` | 5 s | 2 |
| RMC | position | `navigation.position` | 5 s | 3 |
| GLL | position | `navigation.position` | 5 s | 4 |
| RMC | speed over ground | `navigation.speedOverGround` | 5 s | 1 |
| VTG | speed over ground | `navigation.speedOverGround` | 5 s | 2 |
| RMC | course over ground | `navigation.courseOverGroundTrue` | 5 s | 1 |
| VTG | true course | `navigation.courseOverGroundTrue` | 5 s | 2 |
| VTG | magnetic course | `navigation.courseOverGroundMagnetic` | 5 s | 1 |
| RMC | magnetic variation | `navigation.magneticVariation` | 5 s | 1 |
| HDG | variation | `navigation.magneticVariation` | 5 s | 2 |

**GNSS quality**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| GGA | satellites | `navigation.gnss.satellites` | 10 s | 1 |
| GNS | satellites | `navigation.gnss.satellites` | 10 s | 2 |
| GGA | HDOP | `navigation.gnss.horizontalDilution` | 10 s | 1 |
| GNS | HDOP | `navigation.gnss.horizontalDilution` | 10 s | 2 |
| GSA | PDOP | `navigation.gnss.positionDilution` | 10 s | 1 |
| GSA | VDOP (SPEC-0179) | `navigation.gnss.verticalDilution` | 10 s | 1 |
| GSA | fix mode, `2D` or `3D` (SPEC-0179) | `navigation.gnss.fixDimension` | 10 s | 1 |
| GGA | altitude | `navigation.gnss.antennaAltitude` | 10 s | 1 |
| GNS | altitude | `navigation.gnss.antennaAltitude` | 10 s | 2 |
| GGA | geoid separation | `navigation.gnss.geoidalSeparation` | 10 s | 1 |
| GNS | geoid separation | `navigation.gnss.geoidalSeparation` | 10 s | 2 |
| GNS | differential age | `navigation.gnss.differentialAge` | 10 s | 1 |
| GNS | differential station, only with an age (SPEC-0068) | `navigation.gnss.differentialReference` | 10 s | 1 |

**Heading, turn and rudder**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| THS | true heading | `navigation.headingTrue` | 2 s | 1 |
| HDT | heading | `navigation.headingTrue` | 2 s | 2 |
| VHW | true heading | `navigation.headingTrue` | 2 s | 3 |
| HDM | heading | `navigation.headingMagnetic` | 2 s | 1 |
| HDG | heading, corrected for deviation | `navigation.headingMagnetic` | 2 s | 2 |
| VHW | magnetic heading | `navigation.headingMagnetic` | 2 s | 3 |
| HDG | deviation | `navigation.magneticDeviation` | 2 s | 1 |
| ROT | rate of turn | `navigation.rateOfTurn` | 2 s | 1 |
| RSA | starboard rudder | `steering.rudderAngle` | 2 s | 1 |

**Speed through the water and the log**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| VHW | speed through water | `navigation.speedThroughWater` | 2 s | 1 |
| VLW | total (water) | `navigation.log` | 30 s | 1 |
| VLW | since reset (water) | `navigation.trip.log` | 30 s | 1 |

**Depth**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| DPT | depth | `environment.depth.belowTransducer` | 5 s | 1 |
| DBT | depth | `environment.depth.belowTransducer` | 5 s | 2 |
| DBK | depth | `environment.depth.belowKeel` | 5 s | 1 |
| DBS | depth | `environment.depth.belowSurface` | 5 s | 1 |

**Wind**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| MWV, reference `R` | angle | `environment.wind.angleApparent` | 2 s | 1 |
| VWR | angle | `environment.wind.angleApparent` | 2 s | 2 |
| MWV, reference `R` | speed | `environment.wind.speedApparent` | 2 s | 1 |
| VWR | speed | `environment.wind.speedApparent` | 2 s | 2 |
| MWV, reference `T` | angle | `environment.wind.angleTrueWater` | 2 s | 1 |
| VWT | angle | `environment.wind.angleTrueWater` | 2 s | 2 |
| MWV, reference `T` | speed | `environment.wind.speedTrue` | 2 s | 1 |
| VWT | speed | `environment.wind.speedTrue` | 2 s | 2 |
| MWD | direction (true) | `environment.wind.directionTrue` | 2 s | 1 |
| MDA | direction (true) | `environment.wind.directionTrue` | 2 s | 2 |
| MWD | direction (magnetic) | `environment.wind.directionMagnetic` | 2 s | 1 |
| MDA | direction (magnetic) | `environment.wind.directionMagnetic` | 2 s | 2 |
| MWD | speed | `environment.wind.speedOverGround` | 2 s | 1 |
| MDA | speed | `environment.wind.speedOverGround` | 2 s | 2 |

**Water, air and pressure**

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| MTW | temperature | `environment.water.temperature` | 60 s | 1 |
| MDA | water temperature | `environment.water.temperature` | 60 s | 2 |
| MTA | temperature | `environment.outside.temperature` | 60 s | 1 |
| MDA | air temperature | `environment.outside.temperature` | 60 s | 2 |
| MDA | pressure | `environment.outside.pressure` | 60 s | 1 |
| MDA | relative humidity | `environment.outside.relativeHumidity` | 60 s | 1 |
| MDA | dew point | `environment.outside.dewPointTemperature` | 60 s | 1 |

## Rules

- **Own vessel.** Every entry is for `self`. Other vessels (AIS) are another mapping.
- **Source.** `nmea0183:<connection>:<talker><type>` (`nmea0183:gps1:GPRMC`). A sentence type is its own
  source, so RMC and GLL from one receiver are two sources of `navigation.position`, ordered by `Rank`
  (Decision 1). Two receivers are two connections, so two sources.
- **Void.** A sentence that is void (`Validity::Void`, SPEC-0007, SPEC-0008) gives `Report::NoValidData` for
  every path of its rows, and nothing else: the source is alive and has no valid data. A void MWV that names a
  reference speaks only of that reference's paths (criterion 19), and an RSA says which rudder is invalid
  (criterion 20).
- **Mode.** A position mode of `N` (not valid), `E` (estimated), `M` (manual) or `S` (simulator), or one that
  is not a defined letter, gives `NoValidData` for the position, speed and course of that sentence; `A`, `D`,
  `F`, `P` and `R` give the values. A GNS has one mode for each satellite system: its position is
  `NoValidData` if any mode is `E`, `M`, `S` or not a defined letter, or if none is `A`, `D`, `F`, `P` or
  `R`; a mode of `N` for one system (not used) does not matter if another is live. A THS follows the same
  rule with its heading mode. This is the answer to #108 (Decision 2).
- **GGA quality.** A GGA has a fix quality instead of a mode. Its position and altitude are `NoValidData` unless the quality
  is 1, 2, 4 or 5 (GPS, differential, RTK fixed, RTK float): 0 is no fix, 6, 7 and 8 are estimated, manual and
  simulated (Decision 2), and an empty or any other number is not known to be live. The other GGA rows
  are not changed by it (Decision 8).
- **Absent field.** A field that is absent (`None`) in a valid sentence gives no entry: the earlier value ages
  and goes stale. It never gives zero.
- **Altitude.** The antenna altitude of a GGA or a GNS is part of the same fix as the position and is
  `NoValidData` whenever the position is (Decision 13).
- **GSA fix mode.** The dilution of a GSA is `NoValidData` unless its fix mode is 2 or 3.
- **Compass.** The first field of an HDG is the reading of the compass; `headingMagnetic` is that reading plus the
  deviation (east positive), in [0, 2 pi). Without a deviation it is the reading as sent (Decision 12).
- **Not live comes before absent.** A position that is empty in a sentence whose mode or quality is not live
  gives `NoValidData`, not "no entry": a receiver that loses its fix sends empty fields, and it must fail over at
  once, not after the timeout.
- **Wind angle.** `angleApparent` and `angleTrueWater` are in (-pi, pi], negative to port, as Signal K defines
  them. VWR and VWT decode to that; an MWV decodes to [0, 2 pi), so its angle rows bring it to the same range
  (Decision 10).
- **Wind reference.** An MWV with reference `R` fills the apparent paths and one with `T` the true paths;
  without a reference, nothing (the angle means nothing without it).
- **Staleness.** The timeout of a path is the one of its rows (the table); `store_config` sets it. The default
  of the store (5 s) applies to a path without a row.
- **Priority.** `store_config` gives each path a priority list from the ranks of the rows, for the origins it
  is given: the origins of equal priority are taken together, and for them all the sources of rank 1 (one for each
  origin, in the order given), then rank 2, and so on (SPEC-0169). The
  talker is not known before a sentence arrives, so each place of the list is a pattern that
  stands for any talker (SPEC-0006, criterion 19; Decision 9). A source on a connection that was not given is
  kept as a reading and never selected (SPEC-0006, criterion 12).
- **Following.** The eleven paths under `navigation.gnss` follow `navigation.position`: `store_config` makes each origin a
  device, and these paths take their values only from the connection that the position comes from (SPEC-0063).

**The rows of SPEC-0068**: the date and time, the HDOP of a GSA, the last two fields of a GGA, the offset of a DPT, the
current of a VDR, the transducers of an XDR and the engines and shafts of an RPM. They are listed there and follow the
rules and criteria here.

## Acceptance criteria

Examples are the sentences of the tests of SPEC-0005 to SPEC-0012; times come from a `ManualClock`.

1. **Given** the table, **then** every row's path is a valid `Path`, every row's sentence is a supported type,
   no (sentence, field, path) occurs twice, every timeout is positive and the ranks of a path are 1, 2, 3 and
   so on without a gap.
2. **Given** a valid example sentence of each type in the table, parsed with `parse`, **then** `entries` gives
   exactly the values its rows say (numbers in SI, a `Position` for position), one entry for each row whose
   field is present, and none for any other path. One test case for each row, as data.
3. **Given** a void RMC, VTG, GLL, GNS, THS, MWV or ROT, **then** every row of
   that sentence gives `NoValidData` and no row gives a value. A void RPM does so only for the engine or shaft that it
   names (SPEC-0068).
4. **Given** a mode letter of `N`, `E`, `M`, `S` or an unknown letter on a GLL, RMC, VTG or THS, **then** its
   position, speed and course rows give `NoValidData`; for `A`, `D`, `F`, `P` and `R` they give the values. For a
   THS only `A` gives the value: the other letters are not heading modes and the decoder voids them (SPEC-0007).
5. **Given** a GNS with the modes `AN`, `DA`, `AS`, `EN`, `NN`, **then** its position and altitude give a value, a value,
   `NoValidData`, `NoValidData` and `NoValidData` respectively; the other GNS rows (satellites, HDOP,
   geoid separation...) are not changed by the mode, except that a GNS with no live system (`NN`) is void, so criterion 3
   applies to all its rows.
6. **Given** a field that is absent in a valid sentence, **then** there is no entry for its path, and an
   entry exists for each other row.
7. **Given** an MWV with reference `R`, then with `T`, then without one, **then** the entries are on the
   apparent paths, on the true paths, and none.
8. **Given** the source rule, **then** `GPRMC` read on connection `gps1` is the source `nmea0183:gps1:GPRMC`,
   the key is the own vessel and the path of the row, and an unsupported sentence gives no entries.
9. **Given** an RMC and a GLL with different positions on one connection, applied to a store built from
   `store_config`, **then** the snapshot's position is the RMC's, both sources are listed, and when the RMC
   goes silent for more than the timeout the GLL's position is selected (failover, SPEC-0006), then the RMC's
   again after the failback time.
10. **Given** `store_config`, **then** `navigation.position` has a timeout of 5 s, `environment.wind.angleApparent`
    2 s and `environment.water.temperature` 60 s; a path with no row has the default.
11. **Given** any `Sentence` that `parse` can return (a property test over the example sentences with
    arbitrary absent fields), **then** `entries` returns without panicking, and every `NoValidData` or value
    is on a path of the table.
12. **Given** the rows of one sentence type, **then** the mapping is data: adding a row is a line in `ROWS`
    and a test case, with no new branch in `entries` (checked by the tests of criterion 2 running over
    `ROWS` itself).
13. **Given** a GGA with a position and a quality of 1, 2, 4 or 5, **then** its position and altitude give a value; with 0, 6,
    7, 8, another number or none, `NoValidData`. Its other rows are the same for every quality, except
    `methodQuality` (SPEC-0053).
14. **Given** a store built from `store_config`, **then** a sentence from any talker on a given connection
    (`GPRMC`, `GNRMC`, `IIRMC`) can be selected with the rank of its type; two talkers of one type on one
    connection are taken in order of first arrival; of two connections of equal priority the first given is preferred at the
    same rank; and a sentence on a connection that was not given is never selected.
15. **Given** an MWV with an angle of 315 degrees, **then** its angle entry is -45 degrees in radians, equal to the one of
    a VWR of 45 degrees to port; 180 degrees stays pi, and 0 stays 0. The same holds for the reference `T` and a VWT.
16. **Given** a GGA, GLL or GNS whose position is empty and whose quality or mode is not live, **then** the
    position gives `NoValidData`.
17. **Given** an HDG of 98.3 degrees with a deviation of 10 degrees east, **then** `headingMagnetic` is 108.3 degrees; 88.3
    with 10 degrees west; 98.3 with no deviation; and the result stays in [0, 360) across north.
18. **Given** a GSA with a fix mode of 1 or none, **then** its dilutions and `fixDimension` (SPEC-0179) give `NoValidData`, whatever the field says.
19. **Given** a void MWV with reference `R`, **then** only the apparent paths give `NoValidData`; with `T`, only the
    true paths; with none or an unknown one, all four. So an instrument that alternates a valid apparent wind
    and a void true wind keeps its apparent wind.
20. **Given** an RSA whose starboard rudder is invalid, **then** `steering.rudderAngle` gives `NoValidData`; with no
    rudder sensor at all, no entry.

## Design

`Row { sentence: &'static str, field: &'static str, path: &'static str, timeout: Duration, rank: u8, read: fn(&Sentence) -> Read }`, with
`Read::Absent`, `Read::Value(Value)` and `Read::NotLive` (void or mode). The `read` function of a row is a
short function that names the field (`|s| rmc_speed(s)`); the modes and voids are decided once in a
helper, not in each row. `entries` runs the rows of the sentence's type. `store_config` builds a
`navcore::store::Config` from the rows and the origins.

## Budgets

None measured. `entries` allocates one `Vec` for each sentence, a dozen entries at most (the busiest
sentence is MDA with eight rows); nothing here is on a budget of `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later.

1. **A source is a connection, a talker and a sentence type.** Now: RMC and GLL from one receiver are two
   sources, ordered by rank. Alternative: one source for each device (`nmea0183:gps1:GP`), the sentence type
   chosen inside it. Trade-off: with one source for each device the store sees a single stream and the
   choice among sentences is hidden in this module, but then a failover between RMC and GLL inside a device
   would be invisible to the store and its events (SPEC-0006); with one for each sentence the store's
   priority and failover do the work, at the price of more sources (about 6 for a receiver that sends GGA,
   GSA, RMC, GLL, VTG, ZDA). Recommendation: one for each sentence type. Cost if wrong: renaming sources
   changes every stored key and every user's priority settings, so decide now.
2. **Estimated, manual and simulated data is "no valid data" in the store (#108).** Now: the mapping voids
   `E`, `M`, `S` and `N` for the position, speed and course of all five sentences; the decoders stay as they
   are (RMC and VTG already void them, GLL, GNS and THS keep them as typed values). Alternative: report them
   as values with a quality `Estimated` or `Simulated`. Trade-off: the alternative keeps dead-reckoned
   positions and lets a head say "simulated", but it needs a new quality in the store (SPEC-0006 has `Good`
   and `Suspect`) and a design frame; until then any head that reads the value could show it as live, which
   the charter forbids. Recommendation: void now, track the other as #174. Cost if wrong: a boat that relies on
   dead reckoning from an instrument that sends `E` sees no position from it until #174. The decoders and
   #108 are narrowed to making RMC and VTG keep `E`, `M` and `S` as typed values like the others, which is a
   change in SPEC-0008, and is part of #174.
3. **Timeouts are 2, 5, 10, 30 and 60 seconds by class.** 2 s: sensors that send at 1 Hz or faster and whose
   value changes quickly (heading, wind, rate of turn, rudder, speed through the water); 5 s: position,
   speed and course over the ground (receivers send at 1 Hz, the store default) and depth (a sounder sends at
   0.5 to 2 Hz, and an old depth is a danger); 10 s: GNSS quality figures (sent every second or every few);
   30 s: the log (it only grows); 60 s: temperature, pressure and humidity (senders repeat every 1 to 10 s,
   the value moves slowly). Each is about 3 to 5 times the sender's usual interval; none is measured.
   Alternative: one timeout of 5 s for all, which would show a 3 s old wind angle as fresh and drop a
   temperature that is only sent every 10 s. Recommendation: the classes, as data in `ROWS`, one line each to
   change. Cost if wrong: a stale value shown for too long (too long a timeout is the unsafe side) or a gap
   in a slow sensor; as the code grows, a class is a number in one place.
4. **The store time is the time the line was received, not the UTC time in the sentence.** Alternative: use
   the UTC time of the sentence for sentences that carry one (RMC, GGA, GLL, GNS, ZDA). Trade-off: sentence
   time is exact for a receiver but a clock set wrong, or a simulator, gives values that look old or new, and
   sentences with no time (most of them) would need the received time anyway. Recommendation: received time.
   Cost if wrong: a delay on the line (a slow network) counts as age that is not there; the transports' own
   timestamps (SPEC-0021) are the first thing to improve.
5. **MWV `T` and VWT map to the true wind over the water; MWD and MDA wind speed to `speedOverGround`.** The
   Signal K specification names a true wind angle and speed over the water (`angleTrueWater`, `speedTrue`)
   and over the ground. MWD and MDA give a wind from true or magnetic north, a direction over the ground, so
   their speed goes with `directionTrue`, as PGN 130306 does when it is north referenced (SPEC-0064). NMEA
   does not say which a theoretical wind of MWV `T` or VWT is; it is computed from the speed through the water
   on most instruments. Signal K's own NMEA 0183 parser maps MDA's speed to `speedOverGround` and MWD's to
   `speedTrue`. Alternative: keep MWD and MDA on `speedTrue`. Trade-off: that puts a ground speed beside an
   angle over the water, which differ by the current (#359). Recommendation: as written. Cost if wrong: an
   instrument that means water speed in MWD is shown as ground speed, corrected by changing two rows.
6. **A GNS position is void if any satellite system is simulated, manual or estimated.** Alternative: valid
   if any system is live. Trade-off: a receiver in simulation mode for one system sends a position that is
   at least partly invented; one live system and one simulated means the position may be a mix. The cost of
   a false "no data" is a short gap; the cost of showing an invented position as live is a wrong boat.
   Recommendation: any simulated, manual or estimated mode voids it. Cost if wrong: a receiver that
   reports `E` for a system it does not use loses its position; the rule is one function.
7. **The mapping lives in `ingest`, not in `navcore`.** `ingest` already depends on `navcore` (`navcore` may
   depend only on `engine-api` and `geodesy`, ADR-0014 and `tools/check-deps.py`); a mapping in `navcore` would
   have to know sentences. Alternative: a new crate for the mapping. Trade-off: a crate for one module costs
   a manifest and a place in the dependency rules for no gain. Recommendation: `ingest::mapping`. Cost if
   wrong: moving a module.
8. **A GGA position is live only for the qualities 1, 2, 4 and 5** (added while implementing). The first
   version of this spec had no rule for GGA, the preferred source of the position, so a simulator that sends
   quality 8 would have been shown as a live fix. Alternative: void only 0, 6, 7 and 8 and accept unknown
   numbers. Trade-off: some receivers send 3 (PPS) or 9 for a live fix; with the strict rule their GGA
   position is not used and the store takes the one of RMC, GNS or GLL. Recommendation: strict, the same as
   an undefined mode letter. Cost if wrong: one number added to one function. **What this does not do:** each
   sentence is judged alone, so a simulator that marks its GGA as simulated and also sends an RMC or a GLL with
   no mode field (before NMEA 2.3) still gets its position selected from those. SPEC-0073 withholds them.
9. **Priorities are patterns, not names** (added while implementing). The store never selects a source that is
   not in a path's list (SPEC-0006, criterion 12; the first version of this spec said it is kept as the
   lowest), and `store_config` cannot list `GPRMC`, `GNRMC`, `IIRMC` and so on, because the talker is known only when
   a sentence arrives. Alternatives: leave the talker out of the source's name (then two receivers behind one
   multiplexer become one source and the position jumps between them); or give the store the list again
   for each new talker (the store would need to change its settings while running). Recommendation: a pattern with
   any talker, a small addition to the store. Cost if wrong: one enum in `navcore`; no stored name
   changes.
10. **One range for the wind angle, in the mapping** (added while implementing). The decoders give the MWV angle in
    [0, 2 pi) and the VWR and VWT angles in (-pi, pi], and the first version of this spec put both on one path: a
    wind from 45 degrees to port would read 5.50 from one sentence and -0.79 from the other and jump on a failover.
    Alternatives: change the MWV decoder (SPEC-0009, and its encoder and tests), or let every reader accept
    both. Recommendation: here, in two rows. Cost if wrong: one function.
11. **`store_config` with no origins sets the timeouts only.** The store takes an empty priority list as "no list",
    so any source can be selected, in order of arrival. Alternative: select nothing. Trade-off: nothing is
    connected without an origin, so this matters only to a caller that forgets to pass them; data in
    order of arrival is what the store does without any settings. Recommendation: as is, documented on the function.
12. **The HDG heading is corrected for deviation** (a correction of the first version of this table, found in
    review). HDG sends the compass reading; Signal K defines `headingMagnetic` as `headingCompass` adjusted for
    `magneticDeviation`. The first version put the raw reading there, wrong by the deviation. Alternative: map it to
    `headingCompass` and let a later step add the deviation (#128); then a boat whose only heading is an HDG has
    no `headingMagnetic` until that exists. A missing deviation counts as zero, because compensated electronic
    compasses leave it empty. Recommendation: correct it here. Cost if wrong: one function.
13. **The altitude follows the position.** The first version let every other field of a GGA or GNS through whatever
    the mode, so a simulated altitude was stored as live. Alternative: void every row, satellites and HDOP too.
    Trade-off: a count of satellites and an HDOP are useful while there is no fix (they say why), and the geoid
    separation is a model's constant; the altitude is measured by the fix. Recommendation: the altitude only. Cost
    if wrong: `if_live` on three more rows.
14. **The navigation status (safe, caution, unsafe) of RMC and GNS does not void anything.** SPEC-0008 left it to the
    store. Many receivers send `V` always, meaning they do not provide it (my understanding, not sourced), so
    voiding on it would lose good positions; `C` and `U` ask for a caution, not for hiding the position. Alternative:
    void on `U`. Recommendation: keep the position; storing the status is #172, a caution from it is #127. Cost if
    wrong: an unsafe position shown without a warning until then.

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest::mapping::tests::the_table_is_well_formed` | unit |
| 2 | `ingest::mapping::tests::every_row_fills_its_path_from_an_example_sentence` | table-driven |
| 3 | `ingest::mapping::tests::a_void_sentence_gives_no_valid_data_on_every_row` | unit |
| 4 | `ingest::mapping::tests::a_mode_that_is_not_live_gives_no_valid_data` | unit |
| 5 | `ingest::mapping::tests::a_gns_with_several_modes` | unit |
| 6 | `ingest::mapping::tests::an_absent_field_gives_no_entry` | unit |
| 7 | `ingest::mapping::tests::the_wind_reference_picks_the_paths` | unit |
| 8 | `ingest::mapping::tests::the_source_and_the_key_of_an_entry` | unit |
| 9 | `ingest::mapping::tests::two_sentences_for_one_quantity_fail_over_in_the_store` | integration, with the store |
| 10 | `ingest::mapping::tests::the_store_config_has_the_timeouts_of_the_table` | unit |
| 11 | `ingest::mapping::tests::no_sentence_makes_entries_panic` | property |
| 12 | `ingest::mapping::tests::every_row_is_covered_by_a_test_case` | unit |
| 13 | `ingest::mapping::tests::a_gga_quality_that_is_not_live_gives_no_valid_position` | table-driven |
| 14 | `ingest::mapping::tests::any_talker_is_selected_by_the_rank_of_its_type` | integration, with the store |
| 15 | `ingest::mapping::tests::a_wind_angle_has_one_range_whatever_the_sentence` | table-driven |
| 16 | `ingest::mapping::tests::an_empty_position_that_is_not_live_gives_no_valid_data` | table-driven |
| 17 | `ingest::mapping::tests::an_hdg_heading_is_corrected_for_deviation` | table-driven |
| 18 | `ingest::mapping::tests::a_gsa_without_a_fix_gives_no_valid_dilution` | table-driven |
| 19 | `ingest::mapping::tests::a_void_wind_voids_only_its_reference`, `a_void_true_wind_does_not_blink_the_apparent_wind` | unit, integration |
| 20 | `ingest::mapping::tests::an_invalid_rudder_gives_no_valid_data` | table-driven |

## Out of scope

- Fields that are not numbers or positions: fix quality, navigation status and mode are in SPEC-0053.
- Every other field of the decoded sentences: SPEC-0068 has a row for it, or the reason why there is none. The navigation
  and route sentences: SPEC-0069.
- Estimated, manual and simulated data as such, not as "no data", and keeping `E`, `M`, `S` in RMC and VTG: #174.
- The NMEA 2000 typed decoders (SPEC-0028 and the groups to come) fill the same paths: one mapping spec each,
  with #81. AIS fills other vessels: SPEC-0066.
- Building the connections and the engine that applies the entries: #149. Plausibility checks: #120.

## Sources

- The Signal K specification, version 1.7.0, vessel data model (`signalk.org/specification/1.7.0/doc/vesselsBranch.html`),
  Apache-2.0: the path names, their units and what they mean, checked for each path of the table, except
  `navigation.gnss.verticalDilution`, which it does not list (so it is not mapped), and
  `environment.outside.relativeHumidity`, which the page names as the replacement for the deprecated
  `humidity`.
- SPEC-0005 to SPEC-0012 and SPEC-0015: what each field of the decoded sentences means; this spec adds no
  reading of the NMEA standard (ADR-0026).
- Not checked against a source: whether MWV `T`, VWT and MWD speeds are over the water or the ground
  (Decision 5), and the typical intervals behind the timeouts (Decision 3). Both are marked as guesses
  there.
