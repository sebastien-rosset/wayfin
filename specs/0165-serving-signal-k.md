# SPEC-0165: Serving Signal K

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0013 (rules 1 to 7), ADR-0029, ADR-0039
- **Builds on:** SPEC-0086 (the engine API), SPEC-0103 (routes and waypoints), SPEC-0143 (the active
  course), SPEC-0160 (relaying values)
- **Issues:** #312 (serving), #590 (relaying measured values to Signal K)

## User story

As a sailor with a chart app or display that already speaks Signal K, I want it to show the boat, the
traffic, the course and my routes from this app, without a second server on board.

## Setting it up

It is set up like the rest of the app, by settings in the data directory (ADR-0029), in `signalk.toml`.
Nothing is said on the command line.

```toml
schema = 1
address = "0.0.0.0:3000"
allow = ["192.168.1.0/24"]
relay = ["position", "cog-sog", "heading", "depth", "ais"]
course = true
```

| Setting | Says |
| --- | --- |
| `signalk.address` | the address and port to serve Signal K on; without it nothing is served |
| `signalk.allow` | the addresses and ranges that may connect |
| `signalk.relay` | which measured values are passed on; none without it |
| `signalk.course` | serve the active course |

A change is taken at the next start. The engine reads the settings and gives them to the program that
serves, through `engine-api`.

The kinds are those of SPEC-0160 that are values, with two more:

| Kind | Paths |
| --- | --- |
| `position` | `navigation.position` |
| `cog-sog` | `navigation.courseOverGroundTrue`, `navigation.speedOverGround` |
| `heading` | `navigation.headingTrue`, `navigation.headingMagnetic` |
| `depth` | `environment.depth.*` |
| `speed` | `navigation.speedThroughWater` |
| `wind` | `environment.wind.*` |
| `water-temperature` | `environment.water.temperature` |
| `rudder` | `steering.rudderAngle` |
| `ais` | what AIS says of other stations |
| `other` | every other measured path |

## What is served

| Request | Answer |
| --- | --- |
| `GET /signalk` | where the other two are |
| `GET /signalk/v1/api/` and any part below it | the values now, as one Signal K document |
| `GET /signalk/v1/stream` (WebSocket) | a hello, then deltas |
| `GET /signalk/v2/api/resources/routes`, `/waypoints`, `/…/{id}` | the saved routes and waypoints |
| `GET /signalk/v2/api/vessels/self/navigation/course` | the active course |

Units are SI and angles radians, as in the store. A time is written `2026-12-27T10:00:00.000Z`, and a
`timestamp` is left out while the engine has no date. The own vessel is
`vessels.urn:mrn:signalk:uuid:…`, the same on every start of one data directory. A library id is written as
a UUID.

Other stations are `vessels.urn:mrn:imo:mmsi:N`, `shore.basestations.…`, `aircraft.…` or `atons.…` by what
they are, with position, course, speed, heading, rate of turn, state, altitude, name, call sign, ship type,
IMO number, size, draught and destination, as far as their reports say.

## The stream

`?subscribe=self` (the default) sends the own vessel, `all` sends every vessel and station, `none` sends
nothing. A client changes this with `subscribe` and `unsubscribe` messages: a `context` (`vessels.self`,
`vessels.*`, a whole name, or `*`), and `path` patterns in which `*` stands for any text, each with an
optional `period` in milliseconds. A path is sent at most once per period: 1 s unless asked, never less
than 200 ms.

## Acceptance criteria

1. **Given** no `signalk.address`, **then** nothing listens.
2. **Given** an address that is not this computer's own loopback and no `signalk.allow`, or an address that
   does not parse, **then** nothing listens, the engine says why as a problem, and the rest of the app runs.
   A value of another setting that does not parse is a problem and that setting is at its default. A port
   that cannot be opened is said, and the app runs without serving.
3. **Given** an allow list, **then** a connection from another address is closed unanswered. A loopback
   address may always connect.
4. **Given** a request whose `Host` is a name other than `localhost` or one ending in `.local`, or whose
   `Origin` differs from its `Host`, **then** it is refused (403), so that a web page elsewhere cannot read
   the boat through a browser.
5. **Given** `GET /signalk`, **then** the answer names version 1 over HTTP and WebSocket and version 2
   over HTTP, with the host that was asked for.
6. **Given** the values of a vessel, **then** the document and the deltas name each path, its value, its
   source and its time.
7. **Given** a measured value whose kind is not in `signalk.relay`, **then** it is not served. A value
   the engine computed needs no kind.
8. **Given** a value that is stale or suspect, or that a plugin, an AI feature or a replay said, **then**
   it is not served. While a log is read, nothing of any vessel and no course is served: what is
   measured, what the engine works out from it and what a live connection says beside it.
9. **Given** a value that was sent to a client and is no longer served, **then** the client is sent `null`
   for it once.
10. **Given** a report, **then** a client is sent it at most once: nothing is repeated on a timer.
11. **Given** `ais` is relayed, **then** other stations are served while their motion is fresh, and the own
    vessel's reports are not among them. A position that is no longer current is not served.
12. **Given** no `signalk.course`, **then** the course is not served and its request answers 404.
13. **Given** `signalk.course` and an active course, **then** the v2 request gives the route, when it was activated (`startTime`), the next and
    previous points, and the stream gives `navigation.course.*`, with `calcValues` (cross-track error,
    bearing, distance, closing speed, time to go) as `null` once they are no longer computed.
14. **Given** saved routes and waypoints, **then** the resources requests give them as GeoJSON features.
15. **Given** a request that would change something (another method, or a `put` or `requestId` message on
    the stream), **then** it is refused with 405 and nothing changes.
16. **Given** more than 16 clients, a request head over 8 KiB or not complete in 5 s, a message over 16 KiB,
    or a client with more than 1 MiB waiting, **then** that connection is closed and the others go on.
17. **Given** any bytes on a connection, **then** nothing panics (fuzzed).

## Out of scope

- Changes from a client (setting a course, editing routes): they need the network API of ADR-0003, with
  pairing and TLS.
- Reading Signal K (#70), mDNS discovery (#70), TLS.
- DSC calls over Signal K: ADR-0013 rule 7 does not allow them.
- Alerts as `notifications.*`, history (`/signalk/v1/history`), charts and notes as resources.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A change is taken at the next start.** Alternative: take it while running, which closes and reopens
   the server. Cost if wrong: a restart after a change, until a screen changes these settings.
2. **Measured values need a kind, as ADR-0013 rule 6 says**, so a server with only an
   address serves only computed values. Alternative: relay everything once the
   server is on. Cost if wrong: one more line to write.
3. **A stale value is told as `null`, and raises no caution.** Rule 4 asks for a caution when an output
   stops. A server cannot raise one, the client is told at once, and the engine's own alerts for lost
   sensors still apply. Alternative: an engine operation through which a client raises the caution. Cost if
   wrong: the crew is not told on the app that a display lost a value.
4. **`signalk.course` is one switch for the course** (rule 2's explicit enablement); heading and wind are
   enabled by their kinds. The autopilot watchdog is not shared: Signal K has no watchdog, and the values
   become `null` when stale.
5. **The limits** (16 clients, 8 KiB, 16 KiB, 1 MiB, 200 ms) fit a boat with a few displays and a thousand
   stations. All are constants.
