# SPEC-0044: NMEA 2000: typed decoder for the route and waypoint list

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the route a plotter or an autopilot is following, I want the route name, its direction
and its waypoints with their positions as plain values, so that the active route can be drawn and checked
against the chart, and a waypoint whose position or name is missing is never drawn at latitude 0 or named after
the previous one.

## Coverage goal

Part of #81, eighth group: the route and waypoint information, the one PGN of the navigation group that needed
the strings of SPEC-0042.

| PGN | Name | Value |
|---|---|---|
| 129285 | navigation, route and waypoint information (fast packet) | `RouteInformation` |

Reading a route does not follow it: nothing here sends a route, starts navigation or reaches an autopilot. The
values are what a device on the bus said.

## Acceptance criteria

1. `n2k::typed::typed(129285, payload)` returns `Typed::RouteInformation` (when `pgn::decode` gives a message)
   and keeps returning what it did for every other number.
2. `RouteInformation { start_rps, item_count, database_id, route_id, direction, supplementary_data, name,
   waypoints }`:
   - `start_rps`, `item_count`, `database_id` and `route_id` are `Option<u16>`, as sent, under the database's
     names (Decision 1);
   - `direction` a `RouteDirection` (forward, reverse: the two of `DIRECTION`); `supplementary_data` a `bool`
     (`OFF_ON`: off, on); a code outside the table is `None`;
   - `name` the route's name as for the texts of SPEC-0043: `None` when empty, unknown or cut off;
   - `waypoints` one `RouteWaypoint` per repetition that `pgn::decode` returns, in the order sent.
3. `RouteWaypoint { id, name, position }`: `id` an `Option<u16>`, `name` as for the route's name, `position` a
   `geodesy::Position` made of the latitude and the longitude together, `None` when either is unknown or out of
   range (as for 129025). A waypoint whose position is unknown stays in the list (Decision 2).
4. **How many waypoints.** The decoder bounds them by `item_count`, by what the payload holds (a waypoint that is
   cut by the end of the payload is not returned, SPEC-0042) and by `MAX_REPEATS`; an unknown count means as
   many as the payload holds. The list can therefore be shorter than `item_count`, and a consumer sees that
   (Decision 3).
5. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero, never the last waypoint's value. A text whose control byte is not
   known is `None` and the next field is still read (SPEC-0042).
6. Values are checked against the vendored definition: each test builds the payload from the database's bit
   layout (`pgn::definitions`) and the string framing of SPEC-0042, not from a second copy of them.
7. The `n2k_typed` fuzz target covers the number: every position it returns is within range, and a text is never
   empty.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **`start_rps` and `item_count` keep the database's names and are not interpreted.** The database names them
   "Start RPS#" and "nItems" and gives no description; no allowed source says what a route-point-sequence
   number is for. Alternative: guess a meaning (the index of the first waypoint, the total in the route).
   Trade-off: a wrong guess makes a consumer glue the pages of a long route together in the wrong order.
   Recommendation: as sent, and ask when a captured log of a plotter shows how it pages a long route. Cost if
   wrong: a rename.
2. **A waypoint with an unknown position stays in the list with `position: None`.** The order and the number of
   the waypoints are the route; dropping one would shift the others. Alternative: drop it. Trade-off: a drawing
   must skip a waypoint without a position, and a route with a hole in it must not be drawn as complete.
   Recommendation: keep it. Cost if wrong: a filter.
3. **The list can be shorter than `item_count`; nothing is invented to fill it.** A route that did not fit in
   one message, or a message that was cut, shows fewer waypoints than it announced. Alternative: give `None`
   for the missing ones. Trade-off: a list of `None` entries invites a consumer to draw them. Recommendation:
   shorter, and the count is there to compare. Cost if wrong: a field.
4. **One PGN in one pull request**, because the route's decoder is the first with a repeating set that carries
   strings and positions, and its decisions are its own. Cost if wrong: none.

## Design

No UI. `ingest::n2k::typed::route`, re-exported from `ingest::n2k::typed`: `RouteInformation`,
`RouteWaypoint`, `RouteDirection` (with `from_code`) and `route_information`. The helpers of SPEC-0028, SPEC-0040
and SPEC-0043 are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/route/tests.rs`: a payload built with `pgn::definitions` and the framing of the strings; every code of
the lookups and the codes beyond them; every field's unknown, out-of-range and reserved values; positions at the
edges and beyond; the count smaller than, equal to and larger than what the payload holds, unknown, and at the
cap; payloads cut in the route name, in a waypoint's name and in a position; a loop over every length for
panics.

Existing test that changes, and why: `each_pgn_gives_its_own_variant` of `typed/steering/tests.rs` lists 129285 among
the neighbours that are not in the table; it is in the table now, so it leaves the list. Nothing is weakened: the
other numbers of the list are checked as before, and the new tests check that 129285 is typed.

## Out of scope

- The route and waypoint service PGNs (130064 to 130074), which list databases, routes and waypoints on request:
  later specs of #81.
- Following, editing or sending a route, and mapping into the route store: #121 and the route design.

## Sources

The vendored canboat 9.2.0 database: the field layout of 129285 and the lookup tables `DIRECTION` and `OFF_ON`
(legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
