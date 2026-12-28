# SPEC-0181: What a GNSS receiver says about itself

- **Charter job:** Navigate, Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0027
- **Issue:** #255
- **Builds on:** SPEC-0063 (quality follows the position), SPEC-0099, SPEC-0110 (limits)

## User story

As a skipper, I want to know how good my receiver thinks its fix is, which satellites it sees and whether its
antenna is broken, so that I can judge the position and the anchor watch before I trust them.

## Behaviour

### Position error

A new path `navigation.gnss.positionError`, metres, the receiver's own estimate of its horizontal error.

| From | Value | Rank |
| --- | --- | --- |
| GST | root of the sum of the squares of the latitude and longitude deviations; absent if either is | 1 |
| PGRME | the horizontal error | 2 |

It follows `navigation.position` (SPEC-0063), so it is always the error of the receiver whose position is
used. Timeout 10 s. A limit (SPEC-0110) on this path warns of a poor fix; there is no built-in figure.

### Satellites in view

One list for each device: for each satellite its system, number, elevation, azimuth, signal strength, and
whether it is used in the fix, each absent when not said. From GSV (joined over its sentences, one set for each
talker and signal) with GSA for "used", and from PGN 129540. A satellite reported on several signals is one
entry with the strongest signal. Each complete set replaces only the last one of its talker and signal, and
the device's list is all of them merged, so a GLONASS or second-signal set never wipes the GPS one. A GSA,
often of talker `GN`, marks satellites by its system identifier, or else by the number's range. A list not heard for 10 s is dropped. At most 8 devices and 96 satellites
each.

### Receiver messages

The last 8 different TXT messages of each device, with the time last heard, for 24 h.

A TXT that says the antenna is open or shorted (`ANTENNA OPEN`, `ANTENNA SHORT`, `ANTSTATUS=OPEN`,
`ANTSTATUS=SHORT`, case ignored) raises a caution `gnss.antenna`, subject the device. It ends on `ANTENNA OK`
or `ANTSTATUS=OK` from that device, and is unknown when the connection is lost or removed. Silence alone says nothing: many receivers send a TXT only
once.

### Not kept

GBS and GRS (per-satellite fault and residual figures of a receiver's integrity check): no client or alarm
uses them, and `navigation.gnss.integrity` already carries the receiver's verdict.

## Acceptance criteria

1. **Given** a GST, **then** `positionError` is the combined deviation; with one deviation absent, nothing.
2. **Given** a PGRME and a GST from one device, **then** the GST's value is used.
3. **Given** two receivers, **then** the error is always that of the one whose position is selected.
4. **Given** a limit on `positionError`, **then** it raises and ends as any limit.
5. **Given** a GSV of three sentences and a GSA, **then** one list with the used ones marked; a lost sentence
   gives no half list. A GSA without a system identifier speaks of its talker's constellation, or for a talker of
   several, of those its numbers belong to (1 to 64 GPS, 65 to 96 GLONASS).
6. **Given** PGN 129540, **then** the same list.
7. **Given** 10 s of silence, or an engine that stopped, **then** the list is gone.
8. **Given** each antenna text, **then** one caution; repeated, no second one; then an OK, it ends.
9. **Given** another TXT, **then** it is readable and raises nothing.
10. **Given** more devices, satellites or messages than the limits, **then** the limits hold.
11. **Given** any input, **then** nothing panics.

## Design

No UI.

- `ingest::mapping`: two rows for the new path; `positionError` joins the following paths; the path gets a
  contract (0 or more) in `navcore::contract`.
- Satellites and messages are records of the store (ADR-0013, Records), not paths: `Record::Sky` and
  `Record::ReceiverText`, kept in a new `navcore::receivers` with the limits above.
- `engine-api`: `View::receivers()` gives, for each device, its source, satellites with age, and messages.
  `Satellite { system, number, elevation, azimuth, snr_db, used }`.
- The GSV assembler of SPEC-0016 runs in `ingest::receive::Sentences`, one for each connection.

## Budgets

`[store]` in `goals/budgets.toml`: a satellite list replaces the last one in place and publishes at most once
a second for each device.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::mapping::tests`, `navcore::store::tests` | unit |
| 4 | `engine::limits::tests` | unit |
| 5, 6 | `ingest::receive::tests::sky` | unit |
| 7 to 10 | `navcore::receivers::tests` | unit, manual clock |
| 11 | the `receive` and `n2k_map` fuzz targets | fuzz |

## Out of scope

- A screen for it: #621.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One new path, `navigation.gnss.positionError`.** Signal K has none. Alternative: keep it only in the
   receiver record, and then no limit can watch it. Cost if wrong: a path to rename.
2. **GST and PGRME are shown as one figure** although their makers define the estimate differently (GST is one
   standard deviation, Garmin does not say). Alternative: two paths. Cost if wrong: a limit tuned on one
   receiver is looser or tighter on another.
3. **Only antenna faults raise an alert.** TXT is free text, so other messages are kept and not judged.
   Cost if wrong: a fault worded another way is readable but silent.
4. **No `gnss.accuracy` alert of its own.** #255 names one; a limit the skipper sets does it, and no one
   figure suits every boat.

## Sources

SPEC-0016 (GSV), SPEC-0017 (GSA, GST), SPEC-0018 (TXT, PGRME). Antenna texts: the wording #255 quotes and the
`ANTSTATUS=` form of u-blox receivers; the implementer adds a recorded or cited line for each before using it.
