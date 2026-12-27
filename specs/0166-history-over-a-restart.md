# SPEC-0166: History over a restart, with older data thinned

- **Charter job:** Review (and Navigate)
- **Owner:** product owner
- **Decision records:** ADR-0016, ADR-0032, ADR-0035
- **Builds on:** SPEC-0161 (recent history), SPEC-0153 (date and time)
- **Issue:** #592

## User story

As a sailor who restarts the app, or looks back over the night, I want to see where the other boats were
and how the wind has been, not only the last hour since the app started.

## Two tiers

| Tier | Kept for | A point is |
| --- | --- | --- |
| recent | `history.recent` (1 hour; 10 minutes to 4 hours) | as SPEC-0161 |
| older | `history.older` (24 hours; 0 to 7 days) | at most one a minute for each track and path |

A minute of numbers is kept as its last value with the least, the greatest and the mean. Directions and
wind angles, which wrap around, keep the last value only. A query answers from the older tier where the
recent one no longer reaches.

At most 200 000 older points of targets and 200 000 older samples are held; over that, what was heard
longest ago goes first. The limits of the recent tier are those of SPEC-0161.

## Over a restart

The older tier is saved in `history.db` in the data directory, a SQLite file (ADR-0032), once a minute and
when the engine stops, by a thread of its own. Times are saved in UTC.

A saved time is only as good as the clock. Points are saved, and saved points are taken back, only while
the engine's date is checked against satellite time (SPEC-0153). Until then they wait. What is older than
`history.older`, or later than now, is dropped.

What comes back after a restart is therefore the older tier: the last minutes before the stop are there at
one point a minute.

## Acceptance criteria

1. **Given** data older than the recent window and younger than the older one, **then** `track` and
   `values` answer with at most one point a minute.
2. **Given** a minute of numbers, **then** its sample has the last value, and the least, greatest and mean;
   a direction or a wind angle has none of the three.
3. **Given** reports that were fresh up to the next point, **then** `known` at a time between two older
   points answers with the earlier one; over a gap it answers nothing.
4. **Given** `history.recent` or `history.older` is set, **then** the windows are those, and `older = 0`
   keeps and saves nothing beyond the recent window.
5. **Given** the engine stopped and started again with a checked date, **then** the tracks of other vessels
   and of the own vessel, and the own values, are there at the times they were.
6. **Given** no checked date, **then** nothing saved is shown, and nothing is saved.
7. **Given** a `history.db` that cannot be read, **then** the engine says so, leaves the file as it is and
   runs without saving.
8. **Given** any bytes as `history.db`, **then** nothing panics.

## Not taken up, and why

- **Late reports** (ADR-0035): no input produces one. A report is late when its sender's own time says it
  is old, and the only senders of such reports (store-and-forward and satellite trackers, #19) have no
  input yet. The spec of the first one that does adds them to history.
- **Lengths bounded by the device profile** (ADR-0009): there are no device profiles yet. The bounds are
  those of the two settings and of the counts above, and a profile can narrow them when it exists.

## Out of scope

- Rebuilding history from a recording; recordings (SPEC-0105) are unchanged.
- Older data in predictions: they start from the latest report only.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only the older tier is saved.** Alternative: every point. Saving every second of every path is several
   million rows a day on an SD card. Cost: after a restart, the last hour is at one point a minute.
2. **Nothing is saved or restored without satellite time.** A boat computer without a clock of its own can
   start hours wrong. Alternative: trust the computer's clock. Cost: a boat with no GNSS keeps no history
   over a restart.
3. **One minute, 24 hours, 7 days at most.** A day at a minute is 1 440 points a track, about 20 MB of
   memory at the limits. Longer review is the job of recordings.
4. **A time on the engine's clock can lie before its start**, where restored points are;
   `Monotonic::MIN` asks for all. Alternative: start the clock days late, which every part that counts from
   the start would have to know.
