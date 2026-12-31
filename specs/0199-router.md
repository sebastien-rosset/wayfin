# SPEC-0199: The router

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0018, ADR-0020, ADR-0021, ADR-0041
- **Issues:** #711 (tracker #715). Builds on SPEC-0193, SPEC-0194, SPEC-0195 and SPEC-0197.

## User story

As a skipper or racer, I want to name where I start and where I am going and get a route that keeps
my profile's margins from everything the chart shows, so that I do not have to draw it by hand.

## What this is

There is one router, for inland, coastal and ocean water, with and without weather (ADR-0020). This
is its base: it goes round what the chart shows, at one speed, in an area of up to 3° (wider passages in pieces, SPEC-0233). Weather, water
levels and longer passages add moves and costs to the same search; they do not add another router.

It is pure code in `route`: a problem goes in and an answer comes out (ADR-0018).

## The problem

| Part | What it is |
| --- | --- |
| start, goal | two positions |
| boat | draft, air draft, beam (SPEC-0194) |
| profile | the id of a routing profile, or none for Standard |
| timing | any, departing at a time, or arriving at a time, the last two with a speed (SPEC-0197) |

A client gives it to `engine-api` on the chart store of a data directory.

## The answer

Either a **route** or **no route**.

A route is a line of points from the start to the goal with rhumb legs, its length, and the check of
it as `check_route` would answer for the same boat, profile and timing: the profile used, the times
and night margins of each leg, and the findings. It is always **clear**. A route that the check does
not find clear is never given.

No route says why:

| Why | When |
| --- | --- |
| too far | the start and goal do not fit in an area of 10°; past 3° the passage is solved in pieces (SPEC-0233) |
| too much | the area holds more than the routing index takes (SPEC-0195) |
| start not clear, goal not clear | a leg cannot keep the margins at that end; the blocking findings there are given |
| no way | no clear way was found in the area |

## The search

- The area is the box of start and goal, widened on each side by the larger of 3 NM and a quarter of
  their distance, within 3°. If it holds no way, it is widened to twice that once.
- The search goes over the routing index of the area (SPEC-0195). A leg is taken only if it keeps,
  from every hazard of the index, the clearance of the profile, half the beam, and the margin of the
  data's quality where it runs (SPEC-0193); depths need draft, the clearance under the keel and that
  quality's margin of depth.
- A short way is wanted, which at one speed is soon. The search makes for the goal: it weighs what
  is left to it as 1.1 times its length, and so looks at far less and may take a way up to 10 %
  longer than the shortest over the index. Where margins are given up, or with a departure or an
  arrival (a longer way comes later to each place, maybe into the dark), it weighs it as it is. Points are then left
  out where the straight leg is as safe.
- With a departure, a leg has the margins of the night if it would be sailed in the dark at that
  time; with an arrival, the times are counted back from the goal; with any, every leg has them.
- The route is then checked (SPEC-0193). What the check blocks that the index does not know (things
  overhead, areas that may not be entered, a lane against its direction, too coarse a chart) is ruled
  out and the search repeated, at most 20 times.
- In a traffic lane the search is stricter than the check. A leg runs within the lane angle of the
  lane's direction, or crosses it at no less than the lane angle short of square and no more than
  square: it never makes way against the lane. A leg from a start or goal that is in the lane is
  left as the check has it.

The same problem on the same store gives the same answer.

## Acceptance criteria

1. **Given** open water, **then** the route is the straight leg.
2. **Given** an island or a shoal between start and goal, **then** the route goes round it, keeps the
   margins on every leg and is no more than 10 % longer than the shortest way that does.
3. **Given** profiles with different clearances from land, **then** the route passes as far off as the
   profile asks.
4. **Given** a shoal that is deep enough for one draft and not for another, **then** the shallow boat
   crosses it and the deep one goes round.
5. **Given** an unlit mark that the night margin reaches and the day margin does not, **then** a
   departure by day passes nearer than a departure in the dark or no timing.
