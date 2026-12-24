# SPEC-0117: Reading a Linux CAN interface (SocketCAN)

- **Charter job:** navigate, monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0028, ADR-0034
- **Issue:** part of #82
- **Builds on:** SPEC-0087 (`candump` lines), SPEC-0021 (transports), SPEC-0077 (saved connections)

## User story

As a sailor whose boat computer is on the NMEA 2000 bus through a CAN adapter, I want the engine to read the
interface itself, so that I do not have to run another program between the bus and the engine.

## Behaviour

A connection document may say:

```toml
kind = "socketcan"
interface = "can0"
```

The engine reads every frame with a 29-bit identifier that the interface receives, also those that other
programs on the same computer send. Frames with an 11-bit identifier, remote requests and error frames are
not NMEA 2000 and are left out. Each frame enters the engine as a `candump` log line with the computer's time,
so it is assembled, decoded and recorded as a `candump` input is. The engine only reads: it sends nothing.

The interface is set up by the system (speed 250 kbit/s, up). While it is missing or down the connection
reports that it is lost and tries again, with the delays of every connection. A quiet bus is not a fault.

## Acceptance criteria

1. **Given** `kind = "socketcan"` with an `interface`, **then** the document parses on Linux; without
   `interface`, or with `format` or a field of another kind, it is refused with the field's name. On other
   systems it is refused with a message that says SocketCAN needs Linux.
2. **Given** frames from the interface, **then** each is delivered as one line that `parse_candump` reads back
   to the same identifier, data and interface.
3. **Given** a frame that is not NMEA 2000, **then** no line is delivered and the connection goes on; a stop
   is obeyed even if only such frames arrive.
4. **Given** an interface that cannot be opened or a read that fails, **then** the connection is lost and
   opened again.
5. **Given** a virtual interface (`vcan`) and another socket that sends an extended frame on it, **then** the
   endpoint delivers it (runs where the interface exists).

## Design

`transport::socketcan` turns a source of frames into lines; the source over `socketcan::CanSocket` is built
on Linux only. The engine's connection kind gives the `candump` format. New dependency: ADR-0034.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A connection kind of its own, `socketcan`, with `interface`.** Alternative: `kind = "serial"` or a
   `candump` format on a new transport name. A CAN interface is neither a port with a speed nor a file. Cost
   if wrong: a rename.
2. **Frames that other local programs send are read.** The kernel passes them to every reader, as `candump`
   shows them, and they are on the bus. Alternative: ask the kernel to leave them out, which it cannot do per
   sender. Cost: once the engine sends (#74), it must tell its own frames apart.
3. **The frame's time is the computer's clock when it is read,** not the kernel's receive time stamp. The
   difference is microseconds and nothing uses it. Cost if wrong: a socket option.
4. **The test against `vcan` has a workflow of its own** (`.github/workflows/socketcan.yml`), run when
   `transport` changes, as the main workflow is protected. Alternative: never run it in CI. Cost if wrong:
   the file is deleted.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `engine::inputs::documents::tests` | table |
| 2, 3, 4 | `transport::socketcan::tests` | unit, with a source of frames made for the test |
| 5 | `transport::socketcan::tests` (ignored), `.github/workflows/socketcan.yml` | integration |

## Out of scope

- Sending to the bus: #74.
- Setting up the interface, CAN FD, speeds other than the system's: #82.

## Sources

The kernel's SocketCAN documentation and the documentation of the `socketcan` crate.
