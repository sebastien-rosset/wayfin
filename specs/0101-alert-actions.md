# SPEC-0101: Actions on alert changes, with no screen

- **Charter job:** Navigate, Anchor, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (the user's policy), ADR-0014, ADR-0029 (documents)
- **Issue:** #314
- **Builds on:** SPEC-0099, SPEC-0100 (the alert manager), SPEC-0077 (documents)

## User story

As a skipper, I want the boat to make itself heard when an alert needs me, with no screen on, and to choose
what else happens, so that I hear the anchor alarm from my bunk and can wire in my own buzzer.

## Behaviour

An **action rule** matches alerts and says what to do. An alert list or a widget is not an action.

Rules are documents of the one configuration system (ADR-0029), `<data directory>/actions/<id>.toml`, with
the ids, limits on files, applying while the engine runs and reporting of wrong documents that connections
have (SPEC-0077). The registry generates `docs/action.schema.json`.

```toml
schema = 1
name = "Cockpit buzzer"
priorities = ["emergency", "alarm"]
action = "command"
command = ["/usr/local/bin/buzzer", "on"]
repeat = 5
```

| Field | Values | When absent |
| --- | --- | --- |
| `name` | 1 to 64 characters | the id |
| `enabled` | yes or no | yes |
| `priorities` | priorities | all |
| `kinds` | kinds, or their start up to a dot (`source.`) | all |
| `subjects` | `own-vessel`, `source`, `target`, `instance`, `output` | all |
| `on` | transitions of SPEC-0100 | `raised`, `returned`, `escalated`, `silence ended`, `worsened` |
| `action` | `sound` or `command` | refused |
| `command` | a program and its arguments, for `command` only | refused |
| `repeat` | 2 to 3600 s | once |

**Which run.** A rule runs once for each transition that it matches. With `repeat` it runs again at that
interval while the alert is unacknowledged, not silenced and not ended. A condition that is unknown still
repeats. A producer's lower priority that no longer matches stops it. A repeating rule that runs on `raised`
also takes up, at once, an alert that it was not told about: one that was there when the rule was added, or
that a change of priority brought to it. A rule never runs for the `action.failed` about itself.

**`sound`** plays a tone for the alert's priority that the engine writes to its data directory, with the
system's player: `aplay` on Linux, `afplay` on macOS. Elsewhere, or without the player, the run fails.

**`command`** starts the program directly, with no shell. The alert is given in environment variables: its id,
kind, subject, priority, condition and transition. A sender's text is never an argument.

**Built in.** With no documents there are two rules, each replaced as a whole by a file of its id:

| id | Matches | Action |
| --- | --- | --- |
| `default-urgent` | emergency and alarm | `sound`, every 5 s |
| `default-warning` | warning | `sound`, every 60 s |

A caution makes no sound.

**Isolation and failure.** An action never changes an alert. Runs are off the thread that reads the boat's
data. A rule has one run at a time. While one goes on, one run waits for each alert: a newer one takes the
place of an older one, which is counted as skipped, but a repeat does not take the place of a transition.
The most urgent waiting run starts first, then the one that has waited longest. A waiting run that asks for
attention is dropped, and counted, once its alert is acknowledged, silenced, ended or gone. A run is stopped
after 30 s, with every program that it started (its process group, where there is one); so is what a rule
runs when the rule is changed or removed, and when the engine ends in the ordinary way. A run that fails (no program, a
status other than zero, stopped) raises `action.failed`, a caution about the rule, which ends at its next
successful run.

**Nothing can deliver.** While an emergency or alarm is unacknowledged, not silenced and not ended, and no
enabled rule that runs on `raised` matches it, or every such rule's last run failed, the engine raises `alert.undelivered`, a
warning. It does not count for itself. The two alerts about actions never escalate with time (SPEC-0100):
as an alarm, `alert.undelivered` would leave the warning rules that still deliver it.

**Parts.** `navcore::actions` decides what is due, from transitions, rules and a time that is passed in.
`engine` reads the documents and runs them.

## Acceptance criteria

1. **Given** each valid document, **then** it is read; a wrong value, an unknown field or a `command` that does
   not fit the action is reported with the file and field. **Given** the app's registry, **then** the committed
   schema is what it generates.
2. **Given** a rule and a transition that matches its priorities, kinds, subjects and `on`, **then** it is due
   once; one that does not match any of them is not.
3. **Given** `repeat`, **then** it is due at each interval, and no more once the alert is acknowledged,
   silenced, ended or removed; **when** a silence ends, **then** it is due again.
4. **Given** no documents, **then** an alarm sounds every 5 s, a warning every 60 s and a caution not at all;
   **given** a file with a built-in id, **then** it replaces that rule, and `enabled = false` turns it off.
5. **Given** a command that records what it was given, **then** it has the alert's variables, and no shell has
   read its arguments.
6. **Given** a command that fails, **then** `action.failed` is raised, and it ends at the next success.
7. **Given** a command that does not end, **then** input is read and other rules run meanwhile, and it is
   stopped after 30 s.
8. **Given** an unacknowledged alarm and no rule that can deliver it, **then** `alert.undelivered` is raised;
   it ends when the alarm is acknowledged or a rule delivers it.
9. **Given** any bytes as a rule document, or any sequence of transitions, **then** nothing panics (fuzz target,
   property test).
10. **Given** an alert already there when a repeating rule is added, or one whose priority is lowered into a
    repeating rule, **then** the rule runs for it at once.
11. **Given** several alerts that are due while a rule is busy, **then** each runs after, the most urgent first.
12. **Given** a waiting run whose alert is then acknowledged, **then** it does not start.
13. **Given** a run that is too long, or whose rule is changed, **then** it and what it started are stopped.
14. **Given** `alert.undelivered` left unacknowledged, **then** it stays a warning and goes on sounding.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 4 | `engine::actions::documents::tests`, `engine::config::tests` | unit |
| 2 to 4, 6, 8, 10, 14 | `navcore::actions::tests` | unit, manual clock |
| 5 to 8, 11 to 13 | `crates/engine/tests/actions.rs` | integration, with small programs |
| 9 | `navcore::actions::tests`, `crates/engine/fuzz` | property, fuzz |

## Out of scope

Acknowledging and silencing with no screen: the command-line tool of #366. **#366 must be done before any
producer raises a warning or worse**, or a headless engine sounds with nothing to stop it; today only
cautions are raised. Sending alerts to the boat's networks and Signal K (#368); a built-in GPIO action and
phone notifications (#381), which a `command` can do until then; who may change rules (#317).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A rule can run any program.** This gives buzzers, relays and phone messages with no new dependency.
   The risk: whoever can write the data directory runs programs as the engine's user. Alternative: built-in
   actions only, each a dependency and a spec. Recommendation: allow it, from files only. **No `engine-api`
   operation may write a `command` rule** until #317 says who may, as a grant of its own. Cost if wrong: a
   network client that gains code execution, which is why it is shut now.
2. **The user may turn off all sound, an emergency's too.** Alternative: a floor that cannot be turned off,
   which helps nobody whose sounder is a `command` and makes a broken player unstoppable. The engine still
   raises `alert.undelivered`. Cost if wrong: a silent boat by the user's own setting.
3. **`sound` uses the system's player** rather than an audio library. No dependency; nothing on Windows or
   Android, where a head will have to sound. Cost if wrong: replace one action.
4. **An alert that ended stops sounding**, though it stays to be acknowledged (MSC.302(87) 7.3.8).
   Alternative: sound until acknowledged, which wakes the crew for a dropout that is over. Cost if wrong: a
   brief alarm slept through, still in the list.
5. **5 s and 60 s** between sounds, and a run stopped after **30 s**. My choices: 5 s cannot be missed and
   leaves room to talk; 60 s reminds without nagging. Cost if wrong: a document, or one constant.

## Sources

#314; IMO MSC.302(87) 7.3.8; `docs/plan.md`, the section on alarms.
