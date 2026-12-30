# SPEC-0230: Caution at charted water turbulence, and route clear of it where reasonable

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0020 (router), ADR-0021 (routing profiles), ADR-0042 (settings)

## User story

As a skipper, I want to be told where a route passes charted overfalls, tide rips, eddies and
breakers, and for a planned route to stay clear of them where it can, so that I am not surprised by
broken water.

## Acceptance criteria

The chart.

1. **Given** an S-57 `WATTUR` or S-101 `WaterTurbulence` feature, **then** it is read as water
   turbulence with its category: breakers, eddies, overfalls, tide rips, bombora, or none stated.

The check.

2. **Given** a leg within 500 m of a turbulence point, line or area, **then** the check has a finding
   on that leg that names the category, the chart cell and the place; one for each feature.
3. **Given** such findings and nothing else, **then** the line is clear: they never block.

The router.

4. **Given** a passage whose only way runs through turbulence, several overlapping, **then** a route
   is found.
5. **Given** a way round that is longer by less than the profile allows, **then** the route takes it;
   **given** one longer than that, **then** it goes through.
6. **Given** two features at the same place, **then** the water costs as with one of them alone, the
   dearer one.
7. **Given** breakers or bombora, **then** they cost twice what eddies, overfalls, tide rips and an
   unstated category cost.

The switch.

8. **Given** a profile with `turbulence_detour` 0, **then** no finding and no cost, and nothing of
   turbulence is built or looked at.
9. **Given** a profile that does not say, **then** it is 1; a profile with 0 is listed as less safe
   than Standard.

Not implemented: #896

## Design

Backend only; a client reads the findings from the check and route answers, and the time the boat is
there from the leg that carries them.

- `turbulence_detour` in the routing profile, 0 to 5, Standard 1: how much longer a way may be to
  keep clear, as a part of the length that it would run through the turbulence.
- A metre at the middle of breakers counts as `1 + turbulence_detour` metres. The extra falls evenly
  to nothing 500 m away. A line or area counts the same over its shape and 500 m around it. Where
  features overlap the dearest counts. Eddies, overfalls, tide rips and unstated count half.
- Nothing is barred, so depth and dangers stay the only hard limits. A search is given places 500 m
  round each feature, to go round by.
- 500 m is a first guess, not from a standard. In Puget Sound's most detailed NOAA cells the typical
  turbulence point is about 1.4 km from the nearest other, so most keep water between them.

## Budgets

`routing.coastal_route_s_max_pi5` applies; the pull request reports the NOAA route times before and
after.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `chart-compiler` S-57 and S-101 reader tests | unit |
| 2, 3, 8 | `route::check::tests` | unit |
| 4 to 8 | `route::router::tests` | unit |
| 9 | `route::profile::tests` | unit |

## Out of scope

- Scaling by predicted current and wind against it: #897.
