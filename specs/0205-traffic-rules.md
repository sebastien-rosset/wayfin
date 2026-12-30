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

A small boat need not stay inside a buoyed navigation channel as a large ship must: it may leave it
wherever there is water enough (maintainer, 2026-12-29).

7. **Given** water deep enough for the boat and its margins outside a fairway or a buoyed channel,
   **then** nothing makes the route enter it or stay in it.
8. **Given** a leg that runs along inside a fairway wide enough for the margins on both sides of its
   middle line, **then** the leg lies on the starboard side of that line, going each way; in one too
   narrow for that it keeps as near the middle as the margins ask and says Rule 9.
9. **Given** a profile that avoids ship channels and water deep enough outside one, **then** the
   route leaves the channel and crosses it rather than following it.
10. **Given** any leg in or across a fairway, **then** it carries a note to keep out of the way of
    vessels that can use only the channel.

Buoyage. SPEC-0003 criterion 4, case S3.

11. **Given** pairs of lateral marks across a channel with too little water outside them, **when**
    the route goes along it, **then** it passes between each pair in order; **given** water deep
    enough outside them, **then** the route need not.
12. **Given** a lateral mark with water on its wrong side that is charted deep enough and keeps the
    margins, **then** the route may pass there, and the leg says that it passes outside the buoyed
    channel; where the two ways are as long, it leaves the mark on the side that its category and
    the direction of buoyage give.
13. **Given** a direction of buoyage that cannot be told, or a junction mark, which has a channel
    on each side, **then** no side is preferred or noted, and the mark is still kept off by its
    margin.

Every rule.

14. **Given** a route shaped by any of these rules, **then** each such leg names the rule, and a
    check of the same points gives the same notes.
15. **Given** the NOAA cells, **then** a route along the Strait of Juan de Fuca, between ports on it, neither
    runs along a lane against it nor along a separation zone.

The switch (ADR-0042).

16. **Given** a profile with `traffic_rules` off, **then** neither a planned route nor a check is
    shaped by or says anything of a lane, separation zone, separation line or channel side. An area
    that may not be entered still may not.
17. **Given** it off, **then** nothing that only serves these rules is built or run: no lane or zone
    is held to bar a leg, the mesh has no places for them, the check looks at none of them, and what
    was built with the rules on is not reused.
18. **Given** a profile that does not say, **then** the rules are on; one that says off is listed as
    less safe than Standard.

Not implemented: #804, criteria 15

## Design

Backend only; the client reads the rules on each leg from the route answer.

- `traffic_rules` (yes or no, yes in Standard) switches all of this; off, none of its work is done.
- The profile gains: crossing tolerance (default 30°, at most 45°), whether to avoid schemes (off),
  the distance to keep from a scheme when not using it (default 200 m), whether to avoid ship
  channels (off).
- Rules are costs and bars in the search. What is barred (against a lane, along a zone) is never
  taken. What is preferred (starboard side, avoiding) makes other water dearer and never makes a
  route impossible.
- The route check reports the same, so a drawn route and a planned one are judged alike.
- A lateral mark's channel side is told by the mark it pairs with (each the other's nearest of
  the opposite hand, within 300 m), or else by a charted direction of buoyage around it. A junction
  mark (preferred channel) has a channel on each side and so no side of its own. A leg
  passes outside where it crosses the line that runs 300 m from the mark away from that side. In a
  search it then counts the mark's wanted margin longer, which only decides between ways about as
  long; the check notes it.
- A fairway's middle line at a place is half way between its edges, square to the course. A leg
  runs along it within 45° of its charted direction, or, with none charted, where it goes on twice
  as far inside as the fairway is wide. A boat is to starboard when all of its beam is. A fairway
  with less than the margin from dangers and half the beam each side has no side. In a search each
  metre on the port side counts a tenth longer. The check notes a leg that stays there for longer
  than the fairway is wide.
- What is avoided costs more and is never barred: in a search each metre inside a fairway that is
  avoided, or within `scheme_distance` of a scheme that is, counts twice. The search is given
  places just outside and past the corners of each, linked with those near. The check notes a leg
  within a tenth more than the distance of an avoided scheme.
- A buoyed navigation channel does not hold a small boat: depth and margins do. Traffic schemes
  are another matter, and criteria 1 to 6 apply to every boat.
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
