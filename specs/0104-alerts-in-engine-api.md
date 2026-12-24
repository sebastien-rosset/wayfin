# SPEC-0104: Alerts in `engine-api`

- **Charter job:** Navigate, Anchor, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0003, ADR-0027
- **Issue:** #366
- **Builds on:** SPEC-0086 (the API), SPEC-0099 (the alert manager), SPEC-0100 (silencing)

## User story

As someone who builds on the engine, with or without a screen, I want to see the alerts, follow what
happens to them and take one, through the one API, so that no alert exists that a client cannot show or
answer.

## Behaviour

**Types.** The alert records of SPEC-0099 and SPEC-0100 (alert, identity, priority, condition, details,
acknowledgement, silence, transition, the two refusals) are types of `engine-api`, with each field
documented. `navcore` uses them. Kinds, origins and names are strings that a remote client can also
build.

**Read** (ADR-0003 group *read*). The `View` of a read also has the alerts: the immutable list that the
manager publishes, in the order they were raised. A client reads an alert's ages on the view's clock, as
it does a value's.

**Follow** (*read*). `Engine::alert_transitions(after)` gives the transitions with a sequence number
larger than `after`, the oldest first. The engine keeps the last 1024. A client that finds the first
number it gets is not `after + 1` has missed some, and reads the list.

**Take** (*safety*). A second trait, `Safety`, has `acknowledge(id)` and `silence(id)`. They are not on
`Engine`. Who starts an engine gets a `Safety` from its handle for a client that it names, and that name
is the actor of what the client does. A client that was given only `Engine` has no way to call them. The
call returns when the engine has done it or refused it, and says why: no such alert, already
acknowledged, ended, or the engine has stopped.

**Command-line tool.**

- It prints a line for each transition as it happens.
- While there are alerts, each print of the values ends with a section that lists them: number,
  priority, kind, subject, condition, and whether it is acknowledged or silenced and by whom. With no
  alert the output is what it is today.
- Started with `--take-alerts`, it reads commands from its input, one a line: `ack N` and `silence N`,
  where N is the number in the list. It prints why one was refused. Anything else is answered with the
  two commands, whatever its bytes or length. The end of the input changes nothing: the tool runs on.
  Without the option it reads nothing: a program that reads its terminal is stopped when it is put in
  the background, and this one watches the boat.
- The user who starts it so is who grants it, and it takes `Safety` under the name `cli`.

## Acceptance criteria

1. **Given** a running engine with two sources of the position, **when** the preferred one goes silent,
   **then** a read through `engine-api` has one caution with its kind, subject, keys and age.
2. **Given** that engine, **when** the source returns, **then** `alert_transitions` gives raised and
   ended in order with rising numbers, and asking after the last number gives nothing.
3. **Given** more transitions than are kept, **then** the oldest are gone and the first number says so.
4. **Given** a `Safety` for a client named `a`, **when** it acknowledges an alert, **then** the call
   succeeds, a read says `a` acknowledged it, and a second call says it already was.
5. **Given** a `Safety`, **when** it silences an alert, **then** a read says who did and until when; an
   ended, acknowledged or unknown id is refused with the reason.
6. **Given** a client that holds only `&dyn Engine`, **then** it cannot acknowledge or silence: the code
   that tries does not compile.
7. **Given** an engine that stopped by itself, **then** a `Safety` call says so and does not wait.
8. **Given** the tool and an alert, **when** `ack N` is typed, **then** the next list says `cli`
   acknowledged it; `ack 999` and `hello` are answered and nothing changes.
9. **Given** the tool with its input closed, **then** it keeps printing.
10. **Given** the tool started without `--take-alerts`, **then** it reads nothing from its input.

## Budgets

The `[store]` entries of `goals/budgets.toml` apply to reads. Taking the alerts for a view copies
nothing.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 4, 5 | `crates/engine/tests/api.rs` | integration (short timeout) |
| 3, 7 | `engine::handle::tests` | unit |
| 6 | `engine` doc test, `compile_fail` | doc test |
| 8 to 10 | `crates/cli/tests/binary.rs`, `cli::report::tests`, `cli::typed::tests` | integration, unit |

## Out of scope

- The policy that says which client gets `Safety`, its defaults and the record of its changes: #317.
  Until then whoever embeds the engine decides.
- A client in another process, so also a tool that takes an alert of an engine that is already running:
  #311.
- Keeping alerts, acknowledgements and history over a restart: #403.
- Alerts and who took them in recordings: #346.
- A client raising or ending an alert. Producers are inside the engine; the first that is not (man
  overboard by hand, #371) adds its operation.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The grant is a second trait that the client is given or not.** Alternative: every client gets one
   handle and each call is checked against a policy document. That needs #317 designed first. Trade-off:
   the trait cannot be bypassed by a client and costs nothing at run time, but in one process it binds
   only code that was not given the handle, and it has no defaults or record until #317. Recommendation:
   the trait now; #317 decides who is given one. Cost if wrong: the check moves inside the two calls.
2. **The alert types move to `engine-api`.** Alternative: `engine-api` has its own copies and `engine`
   maps them. Trade-off: copies keep `navcore` free to change, at the price of two definitions of an
   alert and a copy on every read. ADR-0003 asks for one definition. Cost if wrong: a refactor.
3. **A client asks for transitions after a number.** Alternative: a callback or channel for each
   subscriber. Trade-off: asking is how notices already work and survives a network, but a client has to
   look, so it hears of an alarm as late as it looks. #126 designs subscriptions for every change.
   Cost if wrong: one more operation.
4. **The tool takes commands on its input.** Alternative: the tool only lists, and acknowledging waits
   for a network API (#311). Trade-off: a few lines of input handling against a `Safety` group that no
   real client has used. Recommendation: the commands.
