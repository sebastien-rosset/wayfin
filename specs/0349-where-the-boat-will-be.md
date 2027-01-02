# SPEC-0349: Where the boat will be on a route at a time

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0014
- **Issues:** #1274. Builds on SPEC-0173 and SPEC-0293.

## User story

As a skipper, I want to know where I will be at a time I pick, so that I can look at the forecast,
the tide and the current there and then.

## What this is

Two read operations beside the arrival estimates of SPEC-0173, on the same points, speeds and start:

- **The course:** from the boat, now, to the points still ahead.
- **A saved route:** from its first point at the departure time, in either direction, at a given
  speed.

Each takes a list of at most 10,000 times. For each time the answer is one of:

- **before departure:** the time is before the start;
- **at a position**, with the point the boat is going to (counted from 0 among those ahead) and the
  distance sailed along the legs, in metres. The position is on the leg's own path, as far along it
  as the part of the leg's time that has passed;
- **after arrival:** the time is after the arrival at the last point;
- **not known:** there is no estimate that far (SPEC-0173), no date, or for the course no fresh
  position.

The answer names the speeds used, which is the assumption it rests on.

## Acceptance criteria

1. **Given** a route, a speed and a departure, **then** a time on a leg gives the position that far
   along the leg's path, and the times of the points give the points.
2. **Given** a time before the departure or after the last arrival, **then** the answer says so.
3. **Given** the course, **then** it starts at the boat now.
4. **Given** no estimate past a point, no date or no position, **then** the times past it are not
   known.
5. **Given** more than 10,000 times, a time that names no instant, a speed out of range or an
   unknown route, **then** it is refused with the reason.

## Design

No UI. A pure function in `navcore` on the arrivals of SPEC-0173. `ArrivalTimes` gains
`course_positions` and `route_positions`. No new dependency.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **One speed for each leg, as the arrivals.** Wind angle and current on the way are #662. If
   wrong, the position drifts from where the boat will be as the passage goes on.
