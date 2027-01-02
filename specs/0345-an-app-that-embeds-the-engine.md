# SPEC-0345: An app that embeds the engine gives its directory, its position and its speaker

- **Charter job:** Navigate, Anchor, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014
- **Issues:** #1126, #1127, #1128. Builds on SPEC-0076 and SPEC-0101.

## User story

As a skipper with only a phone or a tablet, I want the app to keep its files where the system allows, to
know where I am from the device's own location, and to sound the anchor alarm through its speaker.

## What this is

Three things the application gives to the engine it embeds.

- **The data directory** is the one given to `engine::start`. On Android and iOS there is no default, as
  the system says where an app keeps its files and only the app can ask it.
- **A position** from the platform's location API: the position, its speed and course over the ground if
  known, and how long ago it was made. It is a source named `this device`, after every connection in
  the order of preference, so that the boat's instruments come first. It ages and fails over as any
  source does. It is not recorded (#1345): a replay could not keep it apart from the instruments.
- **A sound player**, given when the engine is started so that an alert restored from before is heard: a function of the app, given the alert's priority and the tone's file. It is used
  instead of the system's player for the `sound` action, on every platform. It starts the sound and
  returns.

## Acceptance criteria

1. **Given** Android or iOS, **then** there is no default data directory, and an engine started on a
   directory the app names keeps its files there.
2. **Given** a position from the app and no instrument, **then** the engine's position, speed and course
   are it, from the source `this device`.
3. **Given** an instrument's position too, **then** the instrument's is used.
4. **Given** no further position, **then** the app's goes stale as an instrument's does.
5. **Given** a position that is not one (a speed below zero, a course out of the circle), one made more
   than 10 s ago or before the engine started, or an engine that replays a log, **then** it is refused and nothing changes.
6. **Given** a sound player of the app, **when** an alert's `sound` action runs, **then** the player is
   called with the priority and the file of the tone; **given** it fails, **then** that is an
   `action.failed` alert as for any action.

## Out of scope

- Recording the app's positions: #1345.
- The app's other sensors (compass, barometer), and asking the platform for the location: the app does that.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine::data_directory::tests::a_phone_has_no_default_directory`, `engine/tests/embedding.rs::the_position_of_the_app_is_used_where_no_instrument_says_one` | unit, integration |
| 2, 4 | `engine/tests/embedding.rs::the_position_of_the_app_is_used_where_no_instrument_says_one`, `engine/tests/embedding.rs::the_apps_positions_are_not_recorded` | integration |
| 3 | `engine/tests/embedding.rs::an_instrument_comes_before_the_app` | integration |
| 5 | `engine/tests/embedding.rs::a_position_that_is_not_one_is_refused` | integration |
| 6 | `engine/tests/embedding.rs::the_apps_player_sounds_the_alarm` | integration |
