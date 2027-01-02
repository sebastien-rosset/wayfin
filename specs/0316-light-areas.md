# SPEC-0316: Day, twilight and night areas of the world

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset

## User story

As a sailor, I want to know which parts of the sea are in daylight, twilight and night at a chosen
time, so that I can see where I will be in the dark.

## Acceptance criteria

1. Asked for an instant (`When`, SPEC-0293), the engine answers four areas: where the sun's centre
   is more than 0.833, 6, 12 and 18 degrees below the horizon, each named by the light inside it,
   as `SunTimes` names it (SPEC-0304).
2. Each area is rings of positions. No edge of a ring crosses the 180° meridian, and an area that
   holds a pole reaches it.
3. A place is inside an area exactly when its light at that instant, as `sun_events` answers it, is
   that dark or darker, except within 0.5 degrees of sun height of the boundary.
4. Each boundary is also given as lines marked evening (the sun is going down there) and morning
   (it is coming up). No line crosses the 180° meridian.
5. A time that names no instant is refused, as for `sun_events`.

## Budgets

The answer is at most 2,000 positions for each area.

## Out of scope

Nothing is postponed. Refraction other than that of sunrise and sunset, and the height of the observer, are not modelled,
as for `sun_events` (SPEC-0304).
