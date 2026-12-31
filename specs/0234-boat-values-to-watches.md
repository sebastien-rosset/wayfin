# SPEC-0234: The boat sends its values to the crew's watches

- **Charter job:** Monitor, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0047, ADR-0003, ADR-0013, ADR-0014, ADR-0023, ADR-0048
- **Issues:** #1050
- **Builds on:** SPEC-0232 (the watch link), SPEC-0098 (true wind), SPEC-0143 (the active course),
  SPEC-0173 (arrival estimates)

## User story

As a crew member, I want my watch to have the boat's wind, speed, depth and course, so that I can
read them wherever I am aboard, with no phone.

## What is sent

The service of SPEC-0232 gets a third characteristic, on which the boat notifies:
`8d3169ba-5717-4326-b9ce-7bfdbb8cbb73`. Every watch subscribed gets the same messages. The watch never asks for anything, and
nothing it could write changes anything.

`watch.toml` asks for it, beside `receive`:

```toml
schema = 1
send = true
```

A message is at most 20 bytes, and its first byte says what it is. Numbers are little-endian.

| Kind | Then |
| --- | --- |
| 1, values | one to four entries of 4 bytes: the value's number (1) and the value as a signed 24-bit count of its step (3) |
| 2, next point | the name of the point the boat is going to: UTF-8, at most 19 bytes, cut between characters |
| 3, replayed values | as kind 1, for values of a log that is being replayed |

| Number | Value | Step |
| --- | --- | --- |
| 1 | `environment.wind.angleApparent` | 0.001 rad |
| 2 | `environment.wind.speedApparent` | 0.01 m/s |
| 3 | `environment.wind.angleTrueWater` | 0.001 rad |
| 4 | `environment.wind.speedTrue` | 0.01 m/s |
| 5 | `environment.wind.directionTrue` | 0.001 rad |
| 6 | `navigation.speedOverGround` | 0.01 m/s |
| 7 | `navigation.courseOverGroundTrue` | 0.001 rad |
| 8 | `navigation.headingTrue` | 0.001 rad |
| 9 | `navigation.speedThroughWater` | 0.01 m/s |
| 10 | `environment.depth.belowTransducer` | 0.01 m |
| 11 | `environment.depth.belowKeel` | 0.01 m |
| 12 | `environment.depth.belowSurface` | 0.01 m |
| 16 | distance to the next point of the course | 1 m |
| 17 | true bearing to it | 0.001 rad |
| 18 | cross-track error, signed as the course has it | 1 m |
| 19 | time to go to it | 1 s |
| 20 | distance to the end of the course | 1 m |
| 21 | time to the end of the course | 1 s |
| 22 | whether there is an active course: 1 or 0 | 1 |

Each value goes once a second, so that all of them take at most six messages. A value is sent only
while it is fresh and of good quality, and never one that a plugin, an AI feature or a replay said, as
for Signal K (SPEC-0165). Nothing is sent in place of a value that is not: the watch counts an absent
value as gone (SPEC-0235). The course's values are those of the active course; the last two are its
arrival estimate (SPEC-0173).

## Acceptance criteria

1. **Given** no `watch.send`, **then** the characteristic is offered and nothing is notified on it.
2. **Given** `send = true` and fresh values, **then** each is sent once a second under its number, in
   its step, rounded to the nearest.
3. **Given** a value that is stale, suspect, void, missing, or from a plugin, an AI feature or a
   replay, **then** it is not sent; **given** a log being replayed, **then** every message of values is
   of kind 3.
4. **Given** a value outside what 24 bits hold, **then** it is not sent.
5. **Given** an active course, **then** its values and the next point's name are sent; **given** none,
   **then** neither is, and number 22 says which.
6. **Given** any values, **then** no message is longer than 20 bytes, and a name is cut between
   characters.
7. **Given** `send` without `receive`, or `receive` without `send`, **then** each works alone.
8. **Given** a watch subscribed or not, **then** no value, alarm or autopilot command changes.

## Measured

To be measured with a watch, on #1050.

| What | Result |
| --- | --- |
| Messages a second one watch receives of six sent | not measured |
| The same with three watches | not measured |

## Budgets

None in `goals/budgets.toml` applies.

## Out of scope

- The pages on the watch: SPEC-0235.
- The past of a value, for trends: #1052.
- Alerts and the anchor watch: #1053.
- A command from a watch, such as silencing an alarm.
- Linux and Windows computers: #1021.
- Keeping others in range from reading the values: as with Signal K, whoever is near can read them.

## Decisions

Merging accepts them as written.

1. **Everything is sent to every watch.** Alternative: a watch says which values it wants. Sending all
   18 takes six of the about 35 messages a second measured from the watch to the boat; this direction
   is not measured. Asking would add state for each watch and a second message to get wrong. Cost if
   wrong: a change on both sides, free before pre-release.
2. **`send = true` sends all of the list**, with no choice of kinds as SPEC-0165 has for relaying.
   This is a display for the crew, not a network that instruments or an autopilot read. Alternative:
   a `relay` list, one more thing to set up before a watch shows anything.
3. **Once a second.** Alternative: at every change, which for wind can be ten a second, for numbers
   read at a glance. Cost if wrong: the wind dial looks a second behind.
4. **Anyone in range can read**, the position of the next point's name included, and someone who
   imitates the service could feed a watch false numbers. Pairing would protect both and needs its own
   design. Recommendation: accept for a display; do not add commands without it.
5. **A replayed log is sent, marked as replayed** (the maintainer, 2026-12-30), so that a cruise or a
   race can be looked over on a watch and the link tried ashore. The mark is the kind of each message:
   a separate "replaying" value could be lost on its way and leave old values looking live. While any
   connection replays a log, all values are marked, live inputs beside it included.
