# SPEC-0205: Traffic schemes, narrow channels and buoyage in a route

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0020 (traffic rules), ADR-0021 (routing profiles)

## User story

As a skipper, I want a planned route to follow the rules of the road for traffic schemes, narrow
channels and buoys, so that I can sail it without redrawing it where those rules apply.

## Acceptance criteria

Traffic schemes (COLREGs Rule 10). SPEC-0003 criteria 13 and 18, cases S13 and S15.

1. **Given** a traffic lane across the way, **when** solved, **then** a leg that crosses it heads
   within the profile's crossing tolerance of a right angle to the lane's direction of traffic.
2. **Given** a separation zone or line between two lanes across the way, **then** the route enters it
   only on a leg that crosses the scheme as criterion 1 says, never to sail along it.
3. **Given** a lane that leads the way the route goes, **then** the route follows it in its direction
   or keeps clear of the scheme, whichever is shorter.
4. **Given** a profile that avoids schemes and a way round one, **then** the route keeps the
   profile's distance from lanes, zones and lines, or goes by the inshore traffic zone, and each
   leg so shaped says Rule 10.
5. **Given** a profile stating a crossing tolerance wider than 45°, **then** it is refused.
6. **Given** a scheme with no way past it but along a separation zone, **then** there is no route and
   the answer names the zone.

Narrow channels and fairways (Rule 9). SPEC-0003 criterion 23, case S20.

7. **Given** a fairway or dredged channel that a leg runs along, wide enough for the margins on both
   sides of its middle line, **then** the leg lies on the starboard side of that line, going each way.
8. **Given** a channel too narrow for that, **then** the leg keeps as near its middle as the margins
   ask and says Rule 9.
9. **Given** a profile that avoids ship channels and water deep enough outside one, **then** the
   route leaves the channel and crosses it rather than following it.
10. **Given** any leg in or across a fairway, **then** it carries a note to keep out of the way of
    vessels that can use only the channel.

Buoyage. SPEC-0003 criterion 4, case S3.

11. **Given** pairs of lateral marks facing each other across a channel, **when** the route goes
    along it, **then** it passes between each pair in order.
12. **Given** a single lateral mark at the side of a fairway whose direction of buoyage is known,
    **then** the route leaves it on the side that its category and that direction give.
13. **Given** a direction of buoyage that cannot be told, **then** no side rule is applied to the
    mark, which is still kept off by its margin.

Every rule.

14. **Given** a route shaped by any of these rules, **then** each such leg names the rule, and a
    check of the same points gives the same notes.
15. **Given** the NOAA cells, **then** a route along the Strait of Juan de Fuca, between ports on it, neither
    runs along a lane against it nor along a separation zone.

Not implemented: #804

## Design

Backend only; the client reads the rules on each leg from the route answer.

- The profile gains: crossing tolerance (default 30°, at most 45°), whether to avoid schemes (off),
  the distance to keep from a scheme when not using it (default 200 m), whether to avoid ship
  channels (off).
- Rules are costs and bars in the search. What is barred (against a lane, along a zone) is never
  taken. What is preferred (starboard side, avoiding) makes other water dearer and never makes a
  route impossible.
- The route check reports the same, so a drawn route and a planned one are judged alike.
- Dredged channel depth and the preference for dredged channels are SPEC-0204's.

Delivery, one pull request each: criteria 1 to 6 and 15; then 11 to 13; then 7 to 10; criterion 14
with each.

## Budgets

`routing.coastal_route_s_max_pi5` applies; each pull request reports the NOAA route times before and
after. Route memory stays within SPEC-0199 criterion 17.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 14 | `route::router::tests`, `crates/route/tests/reference.rs` | unit and reference cases |
| 15 | `crates/chart-compiler/tests/router.rs` | integration, on the NOAA cells |

## Out of scope

- The boat's length and whether it sails or motors on a leg: every boat is taken as under 20 m, so
  it may use inshore traffic zones (#804).
- Race courses with marks to be left on a given side (#806).
- The user marking an area as a narrow channel, or not one (#804).