6. **Given** land with a gap wider than the margins, **then** the route goes through it; **given** no
   gap wide enough, **then** there is no route.
7. **Given** a start or goal within a margin, **then** no route says which end and what is there.
8. **Given** a low cable, an area that may not be entered or a lane against the way, **then** the
   route keeps out of it, or there is no route.
9. **Given** start and goal too far apart, **then** no route says so.
10. **Given** any route of the above, **then** `check_route` of its points with the same boat, profile
    and timing is clear.
11. **Given** the same problem twice, **then** the answers are the same.
12. **Given** the NOAA cells, **then** a route across Puget Sound is found and is clear, and so is one
    from off Brisbane Marina in San Francisco Bay to off Santa Cruz, which first leads away from the
    goal, out through the Golden Gate and round the peninsula.
13. **Given** a bridge, a cable, a lane or a closed area of a less detailed chart where a more
    detailed one covers, **then** it does not bar the way, as in the route check (SPEC-0193).
14. **Given** an area solved before and no chart changed since, **then** its routing index is not
    built again and the answer is the same as without it; **given** a chart added, changed or
    removed, **then** it is built again. What is kept has a limit, the longest unused going first.
15. **Given** a lane from shore to shore against the way, **then** there is no route: none is made
    through it in zigzags.
16. **Given** a cable that charts only a vertical clearance across the way, **then** there is no route,
    and with a profile that states a cable margin there is one (SPEC-0193, criterion 14). On the NOAA
    cells this is the difference between no route and a route through Tacoma Narrows.
17. **Given** a search that is made again because the check blocked the way, **then** a leg that was
    tested under the same margins is not tested again, and the answer is the same.
18. **Given** the NOAA cells of Washington, **when** a route of 30 NM is solved across Puget Sound,
    **then** the peak resident memory of the process stays under `memory.resident_mb_max` of
    `goals/budgets.toml`.
19. **Given** things that bar a leg (overhead, closed areas, lanes) far from it, **then** the leg is
    tested only against those near it. **Then** every one that is near is tested, also one many miles
    across and one on the other side of the 180th meridian, so the answer is as before.
20. **Given** a way that keeps the wanted margins and no departure or arrival, **then** the search
    may give one up to 10 % longer than the shortest over the index, to look at less. **Given** that
    margins are given up, or a departure or an arrival, **then** it does not.
21. **Given** a search that is made again because the check blocked the way, **then** the graph of the
    water is not built again.
22. **Given** a way that must first lead away from the goal, **then** the search takes what is left
    from a place as the distance to the goal over the water, with no leg tested, and looks at no
    place that is near the goal only in a straight line. It is never taken as more than a way that
    keeps the margins sails, so criteria 2 and 20 hold as before.
23. **Given** a search that is made again because the check blocked the way, **then** the estimate of
    criterion 22 is not worked out again.

## Design

No UI. No new dependency. A fuzz target solves problems over arbitrary features.

## Budgets

`coastal_route_s_max_pi5` of `goals/budgets.toml` is for reference cases that need more than this
base. Measured on 2026-12-28 on the NOAA cells, release build, one core of a 4-core cloud x86-64
machine: 7 NM in 1 s, 12 NM in 3 s, 31 NM in 45 s, and the 79 NM from Brisbane Marina to Santa Cruz
in under 3 minutes. The time goes into testing legs, and into searching again after the check blocks a
route (six searches for the longest). A search made again because
the check blocked the way keeps the answers of the legs already tested (criterion 17): on
2026-12-29, same kind of machine, the 79 NM went from 130 s to 67 s and the 31 NM from 52 s to
34 s, with the same routes. Taking what bars a leg by location (criterion 19) took them from 63 s to
58 s and from 32 s to 30 s, with the same routes (2026-12-29). Weighing
what is left to the goal by 1.1 (criterion 20) took them to 36 s and 12.5 s: the 79 NM route is 0.04 %
longer, 79.10 NM, and the 31 NM route 1.6 % longer, 32.33 NM. Making it faster: #809.

