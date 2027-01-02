# SPEC-0313: lanes of the time slider show wind, waves, current and tide over time

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1277

## User story

As someone choosing when to go, I want to see wind, waves, current and tide over the times of the
slider, so that I can pick a time without reading tables.

## What this is

- Rows above the ruler of SPEC-0310, each one quantity at one place: the middle of the map.
- Their logic is `mapview::timeline::lanes`, which reads the forecasts and tide stations the engine
  keeps (`engine-api` `ForecastRead` and `TideRead`). It downloads nothing.
- Speeds are in knots, heights in metres. Directions are from true north.

## Acceptance criteria

1. **Given** the start, **then** the lanes are wind, waves and tide. Each of wind, waves, current
   and tide can be removed and added again, and appears at most once.
2. **Given** a ruler, **then** a lane's symbols are at round times of UTC, at least 70 pixels
   apart, so that they move with the ruler.
3. **Given** wind, **then** it is drawn as barbs: the shaft points to where the wind comes from,
   with, on its right (its left south of the
   equator), a flag for 50 knots, a long tick for 10, a short one for 5, and a circle below 2.5. The
   speed is written under each. It can be drawn as a curve instead.
4. **Given** waves, **then** their height is drawn as a curve, and can be drawn as arrows that
   point where the waves travel. The value is the height and, where known, the period.
5. **Given** a current, **then** it is drawn as arrows that point where the water goes, with the
   speed under each, and can be drawn as a curve; below 0.2 knots it is slack. It comes from a
   current forecast that has a value there on the ruler, and otherwise from the nearest stream station within
   20 nautical miles, whose flood and ebb are named. Where arrows would be more than 3 hours apart,
   and so skip turns of the tide, it is a curve; on a span too long for that, nothing is drawn.
6. **Given** a tide, **then** the height at the nearest station within 20 nautical miles is drawn
   as a curve. The value says whether it is rising or falling, and the lane names the station, its
   distance and the datum. On a span too long to show each tide, no curve is drawn.
7. **Given** several forecast datasets, **then** a lane takes all its values from one: the latest
   run that has a value at the view time, and otherwise the latest that has one on the ruler. Of
   currents, the shallowest comes before the latest.
8. **Given** times past a forecast's ends, **then** that part of the lane is hatched; **given** no
   value there, it is blank. Nothing is extrapolated. The value at the view time says which, and a
   lane with no data says so.
9. **Given** a lane with data, **then** it names its source and its age or distance, and the panel
   gives the credit that the source's licence requires.
10. **Given** the map is moved, **then** the lanes are read at its new middle once it stops, and the
    panel writes where that is. A folded slider has no lanes.
11. **Given** an engine with no date, **then** no lanes are read.
12. **Given** a window at least 900 logical pixels wide, **then** a lane's name and value are beside
    it and the way it is drawn can be changed there; narrower, they lie above it. The way a lane is
    drawn can be changed in the list of lanes at any width. Every control is at least 44 pixels
    high.

## Design

`design/time-slider/screens/`: `Main`, `Lanes`, `ShowAs`, `Phone`. The sky lane, the choice of
place, the route and the light bands of those screens are out of scope.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 9, 11 | `mapview::timeline::lanes::tests` | unit |

Criteria 10 and 12 are checked by hand and screenshots on a desktop window.

## Out of scope

- The sky lane: #1277, once cloud and rain are kept (#1284) and #1280.
- Keeping and reordering the lanes: #1277.
- A place other than the middle of the map (the boat, a pin), and a route: #1278.
