# SPEC-0097: Trim tab positions from NMEA 2000

- **Charter job:** monitor
- **Issue:** part of #340
- **Builds on:** SPEC-0038 (typed steering PGNs), SPEC-0064 (NMEA 2000 to the store)

## User story

As a sailor or motor boater whose trim tabs report on NMEA 2000, I want their positions with the other values,
so that I see a tab left down.

## Behaviour

PGN 130576, Small Craft Status, is typed: the port and the starboard trim tab, each the signed percentage that
the message carries, given as a ratio. Each goes to the store when it is known.

| PGN | Field | Path | Timeout | Rank |
|---|---|---|---|---|
| 130576 | port trim tab | `steering.trimTab.port` | 5 s | 1 |
| 130576 | starboard trim tab | `steering.trimTab.starboard` | 5 s | 1 |

## Acceptance criteria

1. A 130576 gives each tab's ratio, with its sign; unknown, out of range and reserved are absent, and a short
   payload never panics.
2. Each known tab gives an entry on its path; an absent one gives none, never zero.

## Out of scope

Engine and transmission warnings, and printing (#340).

## Decisions

1. **The paths.** Signal K has no path for trim tabs (its `drive.trimState` is the trim of an engine's drive,
   another thing). `steering.trimTab.port` and `.starboard` sit beside `steering.rudderAngle`. The alternative
   is to leave them typed and out of the store. Recommended: the paths. Cost if Signal K names them
   otherwise later: a rename, free while pre-alpha.
2. **A ratio with its sign.** The message gives a percentage from -125 to 124 and no meaning for the sign that
   every maker shares, so none is changed. Recommended: keep it. The alternative is to drop negative values,
   which loses what some device means by them.
