# ADR-0048: The protocols other programs read and change the engine through

- **Date:** 2026-12-30
- **Decider:** product owner
- **Open:** pairing, TLS and permissions of the network API (#311).

## Context

`engine-api` is the only way into the engine (ADR-0003), and it is a Rust interface: a program in
another language or on another computer needs a protocol. Three already carry data out: NMEA 0183 and
NMEA 2000 outputs (ADR-0013), a read-only Signal K server (ADR-0039) and the Bluetooth link to the
crew's watches (ADR-0047). ADR-0003 leaves the protocol of the network API to a later record. The
maintainer asked whether to offer gRPC, HTTP with REST, or others.

## Options

For the network API:

1. **HTTP and WebSocket with JSON.** Requests to read, change and start jobs; a WebSocket to
   subscribe. Works from a browser and from `curl`, and the project already parses both for Signal K
   without an async runtime. Types are kept in step by a published schema, not by the protocol.
2. **gRPC.** A typed schema with generated clients and streaming built in. It adds `tonic` and `prost`
   and runs HTTP/2 on an async runtime, and a web head needs a translation layer (gRPC-Web).
3. **Signal K with the project's own extensions.** One server for everything, but Signal K has no
   operation for most of what the engine does (route check, routing, limits), so those would be a
   protocol of our own inside it.
4. **Several of these from the start.** Each is a parser of input from the network to fuzz, and a
   surface to keep in step with `engine-api`.

## Decision

One contract, and as few protocols as the clients need.

- **`engine-api` is the contract.** Every server translates it and holds no logic (ADR-0003). A value
  keeps its Signal K path and SI units in every protocol that can carry them.
- **Chart apps and displays that exist** are served by Signal K, which they already speak (ADR-0039).
- **The project's own network clients and other people's programs** get the network API: option 1. Its
  messages are described by a schema in the repository, checked against the `engine-api` types, so
  that a client can be generated. It is built when the first such client needs it, not before.
- **An assistant** is served by an MCP server, itself a client of `engine-api` (#313).
- **A radio that carries little**, as the watch link does, has a compact binary form of its own. It is
  not a general API: it carries what its spec lists.
- No gRPC.

## Consequences

- Nothing is built by this record.
- A program that wants everything the engine knows has no way over the network until the network API
  exists; until then it has what Signal K serves, or it links `engine` in Rust.
- A watch cannot use the network API: offshore it has no phone, and only the Bluetooth link.
- The watch link's messages are encoded in `ingest` and sent by `engine`, which owns the radio
  (ADR-0047), and not by a client crate as ADR-0003 has servers.

## Revisit when

JSON costs too much on a Raspberry Pi, measured; or a client that matters can only speak gRPC.
