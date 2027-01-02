# SPEC-0317: Time zones of a map area, a position and a route

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset
- **Decision records:** ADR-0037, ADR-0038

## User story

As a sailor, I want to know where the clock changes, so that I arrive knowing the time ashore.

## Acceptance criteria

1. Asked for an area and an instant, the engine answers boundary lines only where the offset from
   UTC differs across them at that instant: France and Spain have none between them, the English
   Channel has one between the waters of England and France.
2. It answers the nautical zones of the area (open sea) as rings, apart from the zones of countries.
3. It answers labels: for each connected part of the area with one offset that is large enough, a
   position inside it, its zone, its offset and whether it is a nautical zone.
4. It gives the credit of the zone map (ODbL).
5. The offsets are those of the instant asked for: the English Channel differs by one hour in
   January and in July.
6. Across the date line, the two sides are told apart.
7. For a position and an instant, it answers the next instant at which the offset there changes,
   with the offsets before and after; none for a zone that does not change.
8. For a route (positions), a departure time and a speed, it answers where the route enters a
   country's waters whose offset differs from that of the last zone of a country, or of the
   departure: the position, the time of arrival there, the zone and both offsets. Open sea is not
   reported.
9. A route of fewer than two positions, or a speed that is not above zero, is refused.
10. The setting `display.time_zone` takes `named`, with the zone in `display.zone_name`; a name the
    zone file does not have leaves the computer's zone.
11. A client can set the display zone to a named zone: it is saved in the data directory and
    answers at once. A name the zone file does not have is refused and nothing changes.

## Out of scope

Nothing is postponed. At sea the zones are those of the zone map: territorial waters and nautical zones.
