# SPEC-0184: An alert for an AIS safety text, and the shape of a mobile aid's area

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (every client gets the same answer), ADR-0014
- **Issue:** #288
- **Builds on:** SPEC-0061 (type 28), SPEC-0079 (texts and parts in the store), SPEC-0099

## User story

As a skipper, I want to be told when a safety message arrives, and to get the area a mobile aid marks as one
shape, so that I neither miss a warning nor leave each screen to work the shape out its own way.

## Behaviour

The texts and the parts are already in `engine-api` (`View::safety_messages`, `View::extents`). This adds the
alert and the shape.

### The alert

Kind `ais.safety-text`, subject the sender's MMSI, priority caution, the text in the details. It has no lasting
condition: it is raised and ended at once, so it stays until acknowledged and is then gone.

- Raised when the store takes a **new** message (SPEC-0079, criterion 4): a repeat of the same text within 24 h
  raises nothing, also after it was acknowledged.
- A broadcast, or a message addressed to the own MMSI. One addressed to another station raises nothing.
- A distress beacon's `ACTIVE`, `TEST`, `OFF`, `CANCEL` raise nothing here (SPEC-0114 handles beacons).
- At most one alert for each sender: a new text from it updates the alert and makes it unacknowledged.

### The shape

`Target::areas(now)` gives the shapes of the parts heard in the last 9 minutes. A polygon is also incomplete when the
number of lines sent is more than one over the numbered corners held.

| Parts | Shape |
| --- | --- |
| circle, structure, swing circle | a circle of that radius at the part's position |
| polygon corners 1 to n and corner 0 | a closed ring: the corners in number order, then 0, then back to 1 |
| polygon corners without corner 0, or with a number missing | an open line of the corners held, marked incomplete |
| a line from the position | a segment from it along the bearing for the length |
| a line through the position | a segment of that length centred on it |
| a line from the position (`FromPosition`) and a sector side (`SectorSide`) at it | a sector, swept clockwise from the sector side's bearing to the other line's |
| a line through the position and a quadrilateral side | the quadrilateral joining their four ends |

Each shape says which kind of part it is from, so a structure is not taken for a marked area.

A part with no position, length or radius gives no shape. A shape is never built from parts older than 9
minutes, and incomplete ones say so.

## Acceptance criteria

1. **Given** a new broadcast safety text, **then** one caution with the sender and the text; a repeat raises
   nothing.
2. **Given** it is acknowledged, **then** it is gone, and a repeat does not bring it back.
3. **Given** a message addressed to another station, **then** no alert; to the own MMSI, an alert.
4. **Given** a beacon's state text, **then** no `ais.safety-text`.
5. **Given** each row of the table, **then** that shape, with positions on the WGS84 ellipsoid; a sector of a
   side at 010° and a line at 100° spans 90°, not 270°.
6. **Given** corners in any order, **then** the same ring.
7. **Given** a missing corner, **then** an open, incomplete line, never a closed area.
8. **Given** parts older than 9 minutes, **then** they are in no shape.
9. **Given** any parts, **then** nothing panics and each shape is finite (property test).

## Design

No UI.

- `navcore::targets` reports whether a message is new; a few lines in `navcore` raise and end the alert.
- `engine-api`: `AidArea { part, shape }` with `enum AidShape { Circle { centre, radius }, Ring { points }, Line {
  points, complete }, Sector { centre, radius, from, to } }` and `Target::areas`, a pure function of the parts that uses `geodesy` for the
  ends of lines. It is in `engine-api` so that a client over a network computes it the same way.

## Budgets

No new entry. Shapes are computed when asked, from at most 20 parts.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `navcore::targets::tests::safety_alerts` | unit, manual clock |
| 5 to 8 | `engine_api::aid_area::tests` | table |
| 9 | `engine_api::aid_area::tests::any_parts_give_finite_shapes_and_no_panic` | generated, fixed sequence |

## Out of scope

- Entering an aid's area as a guard zone: SPEC-0348.
- Screens: #625.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only broadcasts and messages to us raise.** #288's alert model says "addressed or broadcast". A text to
   another ship is still readable. Cost if wrong: a warning a station addressed to a neighbour is silent.
2. **The shape is computed in `engine-api`**, not stored. Alternative: compute in the engine and publish it,
   which costs on every message what is rarely read.
3. **A sector's radius is the length of the line from the position.** If the two lengths differ, the shorter
   area is not guessed: the longer is used, so that nothing marked is left outside. Cost if wrong: an area
   drawn larger than meant.
4. **One alert for each sender**, so a station that changes a counter in its text cannot fill the list.

## Sources

ITU-R M.1371-6 (02/2026), Table 84: a sector side is "connected clockwise with" the right-hand boundary line of
the same position. SPEC-0061 for the rest.
