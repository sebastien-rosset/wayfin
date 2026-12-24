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
   to it unchanged. A recording confirms it (#301): in `Kees NMEA2000 Sample.log` of the OpenSkipper project,
   the position of the boat, the leg of PGN 129284 and the error are on the bus together, and wherever the
   sizes agree the sign is that of the side the boat is on. Alternative: leave the side
   unknown, so that no head can say which way to steer. Cost if wrong: a boat is told to steer away from
   the track; the fix is one comparison in `cross_track`, which is the only place that reads the sign.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `ingest::n2k::typed::steering::tests::the_side_of_a_cross_track_error` | unit |
| 1 | `crates/ingest/tests/n2k_recordings.rs::a_positive_cross_track_error_is_right_of_the_track` | recorded data |

## Out of scope

- Putting it into the received course: #259.
