# SPEC-0356: a lane of the time slider shows the sky over time

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1277

## User story

As someone choosing when to go, I want to see at a glance whether the sky is clear, cloudy, wet or
foggy over the times of the slider.

## What this is

- One more lane of SPEC-0313, read at the same place from the forecasts of SPEC-0305 and SPEC-0355.
- `mapview::timeline::lanes` decides what is drawn; the heads draw the paths it gives.

## Acceptance criteria

1. **Given** the start, **then** there is no sky lane. It can be added and removed like the others,
   and is drawn as icons, or as a curve of the total cloud cover.
2. **Given** icons, **then** each shows the first of these that holds, with a short word or the
   cloud cover under it:

   | Icon | Holds when |
   | --- | --- |
   | Freezing rain, snow, ice pellets, mixed | The type of precipitation says so, the worst in that order |
   | Heavy rain | At least 7.5 mm/h |
   | Rain | At least 0.1 mm/h; a type of rain where no amount is published |
   | Fog | Visibility under 1 km |
   | Veiled sun or moon | Total cloud over 75 %, low and middle cloud each under 25 % |
   | Cloud | Total cloud over 75 % |
   | Sun or moon with cloud | Total cloud 25 to 75 % |
   | Sun or moon | Total cloud under 25 % |

3. **Given** an icon that stands for a longer time, **then** it shows the worst precipitation, any
   fog, and the average cloud of the values read from halfway to the symbol before it to halfway to
   the one after it.
4. **Given** the sun is below the horizon at a symbol's time, **then** it has a moon, not a sun.
5. **Given** the view time, **then** the lane's value says in words what the sky is then, with the
   amount of precipitation, the visibility or the cloud cover.
6. **Given** a forecast without visibility, or without precipitation and its type, **then** the
   lane says that it has no fog data, or no rain data, in words that are not cut short. **Given** a
   value that a forecast lacks, **then** nothing is taken for it: a time with neither cloud cover,
   precipitation nor fog has no icon.
7. **Given** several forecasts, times past their ends, their source and age, **then** the lane does
   as SPEC-0313 says (criteria 7 to 9), choosing by the total cloud cover. A symbol whose own time
   has no value has no icon, whatever the times around it say.

## Design

`design/time-slider/screens/SkyIcons.png` and `Lanes.png`.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7 | `mapview::timeline::lanes::tests` (the sky tests) | unit |

The drawing is checked by screenshots on a desktop window.

## Out of scope

- A thunder icon: #1385.
- Keeping and reordering the lanes: #1384.
