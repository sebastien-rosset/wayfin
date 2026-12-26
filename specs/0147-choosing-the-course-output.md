# SPEC-0147: Switching the course output on

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (rule 2), ADR-0032
- **Builds on:** SPEC-0077 (connection documents), SPEC-0145 (sending the active course)

## User story

As a sailor, I want to say once, on the connection my autopilot is on, that the app may talk to it and
with which sentences, and have that hold until I take it back.

## The field

A connection document gets `course_output`, a list of `apb`, `rmb`, `xte`, `bod`, `bearing` and
`waypoint` (SPEC-0145). Absent or empty, which is the default, nothing is sent on that connection.

```toml
kind = "serial"
path = "/dev/ttyUSB0"
speed = 4800
course_output = ["apb", "rmb", "xte"]
```

## Acceptance criteria

1. **Given** no `course_output`, **then** nothing is sent.
2. **Given** a TCP client or serial connection with `course_output` (also UDP and TCP server,
   SPEC-0157), **then** the named sentences of the
   active course are written to it, without the app being started again when the field is added,
   changed or taken away.
3. **Given** the field is taken away, or the connection is disabled or its file removed, **then** sending
   ends and no caution is raised.
4. **Given** `course_output` on another kind of connection or on one with a gateway format other than
   `actisense-binary` (SPEC-0152), or a name that is not in the list, **then** the document is refused with
   a message naming the field.
5. **Given** two connections with `course_output`, **then** only the preferred one is written to, and the
   other is named in a message.
6. **Given** the chosen connection is opened anew (its address or speed changed), **then** sending goes on
   on the new one.
7. **Given** the chosen connection cannot be opened, **then** nothing is sent on another, and a course
   that was being sent raises the caution.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **In the connection's document**, not in the settings. The choice belongs to the wire the autopilot is
   on, survives a restart with it and goes away with it. Alternative: a setting that names a connection.
   Trade-off: two places to keep in step. Cost if wrong: a migration, which pre-alpha does not owe.
2. **Per sentence, no preset.** Alternative: `course_output = true` for a fixed set. Autopilots differ in
   what they read, and ADR-0013 asks for enablement per output. A screen can offer a preset later.
3. **The preferred connection when two are named.** Alternative: send nothing. Trade-off: a copied file
   would silence the autopilot, against sending to the one the skipper ranks first. Cost if wrong: one
   condition.
4. **Confirmation after a restart is the course's** (SPEC-0145, Decision 2): the field stays on, and
   nothing is sent until the skipper touches the course.

5. **A file with a mistake keeps what it said before** (SPEC-0077), so a typo made while switching the
   output off leaves it on, with a message about the file. Alternative: drop `course_output` from a
   document that cannot be read. Trade-off: a slip anywhere in the file would then take the autopilot's
   course away mid-passage. Recommendation: keep the one rule for documents. To switch off for certain,
   remove the file or stop the course. Cost if wrong: one condition.

## Design

No UI. `engine`: the field in `inputs::documents`; `Inputs::apply` chooses the output from the connections
in force. `docs/connection.schema.json` follows.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 4 | `engine::inputs::documents::tests` |
| 1 to 3, 5 to 7 | `engine::inputs::connections_tests` |

## Out of scope

- A screen or client operation that writes the field: #150.
- UDP and TCP server output (SPEC-0157), other NMEA 2000 gateways (#150), and a test with a real gateway (#541).
