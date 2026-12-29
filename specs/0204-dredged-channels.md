# SPEC-0204: Dredged channels

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0020, ADR-0021
- **Issues:** #853. Builds on SPEC-0187, SPEC-0193, SPEC-0194 and SPEC-0199.

## User story

As a skipper, I want a route to stay in a dredged channel, also where the chart does not state how
deep it is, so that in close quarters I am led along the water that was made for boats.

## The depth of a dredged area that charts none

A dredged area with no charted depth (no DRVAL1) is taken to be as deep as the **shallowest** depth
area or dredged area of known depth that shares an edge with it in its cell (ADR-0020). Land and
areas of unknown depth that share an edge are not counted. With no such neighbour its depth stays
unknown. The chart store records the depth taken when the cell is added, apart from the charted
depth, which stays unknown.

The route check and the router read the depth taken as they read a charted one, with the same
margins. The check adds a note, **dredged depth not charted**, to a leg that crosses such an area or
passes within half the beam of it, naming the depth taken. A chart query (SPEC-0191) still answers
that the depth is unknown.

## The preference

The preference applies to a dredged area only where the water beside it leaves little to spare:
where the shallowest depth area that shares an edge with it in its cell charts less than **2 m** more
than the boat needs by day (draft and clearance under the keel). The chart store records that depth
for each dredged area when the cell is added. A dredged area with no such neighbour of known depth,
or with 2 m or more to spare, is water like any other.

One more setting of a routing profile (SPEC-0194):

| Name | What it says | Limits | Standard |
| --- | --- | --- | --- |
| `channel_preference` | how much longer a way may be to stay in a dredged channel, as a part of its length | 0 to 1 | 1 |

It has no unit. It is a preference and not a margin: it has no floor (0 is none), a smaller value is
not named as less safe, and the night keeps the day's.

What is held against a way is leaving a channel over the shallow water beside it. The router counts
as `1 + channel_preference` metres each metre of a leg that is over a depth area, near a dredged
area, charted less than **2 m** deeper than the boat needs, and not in a preferred dredged area.
Every other metre counts as one: open water, also just past the end of a channel, costs what it
did. Where the hull is decides: the place and the places half the beam to each side of it. The
preference chooses between ways; it never gives up a margin or a depth, and the length of a route
and its times are the true ones.

## Acceptance criteria

1. **Given** a cell with a dredged area that charts no depth between depth areas of 3 m and 5 m,
   **then** the stored area is taken as 3 m; **given** one that adjoins only land, **then** its
   depth stays unknown.
2. **Given** such an area taken as deep enough for the boat, **then** a route with both ends in it
   stays in it, and the check of the route names it as dredged depth not charted, with the depth.
3. **Given** such an area taken as too shallow for the boat, **then** the check finds it shallow;
   **given** one of unknown depth, **then** of unknown depth, as before.
4. **Given** a dredged channel in water deep enough for the boat but with less than 2 m to spare, and a way outside it that is
   shorter by less than the preference, **then** the route takes the channel.
5. **Given** the same with a way outside that is shorter by more than the preference, or a profile
   with a preference of 0, **then** the route takes the way outside.
6. **Given** a channel too shallow for the boat, **then** the route keeps out of it, whatever the
   preference.
7. **Given** a route in a channel, **then** its length and the times of its legs are those of the
   line, not of the weighted one.
8. **Given** a profile document with `channel_preference`, **then** it has that value; without it,
   1; below 0 or above 1 refuses the document.
9. **Given** the channel of criterion 4 with 2 m or more to spare in the water beside it, **then**
   the route takes the way outside, whatever the preference.
10. **Given** a cell with a dredged area beside depth areas, **then** the store records the
    shallowest of them for it; **given** none beside it, **then** none.
11. **Given** a way outside a channel over water that is not shallow, **then** it counts its own
    length, and no more.

## Design

No UI. No new dependency.

## Budgets

`coastal_route_s_max_pi5` is not met today (SPEC-0199). NOAA routes, release build, without and with
the preference, on a cloud x86-64 machine: Brisbane Marina to Santa Cruz 80 to 85 and 84 to 89 s,
across Puget Sound 55 to 61 and 54 to 56 s, Tacoma Narrows 38 and 39 s, the marina berth 15 and 15 s.
The search examines the same places either way; what is added, about 3 s on the longest route, is
asking how much of a leg is over shallow water beside a channel.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The depth taken is worked out when a cell is stored,** from the edges that features share.
   Alternative: work it out at each check from the areas near the leg, which can differ between two
   legs of one channel. Cost if wrong: a cell has to be added again when the rule changes.
2. **The preference weighs the search only.** Alternative: a bonus on a finished route, which the
   search would not find. A leg is weighed when it is put forward, before it is looked at; weighed
   after, the Santa Cruz route took twice as long.
3. **A route may run along the edge of a channel.** Keeping to the starboard side is #804.
4. **Only shallow water outside a channel counts for more.** Alternative: every metre outside one,
   which made Puget Sound take half as long again to search, as the estimate of what is left does
   not know of it. Cost if wrong: a route leaves a channel early where the water is deep.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `database` `chart::tests` | unit |
| 2, 4 to 7 | `route::router::tests::channel` | unit |
| 3 | `route::check::tests` | unit |
| 8 | `route::profile::tests` | unit |
| 9 | `route::router::tests::channel` | unit |
| 10 | `database` `chart::tests` | unit |
| 11 | `chart::index::tests::dredged` | unit |

## Out of scope

Fairways, recommended tracks, the starboard side and traffic schemes: #804.
