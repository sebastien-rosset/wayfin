# SPEC-0283: Predicted tides in the route check

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0017, ADR-0020, ADR-0007, ADR-0014
- **Issues:** #757 (tracker #988). Builds on SPEC-0193, SPEC-0197 and SPEC-0255 to 0257.

## User story

As a skipper or racer, I want a route check to use the predicted height of the water, so that a
shoal that a low tide uncovers blocks, a passage that needs the tide is clear when I will sail it,
and a bridge that high water makes too low blocks.

## What this is

The check of SPEC-0193 takes its water level from the tide stations kept in the data directory
(SPEC-0256, SPEC-0257). It applies to `check_route` and to what `plan_route` says of the route it
found. The search for a route still uses charted depths.

**Which stations.** A piece of a leg (SPEC-0193) uses every tide height station within 10 NM of it.
With none, nothing changes: depths are as charted and water is not above a clearance's datum.

**When.** With a departure or an arrival, the lowest and highest heights of each station from the
time the leg is begun to the time it is ended, looked at every 10 minutes. With no timing, or a leg
of more than 48 hours, the lowest and highest that the station's constants can ever give.

**Mean sea level.** Where the chart sounds from mean sea level, above the station's datum, the fall
counted is `lowest height - the station's mean sea level`, which the store keeps.

**Depth.** The level of a piece is the lowest of its stations'. The depth asked of the chart is
draft, plus the clearance under the keel, less the level. A level below zero counts for every cell.
A level above zero (tide credit) counts only for a cell whose sounding datum is the datum of all the
stations used: mean lower low water or lowest astronomical tide. An area of the chart that sounds
from another datum takes the credit from its cell there.

**Overhead.** The water rises above a clearance's datum by the highest height less that of mean high
water, for a thing whose clearance is above mean high water (and no area of its cell there states
another datum) and a station that states it; otherwise
by the highest height above the station's datum (ADR-0020). It is never less than nothing. The
station that gives the most counts. The clearance asked of the chart is air draft, plus the
clearance overhead, plus the rise.

**The answer** names for each leg the lowest and highest heights used and the stations they are
from, or nothing where no station was near.

## Acceptance criteria

1. **Given** no tide station within 10 NM of a leg, **then** the findings are those of SPEC-0193 and
   the leg names no water level.
2. **Given** a station near a leg and no timing, **then** water that the lowest height leaves too
   shallow blocks, and the leg names the lowest and highest heights and the station.
3. **Given** a departure when the tide is high enough, **then** a shoal that is too shallow at the
   charted depth is not found, and at a departure when it is not high enough it blocks.
4. **Given** a cell whose sounding datum is not the station's, or not stated, **then** a height above
   zero is no credit, and a height below zero still counts. The same holds where an area of the cell
   sounds from another datum; an area that measures height from another datum than mean high water
   takes the whole rise from the height overhead.
5. **Given** several stations near a piece, **then** the lowest counts for depth and the highest rise
   for clearances, and a station farther than 10 NM counts for nothing.
6. **Given** a bridge or cable, **then** it blocks when the clearance is less than air draft,
   clearance overhead and the rise, and a clearance above mean high water is judged by the rise above
   mean high water where the station states it.
7. **Given** a planned route, **then** what is said of it is what `check_route` says of its points.
8. **Given** a station fetched from NOAA or imported from Open Waters, **then** the height of mean
   high water is kept where the source states it.
9. **Given** a tide store that cannot be read, **then** the check is refused, not answered without
   the tide.
10. **Given** a cell, or an area of one, that sounds from mean sea level, **then** the fall counted
    there is the water's fall below the station's mean sea level, and no rise is credit.
11. **Given** a saved route that is simplified, **then** each new leg is judged with the water as a
    check with no timing is.

## Design

No UI. No new dependency. `route` takes the stations as a trait (`route::water::Tides`), so that it
stays pure; `engine` gives them from the tide store and `envstore`. The tide store's format changes
(no old format is read, ADR-0030).

## Budgets

None in `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Every station within 10 NM, the worst of them.** Alternative: the nearest one. Nearest is less
   cautious where the tide differs across a headland or up a river. 10 NM keeps a station near most
   US coastal waters; farther than that, no credit is given and no fall is assumed, which can miss a
   negative tide. A wrong distance is one constant.
2. **Tide credit only where chart and station share a datum.** Alternative: credit everywhere, which
   is wrong by the difference between the datums. Where they differ a crew gets less credit than the
   water gives, which costs waiting, not safety.
3. **A fall of the water counts whatever the datums are.** It errs to caution where the chart's datum
   is lower than the station's. Where the chart's datum is higher (such as mean sea level against a
   station above LAT) a real fall can be missed, as it is today: #1242. Converting between datums
   needs data that is not kept. Where the chart's datum is higher (such as mean sea level against a
   station above LAT) a real fall can be missed, as it is today: #1240. Converting between datums
   needs data that is not kept.
4. **The search for a route does not see the tide yet.** A planned route can come with a finding that
   blocks at low water. Alternative: wait until the router uses levels too.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `route::check::tests::water` | unit, on features built in the test |
| 10, 11 | `route::check::tests::water` | unit |
| 7, 9 | `engine/tests/charts.rs::a_route_is_checked_and_planned_with_the_tides` | integration |
| 8 | `engine::tides` tests, `database` tides tests | unit, integration |

## Out of scope

- The router's search using water levels: #1239.
- Bridge opening times: #1240.
- Levels of imported S-104 datasets: #1241.
- Other datums above a station's, such as mean low water, or mean lower low water beside a station
  above LAT: #1242.
- A screen: #987.
