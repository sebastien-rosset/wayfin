# SPEC-0157: Sending the course over UDP and to TCP server clients

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (rule 2), ADR-0028, ADR-0036
- **Builds on:** SPEC-0030 (the TCP server), SPEC-0144 (writing), SPEC-0146 (TCP bound), SPEC-0147
  (switching the output on)

## User story

As a sailor whose autopilot or instruments listen to UDP on the boat's Wi-Fi, or connect to the app as
they would to a gateway, I want the app to send them the course, on the same switch as for a cable.

## The fields

A `udp` connection gets `send_to`, the address and port that its sentences are sent to: one host or a
broadcast or multicast address, as `address:port` (`[address]:port` for IPv6). It is an IP address, not a
name. It has no default.

```toml
kind = "udp"
host = "0.0.0.0"
port = 10110
send_to = "192.168.1.255:10110"
course_output = ["apb", "rmb", "xte"]
```

A `listen` connection takes `course_output` with no other field: the sentences go to every client that is
connected.

```toml
kind = "listen"
port = 10110
allow = ["192.168.1.0/24"]
course_output = ["apb", "rmb", "xte"]
```

## Acceptance criteria

1. **Given** a `udp` connection with `send_to` and `course_output`, **then** each sentence is sent there in
   a datagram of its own, ending `CR LF`, and lines keep arriving on the listening address.
2. **Given** a destination that the system refuses to send to, **then** the sentence counts as a failed
   write, the connection goes on listening, and the next sentence is tried.
3. **Given** `course_output` on a `udp` connection without `send_to`, `send_to` on another kind, or a
   `send_to` that is not an IP address with a port from 1 to 65535, **then** the document is refused with a
   message naming the field.
4. **Given** `send_to` is added or changed, **then** sending uses it without the app being started again.
5. **Given** a `listen` connection with `course_output`, **then** every client that is connected receives
   each sentence once, and a client that connects later receives the ones after that.
6. **Given** no client is connected, or one of them cannot be handed a sentence, **then** the caution of
   SPEC-0145 is raised; the other clients still receive it.
7. **Given** a `listen` connection without `course_output`, **then** nothing is written to a client.
8. **Given** a client of a server, **then** its connection has the bounds of SPEC-0146.
9. **Given** a client of a server that sends nothing, **then** it is not closed for being silent, and the
   system probes it so that one that is gone frees its place.
10. **Given** a course that the app sends on UDP or to its clients, **then** no course is taken from any
    client of that server, or from any UDP connection that listens on the port it sends to (SPEC-0069).
11. **Given** `course_output` with `format` on a `udp` or `listen` connection, **then** the document is
    refused: only NMEA 0183 sentences are sent over UDP and to clients.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **`send_to` in the UDP connection's document, one address.** Alternative: a connection kind that only
   sends, or a list of addresses. A broadcast address already reaches every listener. A UDP connection
   still listens; one for output only listens on a port nothing uses. Cost if wrong: a field.
2. **Every client of a server, not a chosen one.** The app cannot tell an autopilot from a phone by
   address. Alternative: an address setting that picks clients. Trade-off: the allowlist already says who
   may connect, and it now also says who receives the course. Cost if wrong: a field.
3. **The caution is for a server with no client or a failed write, not for one client that left.**
   A phone that goes to sleep would raise it all day. The cost: if the autopilot leaves while a phone
   stays connected, the app does not notice. A sentence that was waiting for a client, or being written
   to it, when it left is a lost sentence and does raise it: the app cannot tell which client it was.
   Alternative: caution on every client that leaves. Cost if wrong: one condition.
4. **No silence timeout for clients of a server** (SPEC-0030 had 10 s). A device that only receives has
   nothing to say. TCP keepalive probes (10 s idle, then each second) find one that is gone, and on Linux
   the 3 s of SPEC-0146 then drops it. Alternative: keep the timeout for servers with no output. Trade-off:
   switching the output on would close the server and its clients. Cost: on macOS and Windows a vanished
   client holds its place until the system's own probe count ends. A client that is alive and silent
   holds one of 4 places. The probes are one more socket setting than ADR-0036 lists, through the same
   crate on the same kind of socket.
5. **UDP is sent and forgotten.** Nothing says that a datagram arrived, and a host that is not there
   raises no caution. The system may hold a datagram for a host it is still looking for, about 3 s, which
   is within what ADR-0013 tolerates from TCP. Alternative: a connected socket, which reports some refusals
   and fails for good when the network is not yet up at start. Cost if wrong: one function.
6. **Every UDP connection on the destination's port ignores courses**, also when the destination is
   another host. Alternative: work out which addresses come back to this computer, which needs the network
   interfaces. Cost: a course sent by another device to that port is not shown while the app sends one.
7. **Sentences only, no NMEA 2000 frames.** No gateway is known to take them this way and none has been
   tried. Alternative: allow `actisense-binary` too. Cost if wrong: one condition (#150).

## Design

No UI. `transport`: `Udp::sending_to`, `send_to_all`, a writer for a server's place, `Config::server`.
`engine`: the field in `inputs::documents`, and `Inputs` sends a server's sentences to all its places.
`docs/connection.schema.json` follows.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1, 2 | `transport::udp::tests` |
| 5 to 9 | `transport::tcp::server::tests`, `transport::connection::output_tests` |
| 3, 11 | `engine::inputs::documents::tests` |
| 1, 4 to 7, 10 | `engine::inputs::connections_tests` |

## Out of scope

- NMEA 2000 over UDP or to clients, and a test with real devices: #150, #541.
- TCP bounds on macOS and Windows: #541.
