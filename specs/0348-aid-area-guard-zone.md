# SPEC-0348: The area of a mobile aid as a guard zone

- **Charter job:** Navigate, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003, ADR-0014
- **Issues:** #696. Builds on SPEC-0108 and SPEC-0184.

## User story

As a skipper, I want to be warned when the boat is inside an area that a mobile AIS aid marks, so
that I keep out of what it is marking.

## Behaviour

The areas of an aid (SPEC-0184) are watched while the guard zone of SPEC-0108 is on, that is,
while a guard radius is set. Closed areas count: a circle the aid marks, a closed polygon or
quadrilateral and a sector. The aid's structure, the circle it swings in and open lines do not.
While the own position is inside one, the warning `ais.aid-area` about the aid's station is raised.
It ends after the boat has been outside them for 30 s. With no own position, or once the parts
that made the area can no longer build it, it cannot be told, and a live one becomes unknown. After
a restart a restored warning is not ended for 9 minutes, the time a part is kept. The radius itself does not widen the area.

## Acceptance criteria

1. **Given** a guard radius set and the boat inside a marked circle, ring or sector, **then** one
   warning `ais.aid-area`, which ends 30 s after the boat leaves.
2. **Given** no guard radius, **then** nothing is raised, and a live warning ends.
3. **Given** the boat inside only a structure, a swing circle or the bounds of an open line,
   **then** nothing is raised.
4. **Given** no own position, **then** a live warning becomes unknown.

## Design

No UI. No new dependency. In `navcore::collision`.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **Watched with the guard zone, not always.** Alternative: always warn. A crew that has the guard
   zone off has asked not to be told about what is near. If wrong, the warning is missed by a crew
   that did not turn the guard zone on.
