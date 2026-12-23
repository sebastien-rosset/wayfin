# SPEC-0084: which side an NMEA 2000 cross track error is on

- **Charter job:** Navigate
- **Owner:** Sebastien
- **Decision records:** ADR-0026

## User story

As a helm following a route that another plotter steers, I want its NMEA 2000 cross track error read as
"steer left" or "steer right", so that it means the same as the one from NMEA 0183.

## Acceptance criteria

1. A positive `xte` of PGN 129283 means the boat is right of the track: `CrossTrackError::cross_track()`
   gives its size and `Steer::Left`. A negative one gives the size and `Steer::Right`.
2. An `xte` of zero gives distance 0 and no way to steer; an unknown one gives `None`.

## Design

No UI.

## Budgets

None.

## Decisions

1. **Which side is positive?** Right of the track. The Signal K schema 1.8.6 defines `crossTrackError` as
   negative when the vessel is left of the line, and `@signalk/n2k-signalk` passes the value of PGN 129283
   to it unchanged. **No device manual or recording confirms it** (#301). Alternative: leave the side
   unknown, so that no head can say which way to steer. Cost if wrong: a boat is told to steer away from
   the track; the fix is one comparison in `cross_track`, which is the only place that reads the sign.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `ingest::n2k::typed::steering::tests::the_side_of_a_cross_track_error` | unit |

## Out of scope

- Confirming the side with a device or a recording: #301.
- Putting it into the received course: #259.
