# SPEC-0068: The remaining sentence fields in the store

- **Charter job:** Monitor, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014

## User story

As a skipper, I want every instrument reading that my boat's network sends to be used where the app has a place for it, and to
know which ones are not used and why.

## Coverage goal

SPEC-0031 left decoded fields without a row (#173). This spec goes through all of them: a field gets a row here, or is in the list
of fields that are not stored, with the reason. Sentences about a waypoint, a leg or a route are SPEC-0069. After both, #173
is done.

## New rows

They follow the rules of SPEC-0031. Units are SI. Paths are those of the Signal K schema.

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| RMC | date and time | `navigation.datetime` | 5 s | 1 |
| ZDA | date and time | `navigation.datetime` | 5 s | 2 |
| GSA | HDOP | `navigation.gnss.horizontalDilution` | 10 s | 3 |
| GGA | differential age | `navigation.gnss.differentialAge` | 10 s | 2 |
| GGA | differential station | `navigation.gnss.differentialReference` | 10 s | 2 |
| DPT | depth plus a positive offset | `environment.depth.belowSurface` | 5 s | 2 |
| DPT | depth plus a negative offset | `environment.depth.belowKeel` | 5 s | 2 |
| DPT | positive offset | `environment.depth.surfaceToTransducer` | 5 s | 1 |
| DPT | negative offset, without its sign | `environment.depth.transducerToKeel` | 5 s | 1 |
| VDR | set, true | `environment.current.setTrue` | 5 s | 1 |
| VDR | set, magnetic | `environment.current.setMagnetic` | 5 s | 1 |
| VDR | drift | `environment.current.drift` | 5 s | 1 |
| XDR | roll | `navigation.attitude.roll` | 2 s | 1 |
| XDR | pitch | `navigation.attitude.pitch` | 2 s | 1 |
| XDR | air temperature | `environment.outside.temperature` | 60 s | 3 |
| XDR | water temperature | `environment.water.temperature` | 60 s | 3 |
| XDR | barometric pressure | `environment.outside.pressure` | 60 s | 2 |
| XDR | salinity | `environment.water.salinity` | 60 s | 1 |
| RPM | engine 0 to 4 | `propulsion.engine0.revolutions` to `engine4` | 5 s | 1 |
| RPM | shaft 0 to 4 | `propulsion.shaft0.revolutions` to `shaft4` | 5 s | 1 |

## Rules

- **Time.** The store gets a new kind of value, `Value::Time`: milliseconds since 1970-01-01 UTC. It is the time that the receiver
  said, at the moment the line was received: a reader adds the age. It is a reading like any other. Nothing in the store
  uses it as a clock (SPEC-0031, Decision 4). A fraction of a millisecond is dropped. A sentence without its date or its time gives no entry. A void RMC gives "no valid
  data".
- **Depth.** An offset of zero or none gives only the depth below the transducer, as now. With an offset and no depth, the two offset
  rows still have a value. A depth below the keel that comes out negative is given as it is: the keel is in the mud, or the sounder sends 0 when it has
  no echo, which cannot be told apart here.
- **HDOP of a GSA** needs a fix mode of 2 or 3, as its PDOP does, and follows the position (SPEC-0063).
- **XDR.** One sentence has several groups. A row takes the first group that measures its quantity and has its role (SPEC-0033). For
  salinity the quantity is enough, because nothing else on a boat is salt water.
- **RPM.** A void RPM gives "no valid data" only for the engine or shaft it names, which the decoder must keep for a void sentence as it
  does for a wind reference (SPEC-0031, criterion 19). One that names none, or that has an unknown letter there, gives no entry and no error. A valid one without a source or a
  number gives no entry. The number is the sender's.
- **GGA** decodes its last two fields, which it skipped until now, with the limits of GNS. One that is outside them is absent and
  never rejects the sentence: a GGA is the first choice for the position, and must not be lost for a station number.
- **Differential station** of a GGA or a GNS: only with an age. Over 700 GGA lines in the recordings end in `,,0000`, which is no station.

## Not stored

| Field | Why |
| --- | --- |
| GST, GBS, GRS, PGRME, all: errors of the fix, suspect satellite, residuals | no path; #255 |
| GSV satellites in view; GSA satellites, selection, fix mode, vertical dilution, system | no path; #255. The fix mode already decides whether the dilutions count |
| TXT | text for a person, no path; #255 |
| RMC, ZDA with second 60 (a leap second) | the decoder rejects the whole sentence, so that second has no time and the next one has |
| VLW distances over the ground | no path, and the two log paths are distances through the water. Tracks give the distance over the ground |
| ZDA local zone | many receivers send 00 when it is not set, so 0 cannot be told from "unknown" |
| Time without a date (GGA, GLL, GNS, GST, GBS, GRS, PASHR, BWC, BWR, ZTG, ALR) | the date would be a guess around midnight, and RMC or ZDA comes with it |
| MDA and XDR absolute humidity | no path; it follows from the temperature and the relative humidity |
| RSA port rudder | one path; SPEC-0031 uses the starboard one, which is also the single one |
| RPM propeller pitch | no path for a pitch in percent |
| OSD, all | the ship data of a radar: a copy of what the compass, log and receiver say themselves, or typed in by hand |
| PASHR, all | Decision 6 |
| PGRMZ, altitude and fix | above sea level by a barometer or a fix, not said which; GGA has both |
| Mode of VTG and THS | they decide whether the speed, course and heading are live; the method of the fix comes from GGA, GNS, RMC and GLL |
| Mode of APB, RMB, XTE, BWC, BWR and WCV | it decides whether the sentence is void (SPEC-0069) |
| XDR groups without a known name (outside humidity too), and other quantities | nothing says what is measured, unless the user does (SPEC-0075), for the types that it lists; #271 |
| ALR, ACK | alarms of other devices: #127 |
| DSC, DSE | distress calls: #287 |
| VDM, VDO | targets: SPEC-0066 |
| Sentences that are not decoded | #80 |

## Acceptance criteria

1. **Given** a valid example of each sentence, **then** each new row fills its path with the value in SI, and the criteria of SPEC-0031 that run
   over the whole table (well formed, void, absent, timeouts, every row tested) hold for it.
2. **Given** a ZDA of 2024-02-29 23:59:59.25, **then** `navigation.datetime` is 1709251199250. An RMC of the same instant gives the same value. Without a
   date or without a time there is no entry.
3. **Given** a DPT of 5 m with an offset of 0.5, -1.5, -6, 0 and none, **then** below the surface is 5.5 m, below the keel 3.5 m and -1 m, and the
   last two give only the depth below the transducer. The offset itself is 0.5 m to the surface, 1.5 m and 6 m to the keel, also when the
   depth is empty.
4. **Given** a GSA with fix mode 1, **then** its HDOP is "no valid data".
5. **Given** an XDR with roll, pitch, a cabin temperature and a barometer, **then** three paths are filled and the cabin temperature none. **Given** two
   groups with one role, **then** the first is used.
6. **Given** an RPM of 1800 for engine 1, **then** `propulsion.engine1.revolutions` is 30 Hz. Engine 5 gives no entry. A void one for shaft 2 gives "no
   valid data" for shaft 2 only.
7. **Given** a GGA with an age of 2.5 s and station 120, **then** both are decoded and stored; empty ones give no entry. An age of `x`
   or a station of 99999 leaves the position as it is. A station `0000` without an age gives no entry, for a GGA and a GNS.
8. **Given** the engine binary, **then** it prints a time as `2024-02-29T23:59:59.250Z`, and each new path with its unit.
9. **Given** a new variant of `Sentence`, **then** a test that matches all of them without a wildcard does not compile until it is said to have a
   row or not. Fields are checked by review.
10. **Given** the benchmark of the store, **then** `Value` is still `Copy` and the budgets of `[store]` hold.

## Design

`navcore::store::Value::Time(i64)`. New rows in `ingest::mapping::ROWS`. `Gga` gets `differential_age` and `differential_station`. `Rpm` gets
the engine or shaft of a void sentence. No dependency.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **Only paths of the Signal K schema** (as in SPEC-0053, Decision 3). Alternative: paths of our own for the errors of the fix and the satellites.
   Trade-off: nobody else would read them, and no screen of ours does yet. Recommendation: wait for the first reader (#255). Cost if wrong: rows
   are added.
2. **The time is a value of its own kind.** Alternative: a number of seconds, which prints and converts like a length, and
   which a reader could take for an age. Cost if wrong: one variant.
3. **The time of an old receiver may be wrong by 19.7 years** (the week counter of GPS wraps). It is stored as sent, and judging it is for the
   plausibility checks (#120). Alternative: refuse dates before the year of the build, which also refuses every old recording. Nothing
   uses the time yet; whoever does must know this. Cost if wrong: one condition.
4. **Engines and shafts 0 to 4, by the sender's number.** The table stays data with fixed paths. NMEA 0183 numbers from the centre line: odd to
   starboard, even to port, 0 for one alone or in the middle, so 4 is enough for four engines. NMEA 2000 numbers them differently; giving both the same
   name belongs to the mapping of its engines. Alternative: `port` and `starboard` now. Cost if wrong: the paths are renamed.
5. **A depth below the keel from DPT comes after DBK.** DPT adds an offset that somebody typed into the sounder; DBK says it directly, though most likely
   from the same number. Cost if wrong: two ranks.
6. **PASHR is not used.** Its two status flags have no documented meaning (SPEC-0018, Decision 5), so a heading or a roll from a unit that is not
   ready would look live, and before NMEA 2000. The second flag is 0 in every recorded line. Alternative: use it without looking at the
   flags. Boats rarely have such a unit. Cost if wrong: three rows.
7. **RMC before ZDA for the time.** An RMC says when it is void; a ZDA cannot, and may come from the free-running clock of a receiver without a fix. The
   ZDA is still used when there is no valid RMC, because such a clock is usually right to a second. Cost if wrong: a rank.
8. **Set and drift are three values,** where the schema has one object, `environment.current`, with those three inside. It is what SPEC-0064 did for the
   attitude. With two senders, the set could come from one and the drift from the other for up to 5 s, when one of them stops. Alternative: an
   object value. Cost if wrong: three paths.

## Changes to merged specs

Edited with the code: SPEC-0005 (GGA fields), SPEC-0010 (RPM), SPEC-0006 (`Value::Time`), and SPEC-0031 (the rows, criterion
3 for the RPM, criterion 18 for the HDOP, the station of a GNS, and "Out of scope").

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `ingest::mapping::tests` | table-driven |
| 7 | `ingest::nmea0183::parse::tests`, `ingest::mapping::tests` | unit |
| 8 | `engine::report::tests` | unit |
| 9 | `ingest::mapping::tests::every_sentence_is_mapped_or_listed` | unit |
| 10 | `crates/navcore/benches/store.rs` | benchmark |

## Out of scope

- Fix errors, satellites and receiver texts: #255. Unnamed transducers: #256.
- Setting the clock of the computer or of the timeline from the received time: it needs the plausibility check first (#120).

## Sources

The Signal K schema, version 1.8.6 (npm package `@signalk/signalk-schema`, Apache-2.0), for every path named or missing here. The offset of
DPT, the paths of VDR and the time of ZDA as in `@signalk/nmea0183-signalk` 3.22.3 (Apache-2.0), read for behaviour only.
