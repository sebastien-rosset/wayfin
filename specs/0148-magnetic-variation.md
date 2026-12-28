# SPEC-0148: Magnetic variation from a built-in model

- **Charter job:** Plan, Navigate, Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0013 (derived values), ADR-0029 (settings)
- **Builds on:** SPEC-0006 (store), SPEC-0031 and SPEC-0064 (what instruments send), SPEC-0076
  (settings and data directory), SPEC-0086 (engine-api), SPEC-0098 (true wind)

## User story

As a sailor with a magnetic compass and no instrument that sends variation, I want the variation where I am,
and where I plan to go, with no network, so that my headings and my plan are right.

Variation is the marine word for magnetic declination: the angle from true to magnetic north, east positive.
Deviation is the error of the boat's own compass, which no Earth model predicts.

## Behaviour

**The model.** The World Magnetic Model (WMM2025, NOAA and BGS, degree 12, public domain) gives the
variation and the horizontal field strength at a position, height and date. Its coefficient file is in the
`geodesy` crate and built into the program. The engine uses height 0.

**Earlier years.** WMM2015v2 (2015.0) and WMM2020 (2020.0) are built in too, so that a recording from those
years has the variation of its time. Each date is answered by the model with the latest epoch not after it,
among these, the current built-in model and the file of the data directory. The date of a recording is the
one its receiver sent; a recording that sends none is computed for the engine's date. Before 2015
there is no value, and what instruments recorded stands.

