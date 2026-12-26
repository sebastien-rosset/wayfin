# SPEC-0030: Transports: a TCP server for devices that connect in

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0028

## User story

As a sailor whose gateway or phone app connects to the plotter (and not the other way round), I want the
engine to accept that connection, and only from the devices I named, so that live data arrives without
letting anyone on the boat's network, or beyond it, feed the plotter false positions or depths.

## Coverage goal

SPEC-0021 gives the engine a TCP **client**. This adds the **server** half of #168 (split from #149): the
listening socket, who may connect, and how many. It is one more `Endpoint`: what is read from an accepted
connection goes through the same loop, framing, silence rule and events as any other (SPEC-0021, SPEC-0025).

Not part of it: configuring connections in the engine and feeding lines to the store (#149), the sender's
address on a line (#149), and any output (the course is written to clients by SPEC-0157).

## Acceptance criteria

1. **Given** the default settings, **then** nothing listens: a server exists only when the caller builds one
   with an allowlist, and an empty allowlist is an error (`NoAllowlist`), not "allow all".
2. **Given** no address, **then** the server binds to `127.0.0.1` (loopback, a port chosen by the caller;
   port 0 gives a free one, reported by `local_addr`). An address that is not loopback must be given
   explicitly by the caller.
3. **Given** an allowlist of entries, each a single IP address or a CIDR range (`192.168.1.0/24`,
   `fd00::/8`, `10.0.0.7`), **then** a peer is allowed when its IP address is in an entry; its port does not
   matter. An IPv4 address that arrives as an IPv4-mapped IPv6 address (`::ffff:10.0.0.7`) is compared as
   IPv4, and so is an entry written that way.
4. **Given** a peer that is not allowed, **then** its connection is closed at once, no byte is read from it
   and none reaches a line, and the server counts it (`refused_not_allowed`).
5. **Given** the limit of connections (default 4, at most 16; 0 or more than 16 is an error,
   `BadLimit`) is reached, **when** another allowed peer connects, **then** it is closed at once and
   counted (`refused_full`), and the connections already open are not disturbed.
6. **Given** an accepted connection closes (the peer or a silence timeout), **then** its place is free and
   the next allowed peer is accepted.
7. **Given** an accepted connection, **then** its bytes become lines exactly as for the TCP client, with the
   framing of the connection's `Config`; the connection reports `Connected` and `Disconnected` events and
   has its own `Stats`.
8. **Given** an accepted connection, **then** the server writes to it only the guard's sentences, and only
   when its connection names `course_output` (SPEC-0157): a test peer reads nothing, not even after the
   sentences it sent.
9. **Given** the port is in use or cannot be bound, **then** building the server is an error that says why,
   and nothing panics.
10. **Given** `stop` on the server or on the connections, **then** the listening socket is closed and every
    thread has ended within the same 2 seconds as for the client (SPEC-0021).
11. **Given** an allowlist given as text (`parse_allowlist`, for a settings file), **then** a malformed entry
    (a bad address, a prefix length that is too long or not a number, an empty entry) is an error that names
    the entry, and any input at all is parsed without panicking (fuzz target).
12. **Given** a refused peer, **then** the refusal costs the engine a socket accept and a close, never a
    thread, and a flood of refused connections does not delay a connection that is allowed (a test with 200
    refused connections in a row, then an allowed one that is accepted within one second).
13. **Given** an endpoint whose `open` answers `WouldBlock` (nothing to open yet, as a free place of the
    server with no peer), **then** the connection is not failed and not penalised: it reports `Connecting`
    once, no `Disconnected`, no back-off, and it opens as soon as a peer arrives, within one `poll`; a stop
    during the wait ends the thread within the usual 2 seconds. Every other endpoint is unchanged.
14. **Given** the address `::`, **then** the server takes peers on every interface over IPv6 and IPv4,
    whatever the system does with IPv4 peers on such a socket, and the allowlist decides as always. A port
    that is in use on either family is an error (criterion 9).

## Design

`transport::tcp::server`:

- `Allowlist` (`parse_allowlist`, `Allowlist::allows(IpAddr)`): entries as in criterion 3, no dependency
  (a CIDR match is a few lines of bit arithmetic; the `ipnet` crate would need an ADR for nothing more).
- `TcpServer::bind(address, allowlist, limit) -> Result<TcpServer, ServerError>`: binds, then runs one
  acceptor thread that accepts, checks the allowlist and the limit, and hands an allowed stream to a free
  place. `TcpServer::endpoint()` gives the `Endpoint` for one place: its `open` waits (up to the usual
  timeout) for the acceptor to hand it a stream, which is how it fits the connection loop of SPEC-0021
  without changing it. A caller starts one connection (`spawn`) per place, so the limit is also the number
  of threads.
- `TcpServer::stats()`: `accepted`, `refused_not_allowed`, `refused_full`.
- `transport::connection`: an `open` that answers `WouldBlock` is "nothing yet" (criterion 13), so a free
  place waits for its peer without a `Disconnected` event and without the back-off (up to 30 s) that a failed
  open of a client costs. This is the one change to SPEC-0021's loop; its pure part is one transition of
  `ingest::stream::Link` (`not_ready`: from "opening" back to "due now", no failure counted).

Safety: the data is untrusted input like any other. The allowlist keeps accidental and remote senders out;
it does not make a sender on an allowed address trustworthy (Decision 1).

## Budgets

None measured. A refused connection must not cost a thread (criterion 12).

## Decisions

Ordered by cost of changing later.

1. **Who may connect: an allowlist of addresses, no authentication.**
   Now: only the listed IP addresses or ranges may connect. Alternative: a shared token or TLS with a
   client certificate. Trade-off: gateways and phone apps that push NMEA over TCP cannot send a token or a
   certificate, so authentication would exclude most of the devices this is for; an allowlist keeps out
   the accidental and the remote, but not a device on the boat's network that takes an allowed address (a
   spoofed TCP connection is hard, a device that is given the address is not). Recommendation: allowlist,
   and treat every accepted byte as untrusted input (checksum, plausibility #120, source on every value).
   Cost if wrong: adding authentication later is a new, optional setting; nothing in the allowlist has to
   change. The residual risk is a hostile device on the boat's own network, which is outside what an
   address check can stop.
2. **Off by default, loopback unless an address is set.** Now: no listener exists unless built with an
   allowlist; the address defaults to loopback. Alternative: listen on all interfaces once enabled.
   Trade-off: a gateway on the network must then be reached on the boat's address, which the user states;
   a mistake in the allowlist cannot expose a port on every interface. Recommendation: loopback unless the
   caller names an address. Cost if wrong: one more field to fill in on a settings page.
3. **The limit is 4, at most 16.** 4: a boat has one or two gateways, a multiplexer and a phone; each
   connection is a thread (about 1 kB of line buffer and a stack), so 16 is a ceiling that keeps a bad
   setting from starting hundreds. As the code grows, the number is a field of the server, not a constant
   in the loop. Alternative: no limit, or a limit per address. Trade-off: no limit lets a flood from an
   allowed address take every thread; per address needs state per address for one attacker model we have
   not met. Recommendation: one limit. Cost if wrong: a refused sixth device, solved by a larger limit.
4. **One acceptor thread, places handed out over a channel.** Alternative: each place calls `accept` itself
   on the shared listener. Trade-off: that leaves a connection waiting in the kernel's backlog when all
   places are full (no refusal to count, and the peer sees a hang, not a close). Recommendation: the
   acceptor. Cost if wrong: internal only; the public type is the same.
5. **`::` is one socket where the system lets it take IPv4 peers, and two where it does not** (added with
   criterion 14). Linux and macOS let it by default, Windows does not, and the standard library can neither
   ask nor choose. The server binds IPv4 first: if `::` can then be bound too, both are kept; if it is
   refused as in use, IPv4 is released and `::` serves both. Alternative: the `socket2` crate, which sets
   the option directly. Trade-off: a dependency and its ADR against an instant at start in which another
   program could take the port, which is then an error and not a silent loss. Recommendation: no
   dependency. Cost if wrong: one function. The two-socket case is tested with two IPv4 sockets, not on
   Windows, which CI does not have.

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `transport::tcp::server::tests::an_empty_allowlist_is_an_error` | unit |
| 2 | `transport::tcp::server::tests::the_default_address_is_loopback` | unit |
| 3 | `transport::tcp::server::tests::allowlist_matches_addresses_and_ranges` | unit |
| 4 | `transport::tcp::server::tests::a_peer_not_allowed_is_closed_and_counted` | unit |
| 5 | `transport::tcp::server::tests::a_connection_over_the_limit_is_closed_and_counted` | unit |
| 6 | `transport::tcp::server::tests::a_free_place_takes_the_next_peer` | unit |
| 7 | `transport::tcp::server::tests::an_accepted_connection_gives_lines_and_events` | unit |
| 8 | `transport::tcp::server::tests::nothing_is_written_to_a_peer` | unit |
| 9 | `transport::tcp::server::tests::a_port_in_use_is_an_error` | unit |
| 10 | `transport::tcp::server::tests::stop_ends_every_thread` | unit |
| 11 | `transport::tcp::server::tests::allowlist_text_errors_name_the_entry`, fuzz target `allowlist_parse` | unit, fuzz |
| 12 | `transport::tcp::server::tests::refused_connections_do_not_delay_an_allowed_one` | unit |
| 13 | `transport::connection::tests::an_open_that_would_block_is_waited_for_without_a_failure`, `transport::connection::tests::a_stop_ends_a_connection_that_is_waiting_for_a_peer`, `ingest::stream::link::tests::nothing_to_open_yet_is_not_a_failure`, `ingest::stream::link::tests::not_ready_only_applies_while_opening` | unit |
| 14 | `transport::tcp::server::tests`: `every_interface_takes_peers_of_both_families`, `a_peer_of_the_family_that_is_not_listed_is_refused`, `a_port_in_use_on_ipv4_is_an_error_for_every_interface_too`, `a_server_with_two_sockets_takes_peers_from_both` | unit |

## Out of scope

- Configuring connections in the engine and feeding the lines to the store: #149.
- The sender's address on a line and UDP multicast: #149.
- Authentication of the sender (Decision 1): not planned; it would be a new optional setting.

## Sources

None needed: sockets and CIDR notation, no NMEA text is involved.
