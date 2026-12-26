# SPEC-0131: NMEA 2000 messages: route and waypoint service, labels and the PGN list

- **Charter job:** Plan
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As a navigator with a plotter on the bus, I want the routes and waypoints it offers to be readable, so that they can be brought into the app.

## Behaviour

15 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 65240 | ISO Commanded Address |
| 126464 | PGN List (Transmit and Receive) |
| 130060 | Label |
| 130061 | Channel Source Configuration |
| 130064 | Route and WP Service - Database List |
| 130065 | Route and WP Service - Route List |
| 130066 | Route and WP Service - Route/WP-List Attributes |
| 130067 | Route and WP Service - Route - WP Name & Position |
| 130068 | Route and WP Service - Route - WP Name |
| 130069 | Route and WP Service - XTE Limit & Navigation Method |
| 130070 | Route and WP Service - WP Comment |
| 130071 | Route and WP Service - Route Comment |
| 130072 | Route and WP Service - Database Comment |
| 130073 | Route and WP Service - Radius of Turn |
| 130074 | Route and WP Service - WP List - WP Name & Position |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

None beyond SPEC-0128.

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard or manufacturer's confidential document was read.