| Case | Result |
|---|---|
| Date before the earliest model's epoch | no value |
| Date in the five years from the epoch | value |
| Date after them | value, marked out of date |
| Horizontal field under 6000 nT | value, marked unreliable for a compass (NOAA's caution zone) |
| Horizontal field under 2000 nT | no value (NOAA's blackout zone) |

The uncertainty of the variation, one standard deviation, is `sqrt(0.26² + (5417 / H)²)` degrees with `H`
the horizontal field in nT. The models of 2015 and 2020 have the figures NOAA published with them: `0.23` and `5430`, `0.26` and `5625`.

**As a library.** `geodesy::magnetic` needs no engine, live input, clock, data directory or network. A
model is made from the built-in coefficients or from the bytes of a file, does not change after, and may be
shared between threads, as a route planner that asks many times needs. The caller always gives the position,
height and date.

**Courses of a leg.** For a leg (great circle or rhumb line), a distance along it and a date, it gives the
true course there, the variation and the magnetic course, which is the true course less the variation, in
`[0, 360)` degrees. A planner asks at the places and times it expects the boat to be: on a long leg both the
true course of a great circle and the variation change, so one magnetic course does not serve the whole leg.
This is the course over the ground. The heading to steer also depends on current, leeway and deviation,
which this spec does not compute. Magnetic courses are computed when asked and never saved with a route, as
they depend on the date.

**Other model files.** The data directory may hold coefficient files of degree 12 or 133 (the high
resolution model), each named `WMM*.COF`, such as `WMM.COF` and `WMMHR.COF`. The terms of a file say its
degree, whatever its name. Each joins the built-in models and answers the dates of its years, so that a file of
later years leaves the present ones to the models that had them. Among models of one epoch, the higher degree is
used, then a file before a built-in one. A file that cannot be read, or that a built-in model of its epoch and
degree was released after, is not used and is reported like a bad setting. The files are read at start, and a
running engine reads them again when they change (SPEC-0174).

**Live value.** While the own position is fresh and good, the engine publishes
`navigation.magneticVariation` from the source `derived:magnetic-model`, computed at that position for the
engine's date (SPEC-0153), or with none the date of `navigation.datetime`; while a log is played, the
log's. It carries the time of the position and goes
stale when the position does.

**Which value wins.** The setting `navigation.variation_source` is `model` (the default) or `instruments`,
and applies after a restart. It says which is selected when both are live. The other stays visible, and is
selected when the first is not live.

**Use by other computations.** The computed variation is an input like a measured one: with a magnetic
heading it gives the true heading to the anchor watch and to the true wind over the ground. This is an
exception to SPEC-0098's rule that a computed value is no input, and it cannot loop, as the model's only
inputs are position and time.

**Cautions.** While the computed value is published: one caution when the model is out of date, one when the
position is in the caution zone. Each clears when it no longer holds. An out-of-date value keeps good
quality, so that headings built on it do not disappear.

**For clients.** `engine-api` answers the variation at any position and date: variation, horizontal field
(tesla), uncertainty, model name, last date it is valid for, and the two marks, or why there is no value.
It answers the courses of a leg in the same way.
The command-line tool has `variation LAT LON [DATE]`, which prints the variation in degrees east or west,
the uncertainty, the model and any mark. The default date is today.

## Acceptance criteria

1. **Given** each of NOAA's published WMM2025 test values, **then** the variation is within 0.01° and the
   horizontal field within 1 nT (where that field is under 2000 nT, the model's field is so and no
   variation is given).
2. **Given** a date before the epoch, **then** there is no value; **given** a date past the five years,
   **then** there is a value marked out of date.
3. **Given** a horizontal field under 2000 nT, **then** there is no value; **given** one from 2000 to
   6000 nT, **then** the value is marked unreliable for a compass.
4. **Given** a horizontal field of 20 000 nT, **then** the uncertainty is 0.375° within 0.001°.
5. **Given** a coefficient file, **then** a good one is read; one that is cut short, has a line that is not
   numbers, a value that is not finite, a degree that is not 12 or 133, a term twice or
   a term of its degree missing is refused with a
   reason. No input makes the reader panic (fuzz target).
6. **Given** a model file, **then** it answers the dates from its epoch to the next one among the models;
   **given** one that cannot be read, or one released before the built-in model of its epoch and degree, it is not
   used and the problem is reported.
7. **Given** a fresh position, **then** the variation at it is published from `derived:magnetic-model`;
   **given** the position goes stale or is not good, **then** the value goes stale no later.
8. **Given** an instrument and the model both live, **then** the setting says which is selected; **given**
   the selected one stops, the other is selected.
9. **Given** a magnetic heading, apparent wind, COG and SOG, a position and no instrument variation,
   **then** the true wind over the ground is computed, and the anchor watch has a true heading.
10. **Given** an out-of-date model, or a position in the caution zone, **then** the matching caution is
    raised while the computed value is published and cleared after.
11. **Given** a position and date, **then** `engine-api` gives the model's answer or the reason there is
    none, with no network and no live input.
12. **Given** `variation LAT LON DATE`, **then** the tool prints what criterion 11 gives; a position or date
    that does not read is an error and a failing exit.

13. **Given** only the `geodesy` crate, a position and a date, **then** the variation is computed with no
    engine; **given** one model used from several threads, each gets the same answers.
14. **Given** a leg, a distance along it and a date, **then** the true course is that of the leg there, the
    variation is the model's there on that date, and the magnetic course is their difference in
    `[0, 360)`; a distance before the start or past the end is refused; a place or date with no variation
    still gives the true course, and why there is no magnetic one. `engine-api` gives the same answer.

15. **Given** NOAA's WMMHR2025 coefficient file, **then** it reads as a model of degree 133 that meets
    each of its published test values as in criterion 1, with the uncertainty `sqrt(0.25² + (5205 / H)²)`
    degrees. A file of degree 12 keeps the formula above.
16. **Given** model files in the data directory, **then** each date is answered, of them and the built-in
    models, by the one with the latest epoch not after it, among equal epochs the higher degree, a file before a
    built-in one. **Given** files of two epochs, each date is answered by the model of its years, whatever the
    files are named after `WMM`.
17. **Given** a date, **then** the model with the latest epoch not after it answers. **Given** a date from
    2015.0 to 2025.0, **then** its variation is that of WMM2015v2 (before 2020.0) or WMM2020, meeting their
    published test values; **given** an earlier one, there is no value. A file for later years leaves the
    years before it to the built-in models.

## Design

No screen. `geodesy::magnetic` holds the evaluation and the file reader (pure, no new dependency). The
engine publishes the value and gives the file from the data directory. The settings schema gains
`navigation.variation_source`. The coefficient and test value files are copied unchanged from NOAA (the 2015 values are the text of its PDF), with a
note of their source, date and checksum beside them. They are not under `third-party-data/`, which never
ships.

## Budgets

No entry of `goals/budgets.toml` changes. One evaluation is at each tick of the store while there is a position: 90 terms, about 1 µs on a
development machine, or 9 044 terms, about 80 µs, with the high resolution model.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4 | `geodesy::magnetic::tests` | unit, property |
| 5 | `geodesy::magnetic::tests`, fuzz target `magnetic_model` | unit, fuzz |
| 6 | `engine::magnetic::tests` | unit |
| 7, 8, 10 | `engine::inputs::tests` | unit |
| 9 | `engine::inputs::tests` | unit |
| 11 | `crates/engine/tests` | integration |
| 12 | `crates/cli` binary tests | integration |
| 13 | `crates/geodesy/tests/magnetic_threads.rs` | integration |
| 14 | `geodesy::magnetic::tests`, `crates/engine/tests` | unit, property, integration |
| 15 | `geodesy::magnetic::tests` | unit |
| 16 | `engine::magnetic::tests` | unit |
| 17 | `geodesy::magnetic::tests`, `engine::magnetic::tests` | unit |

## Out of scope

- Fetching a newer model: #544 (SPEC-0174).
- A true or magnetic display setting and labels on screens: #545.
- Magnetic bearings in the active course and in output sentences: #546.
- Variation for dates before 2015: instruments only. IGRF goes back to 1900 but needs a second file format
  and interpolation between its five-year sets, which old recordings do not yet justify.
- Compass deviation, a deviation card or swinging the compass: #15.
- Local magnetic anomalies: no global model resolves them. Where a chart notes one, showing it is chart
  portrayal.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **The model wins over instruments by default.** An instrument's table may be years old. The alternative is
   instruments first, as for true wind: it agrees with what an autopilot shows. Cost if wrong: bearings differ
   from the pilot's by the gap between the two tables, until the setting is changed.
2. **An out-of-date model keeps good quality, with a caution.** A suspect value is not used by other
   computations, so marking it suspect would take the true heading from a boat with only a magnetic compass.
   The alternative is to stop computing. Cost: after 2029 the error grows until a newer file is installed.
3. **A setting, not a priority list.** The source priority is built from tables and cannot be edited yet.
4. **A file in the data directory answers the years of its epoch.** It cannot override a newer program: a later
   built-in model answers its own years, and an earlier release of the same model is refused. The uncertainty formula follows the degree of the file,
   which may not be exact for a later model.
5. **WMM2025 is built in; WMMHR2025 is read from a file.** The high resolution model differs by 0.03° to
   0.18° on average at points along some coasts, and at most 0.62° off Norway, for 534 kB more program and
   an evaluation about 80 times as long.

6. **A leg is asked at a distance and a date.** The caller knows when the boat will be there. The
   alternative is to take a departure time and a speed and return a table along the leg, which belongs to
   passage planning, where speed comes from polars and weather.

## Sources

[World Magnetic Model](https://www.ncei.noaa.gov/products/world-magnetic-model) (public domain, validity,
files), [accuracy and limitations](https://www.ncei.noaa.gov/node/7141) (uncertainty and zones),
[WMMHR](https://www.ncei.noaa.gov/products/world-magnetic-model-high-resolution). Read 2026-12-26 through a
reader of stored copies.
