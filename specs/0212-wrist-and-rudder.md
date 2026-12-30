# SPEC-0212: A watch's wrist motion compared with the rudder

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0043, ADR-0003, ADR-0014, ADR-0023
- **Issues:** #914
- **Builds on:** SPEC-0095 (recordings)

## User story

As a skipper, I want to set what my helm's wrist did beside what the rudder did, so that I learn
whether a watch can tell what the crew are doing.

## What is compared

Two files of one session: the **activity file** (FIT) that the watch app wrote, with the raw
accelerometer and gyroscope samples, and the **recording** the engine made of the rudder (candump or
nmea0183, SPEC-0095). Today the activity file is copied off the watch by hand; sending it is #915.

Their clocks differ, so the difference is searched: the shift of the watch's times, up to 30 s either
way, at which the wrist's turning fits the rudder's rate of change best. Turning the wheel hard from
side to side three times at the start of a session gives that search something to find.

The command line runs it:

```
engine wrist ACTIVITY.fit RECORDING... [--search SECONDS] [--sync SECONDS]
```

## Acceptance criteria

Not implemented: #914

1. **Given** an activity file with accelerometer and gyroscope samples, **then** every sample is read
   with its time, in calibrated units when the file has them and in raw counts when not.
2. **Given** bytes that are not such a file, or one cut short or damaged, **then** an error says why and
   nothing panics (fuzz target).
3. **Given** recordings, compressed or not, **then** the angles of rudder 0 (PGN 127245, or RSA) are read
   with their times; a value marked as not available or void is skipped.
4. **Given** files without motion samples, without a rudder angle, or with too little time in common,
   **then** the command says which, and gives no score.
5. **Given** a watch clock that differs by up to `--search` seconds, **then** the difference is found to
   within 0.2 s and reported, and the report says when it is at the edge of the search.
6. **Given** `--sync S`, **then** the difference is searched in the first S seconds only.
7. **Given** the two aligned, **then** each axis is reported: tilt (acceleration averaged over 1 s)
   against the rudder angle, and turning (rate averaged over 0.5 s) against the rudder's rate.
8. **Given** the two aligned, **then** the angle is estimated from the six axes by a linear fit on the
   first half of the session, and the correlation and the root-mean-square error on the second half are
   reported.
9. **Given** motion that does not follow the rudder, **then** the second half's correlation stays near
   zero.

## A session on the water

The rolling boat moves both the rudder and the wrist. So a session has a control: a second recording
with the autopilot steering and the hand off the wheel. If the score stays high there, it measures the
waves and not the helm.

## Out of scope

- Sending the samples from the watch: #915.
- Telling where the crew are or what else they do; a result in `engine-api`; anything on a screen.
  These follow from what the sessions show, and none is promised.
