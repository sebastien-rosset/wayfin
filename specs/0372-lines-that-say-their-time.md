# SPEC-0372: A line that says its time is as late as that says

- **Charter job:** Navigate
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0014, ADR-0035
- **Issues:** #268
- **Builds on:** SPEC-0014 (tag blocks), SPEC-0074 (late connections), SPEC-0153 (the engine's date)

## User story

As a skipper with an AIS feed whose delay varies, I want each position to be as old as the feed says
it is, so that one figure for the whole connection does not show an old position as new.

## Rules

A connection document may say `late_from_tags = true`. A line of such a connection that has a time in
its tag block is as late as the engine's date is past that time, but only while the date is one that
satellite time has confirmed (`computer_checked` or `satellites`). The measured figure replaces
`late` for that line. Without a usable measurement `late` applies.

It is off unless asked for: a sender with a wrong clock would otherwise have everything it says
dropped or aged. The date is good to about a second and a tag time is often a whole second, so a
time within 2 s of the date, either way, is now.

## Acceptance criteria

1. **Given** a connection that does not say `late_from_tags`, **then** tag times change nothing.
2. **Given** one that does and a confirmed date, **when** a line's time is more than 2 s before it,
   **then** the line is stamped that much before it was read.
3. A time within 2 s of the date, either way, stamps the line when it was read.
4. A line without a time, with a time more than 2 s ahead of the date, or read while the date is not
   confirmed, is as late as `late` says.
5. A line that would be from before the engine started is not taken (SPEC-0074).
6. Such a connection ranks after every connection with neither setting.
7. The lines of a log are never measured.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7 | `engine::inputs::tests::tag_time` | unit, manual clock |

## Out of scope

Saving the setting from a head: #275.
