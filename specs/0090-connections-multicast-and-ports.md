# SPEC-0090: Connections: UDP multicast and the list of serial ports

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0028

## User story

As a skipper whose instrument server sends to a multicast group, I want to give the engine that group and get
its data; and when I set up a serial connection, I want to pick the port from a list instead of typing its path.

## What this covers

The five items of #210:

| Item | Here |
| --- | --- |
| UDP multicast | yes |
| Serial port discovery for a settings page | the list, for the settings page to show |
| The sender's address on a line | no, see Decision 2 |
| Android USB serial | no, see Decision 3 |
| Bluetooth | no, see Decision 3 |

## Acceptance criteria

1. **Given** a UDP connection whose host is an IPv4 or IPv6 multicast address, **when** it opens, **then** it joins
   that group on the port, and lines sent to the group arrive.
2. **Given** a UDP connection whose host is any other address or a name, **then** it binds that address as before.
3. **Given** a multicast group that cannot be joined, **then** the connection is retried and its reason is
   readable, as for any address that cannot be opened (SPEC-0021).
4. `transport::serial::ports()` gives the paths of the serial ports of this computer, sorted, without
   duplicates; a computer with none, or without the system's list of them, gives an empty list and no panic.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The group is the `host` of a UDP connection.** Alternative: a field `group` beside a bind address, which
   also picks the network interface. The system picks the interface here. Cost if wrong: a boat computer with
   two networks may listen on the wrong one; a field is added then.
2. **A line does not carry the sender's address.** Nothing reads it: sources are named by connection and
   talker. It matters when two devices with one talker send to the same port and become one source
   (SPEC-0115 keeps them apart).
   Recommendation: add it with the source naming that uses it. Cost if wrong: such a boat sees one source.
3. **No Android USB serial or Bluetooth endpoint yet.** Both need the platform's API, and there is no Android
   app to hold it (ADR-0028). The `Endpoint` trait is where they go. A Bluetooth port that the system gives as
   a serial port works today.
4. **The list of ports is read without `libudev`.** `serialport` with its default features off reads the
   system's list on Linux, macOS and Windows. It gives paths only; names of USB products would need
   `libudev` on Linux. Cost if wrong: a list of `/dev/ttyUSB0`-like names.

## Design

No UI. A settings page shows the list; it has a design of its own.

## Budgets

None.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `transport::udp::tests` | loopback sockets |
| 4 | `transport::serial::tests` | unit |

## Out of scope

- A settings page: it is a head's spec.
- The items of Decisions 2 and 3: #326.
