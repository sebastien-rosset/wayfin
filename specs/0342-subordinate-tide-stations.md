# SPEC-0342: Subordinate tide and current stations

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007
- **Issues:** #1271 (tracker #988). Builds on SPEC-0256 and SPEC-0300.

## User story

As a skipper or racer, I want the turns of the tide at the places NOAA gives only as offsets from
another station, so that I have them where I am and not only where a gauge stands.

## What this is

NOAA publishes a **subordinate station** as the time and height (or speed) offsets from a reference
station. A download of NOAA's stations (SPEC-0256) now keeps them too, each with its offsets and the
constants of its reference, so that it needs no other station to be kept.

- A subordinate tide station: each high and low water of the reference is moved by the station's time
  offset for highs or for lows, and its height multiplied by the ratio or shifted by the difference
  (which NOAA gives in feet).
- A subordinate current station: each maximum flood and ebb is moved by its offset and its speed
  multiplied by its ratio; each slack is moved by the offset for slacks before flood or before ebb,
  after the maximum that follows it. The flood direction is the station's own.

NOAA's list also calls a few current stations subordinate that have constants of their own, and its
predictions for them follow those constants, not the offsets. Such a station is kept like any
station with constants.

A subordinate station has turns only. NOAA defines no height or speed between them, so `predict`
refuses it, and the route check does not count its water (SPEC-0283).

## Acceptance criteria

1. **Given** an area with subordinate stations, **when** it is downloaded, **then** they are kept and
   listed with the id of their reference, and the reference's constants are fetched once.
2. **Given** a subordinate station, **then** its events are NOAA's published ones, each within 15
   minutes and 3 cm, or 0.05 m/s for a stream.
3. **Given** a subordinate station, **when** heights or speeds at times are asked, **then** it is
   refused with the reason.
4. **Given** a subordinate station, **then** a route check does not take water levels from it.
5. **Given** offsets that cannot be read (another reference type, no number), **then** the station is
   named as failed and the others are kept; the parser never panics.
6. **Given** a current station that NOAA lists as subordinate and gives constants for, **then** it is
   predicted from them: its events are NOAA's published ones, and speeds at times are given.
7. **Given** a view that draws a curve, **then** it takes the nearest station with constants and not a
   subordinate one.

## Decisions

- Heights between the turns are not interpolated: NOAA publishes none for these stations.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3, 4 | `engine::tides::tests::subordinate_stations_give_the_published_turns` | integration |
| 5 | `engine::tides::noaa::tests::offsets_that_cannot_be_used_are_refused`, fuzz `noaa_tides` | unit, fuzz |
| 6 | `engine::tides::tests::subordinate_stations_give_the_published_turns` | integration |
| 7 | `mapview::timeline::lanes::tests::a_subordinate_station_is_passed_over_for_the_curve` | unit |

## Out of scope

- Open Waters' subordinate stations, and NOAA's stations marked weak and variable: #1342.