On 2026-12-29, with the binding limits and traffic schemes in (same kind of machine), the 79 NM took
51 s and the 32 NM 23 s. Keeping the graph (criterion 21) took them to 47 s and 16 s with the same
routes; the estimate over the water (criterion 22) to 28 s and 11 s, with routes a little shorter
(79.46 NM and 32.18 NM, from 79.55 and 32.56).
Working out a margin of position only where it decides (SPEC-0193, criterion 15) then took the 79 NM
from 25 s to 20 s with the same route, and left the 32 NM at 10 s. Keeping the estimate with the graph (criterion 23)
took them to 18 s and 9 s.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The route check has the last word.** The search uses the index, which is quick and knows the
   hazards only; the same check as for a drawn route then decides. Alternative: check each candidate
   leg, which reads the store thousands of times. Cost if wrong: a route is not found where one is,
   after 20 rounds, or because what one round blocks closes a narrow way; a wrong route is not
   given. The course at the start and the goal is the route's to choose, so a lane there does not
   refuse them.
2. **Short at one speed.** There is no performance model or current yet. Alternative: wait for
   them. Cost: under sail the route may not be the quickest, and it takes no account of the wind.
3. **Channels are water like any other** (#804). A route does not keep to starboard in a channel or
   prefer it, so it is a suggestion that the skipper must apply the rules of the road to.
4. **A berth inside the margins gets no route** (#763, not decided). The crew starts the route outside
   the marina.
5. **What is built of an area is kept for the next solve of exactly that area** (ADR-0020),
   up to about 150 MB: one or two passage areas of up to 25 NM on San Francisco Bay. On the NOAA cells a
   route planned a second time took 1.09 s instead of 1.64 s (5 NM), 0.50 s instead of 0.87 s and
   0.58 s instead of 1.00 s (2 NM) and 1.88 s instead of 2.38 s (21 NM). Other ends give another
   area, which is built anew. Alternative: round areas out to a grid so that near ends share one;
   a wider index made searches up to two and a half times slower. Cost if wrong: memory on a small
   board (a lower limit keeps one area), or a saving that few routes get.
6. **Numbers chosen here:** the area's margins (3 NM, a quarter) and 20 rounds. Wider areas cost
   memory and time (SPEC-0195); a way that needs a longer detour is not found.
7. **The estimate is weighed by 1.1** (criterion 20), the most that keeps the way over the index
   within the 10 % of criterion 2. The index puts places only here and there on its edges, so its
   shortest way is already a little longer than the true one, which the straightening of the legs
   mostly wins back. Alternative: 1.05, which looks at more places. Cost if wrong: a route more
   than 10 % longer than the shortest there is; none was seen on the NOAA routes (at most 1.6 %
   longer than before).
8. **What bars a leg is found in squares of 0.01°,** and a thing over more than 100 of them is given
   to every leg. Squares of about a kilometre hold few things, and the limit keeps one large closed
   area from filling thousands. Cost if wrong: speed only.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 11, 13 to 17 | `route::router::tests` | unit, on features built in the test |
| 19 | `route::router::water::bars::tests` | unit |
| 20 | `route::router::search::tests` | unit |
| 21 | `route::router::tests` | unit |
| 22 | `route::router::search::tests` | unit |
| 23 | `route::router::tests` | unit |
| 10 | `crates/engine/tests/charts/router.rs` | integration, on a compiled store |
| 12, 16 | `crates/chart-compiler/tests/router.rs` | integration, on the NOAA cells; nightly, in release |
| 18 | `crates/chart-compiler/tests/router_memory.rs` | the same, alone in its process |

It covers SPEC-0003 cases S2 and S4; the others need what is out of scope below.

## Out of scope

Weather, sails and polars: #2, #6. Water levels and tidal windows: #757. Ocean passages and wider
areas: #803. Channel and traffic rules and preferences: #804. Naming the binding limits, and a time
limit: #805. Race courses: #806. Berths: #763. Speed: #809.
