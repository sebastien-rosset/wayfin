# SPEC-0371: Old saved tracks can be thinned

- **Charter job:** Review
- **Owner:** maintainer
- **Decision records:** ADR-0032
- **Issues:** #635

## User story

As a sailor with years of tracks, I want to drop the points of old tracks that add nothing to their
shape, so that the library stays small without losing where I have been.

## Rules

Nothing is thinned unasked: a track is a record, and a removed point cannot be brought back. A point
is removed only by `thin_track` (`engine-api`, group change) and `cli thin`.

The tolerances that the library already keeps for drawing a track at a scale (SPEC-0163) say which
points matter: a point whose tolerance is below the one asked for lies within that distance of the
line that stays.

## Acceptance criteria

1. **Given** a saved track, **when** it is thinned with a tolerance in metres, **then** the points
   that are within it of the remaining line are removed, and the ends of every segment stay.
2. A point farther than the tolerance from the line that would remain stays.
3. Where points have times, no two points that stay are farther apart in time than `keep_every`
   seconds unless the track already had no point between them.
4. With `before`, only points with a time before it are removed; a point without a time stays.
5. The part of the current track whose tolerances are not yet worked out stays as it is, and the
   boat goes on adding to the track.
6. The answer says how many points were removed and the track's revision, which rises by one when
   any were. A revision that is not the saved one is refused, as are a tolerance that is not from
   0.1 m to 1,000 m and a `keep_every` of 0.
7. After thinning, the track is listed with its new number of points and is still found by area.
8. `cli thin ID` thins with 10 m and 600 s; `--tolerance`, `--every` and `--before` change them.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7 | `database/tests/thin.rs` | integration |
| 8 | `cli/tests/library.rs::a_track_is_thinned_from_the_command_line` | integration |

## Out of scope

Thinning by itself on a schedule: it would remove records unasked.
