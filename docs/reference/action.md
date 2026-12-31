# action

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## alerts taken

### `priorities`

The priorities it takes; all when absent.

Limits the rule to alerts of these priorities.

- Type: at most 64 texts, each matching `^(emergency|alarm|warning|caution)$`
- Not stated: alerts of every priority
- Related: kinds, subjects

### `kinds`

The kinds it takes, or their start up to a dot; all when absent.

Limits the rule to these kinds of alert; a name that ends in a dot takes every kind that starts with it.

- Type: at most 64 texts, each matching `^[a-z0-9._-]+$`
- Not stated: every kind of alert
- Related: priorities, subjects

### `subjects`

What the alerts it takes are about; all when absent.

Limits the rule to alerts about these things.

- Type: at most 64 texts, each matching `^(own-vessel|source|target|instance|output)$`
- Not stated: alerts about anything
- Related: priorities, kinds

### `on`

The transitions it runs on; raised, returned, escalated, worsened and silence ended when absent.

Which changes of an alert run the rule.

- Type: at most 64 texts, each matching `^(raised|updated|silenced|silence ended|escalated|acknowledged|unknown|ended|returned|worsened|removed)$`
- Not stated: raised, returned, escalated, worsened and silence ended
- Related: repeat

## rule

### `name`

What the crew calls it.

Shown for the rule; it changes nothing the rule does.

- Type: text matching `^.{1,64}$`
- Not stated: the name of the file

### `enabled`

Whether it runs.

A rule that is off takes no alert. It also replaces the built-in rule with the same file name.

- Type: true or false
- Default: true

## what it does

### `action`

What it does.

Sound plays the tone of the alert's priority; command runs a program.

- Type: one of sound, command
- Required
- Related: command

### `command`

command: the program and its arguments.

The program to run and its arguments. It is needed for the command action and refused for sound.

- Type: at most 64 texts, each matching `^[^\u0000]*$`
- Not stated: nothing is run, which is right for sound
- Related: action

### `repeat`

Seconds between runs while the alert asks for attention; once when absent.

Runs the action again at this interval while the alert asks for attention. Shorter repeats more often.

- Type: whole number, 2 to 3600
- Not stated: it runs once
- Related: on
