# SPEC-0346: The route search keeps the water that a low tide leaves

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0017, ADR-0020, ADR-0014
- **Issues:** #1239, #1242 (tracker #988). Builds on SPEC-0283.

## User story

As a skipper, I want a planned route to keep out of water that the predicted low tide leaves too
shallow, and to be told where the chart may sound from a higher datum than the tide is given from,
so that I do not ground on a route that was called clear.

## What this is

**The search.** The search sees charted depths (SPEC-0283). Where the route it finds has water that
blocks for being shallow once the tide is counted, it is searched again for a boat deeper by the
amount that the water falls below the stations' datum on that route, and if that is not enough by
the amount it falls below their mean sea level. A route searched again is taken only if it is clear
and gives up no margin (routing profile margin set) that the first did not. Otherwise the first
route found is given, with its findings.

**Datums.** A chart may sound from a datum above the one that a station's heights are from: mean
low water beside a station above mean lower low water, or the same station beside a chart above
lowest astronomical tide. The difference is not kept, but no low water datum is above mean sea
level. Where the water's fall below the station's mean sea level would leave a depth less than the
draft and the clearance under the keel, and the depth is not already found shallow, the check says
so with a finding that does not block. Nothing is said where chart and station share a datum, or
where the chart sounds from lowest astronomical tide and the station from mean lower low water,
which is above it.

## Acceptance criteria

1. **Given** water that is deep enough as charted and too shallow at the lowest tide, and a way
   round it, **then** a planned route takes the way round and is clear.
2. **Given** a cell whose sounding datum may be above the station's, **then** water that the fall
   below the station's mean sea level would leave too shallow is reported, and the report does not
   block.
3. **Given** a cell that sounds from the station's datum, or from lowest astronomical tide beside a
   station above mean lower low water, **then** no such report is made.

## Design

No UI. No new dependency. `engine` searches again with a deeper boat; `route` is unchanged for the
search. A new finding kind, `ShallowOnDatum`, in `engine-api`.

## Budgets

None in `goals/budgets.toml`. A route that meets too low water is searched up to three times.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One fall for the whole route, not one for each place.** Alternative: give the router the level
   of each place, which is exact and a much larger change. One fall also keeps the route off water
   that only needs the margin far from the station. Where that leaves no way, the first route and its
   findings are given, so nothing is hidden. If this is wrong, a route that a finer search would
   have cleared is given with findings.
2. **A report, not a block, where the datums differ.** Alternative: block. The fall below mean sea
   level is the most the water can be below the chart's datum and usually far more than it is, so
   blocking would close much water that is deep enough. If this is wrong, a crew that ignores the
   report can ground by the difference between the datums.
3. **Margins are not lowered to keep water.** Alternative: let the deeper search lower them as it
   would for a deeper boat. That can call a route clear only because it gave up under-keel
   clearance. If this is wrong, a narrow deep passage that needs lowered margins is not taken and the
   first route is shown with its findings.

## Out of scope

- Bridge opening times: #1240.
- Levels of imported S-104 datasets: #1241.
