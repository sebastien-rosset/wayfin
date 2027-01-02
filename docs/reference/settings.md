# settings

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## alarms

### `alarm.cpa`

A vessel that will pass closer than this is an alarm.

Raises the collision alarm when another vessel's closest point of approach is under this distance within alarm.tcpa. Larger warns of wider passes, and more often.

- Type: number, 50 to 18520 m
- Default: 926
- Safer: larger
- A change applies: at once
- Related: alarm.tcpa, alarm.guard_radius

### `alarm.escalation`

A warning that nobody acknowledges for this long is an alarm.

A warning of the engine itself that stays unacknowledged this long becomes an alarm; warnings from devices, and those about actions, keep their priority. Longer leaves more time before it sounds as one.

- Type: number, 60 to 300 s
- Default: 300
- Safer: smaller
- A change applies: at once
- Related: alarm.silence

### `alarm.guard_radius`

A target closer than this is a warning. With no value there is no guard zone.

Raises a warning for any target inside this distance, whatever its course. Larger guards a wider circle.

- Type: number, 50 to 18520 m
- Not stated: there is no guard zone
- Safer: larger
- A change applies: at once
- Related: alarm.cpa

### `alarm.lost_range`

A vessel under way closer than this is missed when it is no longer heard.

A vessel under way that was closer than this and stops being heard is reported as lost. Larger reports vessels further off.

- Type: number, 500 to 100000 m
- Default: 3704
- Safer: larger
- A change applies: at once
- Related: alarm.cpa

### `alarm.silence`

How long a silenced alert stays quiet.

Silencing an alert keeps it quiet this long, after which it sounds again if it still holds. Longer keeps it quiet longer.

- Type: number, 10 to 120 s
- Default: 30
- Safer: smaller
- A change applies: at once
- Related: alarm.escalation

### `alarm.tcpa`

How far ahead a close pass is an alarm.

Only a closest point of approach reached within this time raises the collision alarm. Larger warns earlier, and of vessels further off.

- Type: number, 60 to 3600 s
- Default: 900
- Safer: larger
- A change applies: at once
- Related: alarm.cpa

## boat

### `design.air_height`

The boat's height above the water.

The height of the mast and what is on it above the water. A route check or search that names no boat uses it for bridges and cables, and needs design.draft and design.beam too.

- Type: number, 0.1 to 100 m
- Not stated: a route check or search that names no boat cannot run
- A change applies: at once
- Related: design.draft, design.beam

### `design.beam`

The boat's width.

The width of the boat. A route check or search that names no boat keeps half of it, plus the clearance, from dangers.

- Type: number, 0.1 to 40 m
- Not stated: a route check or search that names no boat cannot run
- A change applies: at once
- Related: design.draft, design.length

### `design.draft`

The boat's draft.

How deep the boat reaches below the water. A route check or search that names no boat adds the under-keel clearance to it.

- Type: number, 0.1 to 30 m
- Not stated: a route check or search that names no boat cannot run
- A change applies: at once
- Related: design.beam

### `design.length`

The boat's length overall.

The length of the boat overall. Nothing computes with it yet.

- Type: number, 0.1 to 500 m
- Not stated: the length is unknown
- A change applies: at once

### `vessel.gnss_from_bow`

How far the GNSS antenna is behind the bow. An anchor watch puts the anchor that far ahead.

Where the position is measured, as the distance from the bow. When an anchor watch is set, the anchor is put this far ahead of the position.

- Type: number, 0 to 100 m
- Not stated: the anchor is put at the measured position
- A change applies: at once

### `vessel.mmsi`

The MMSI of the own vessel. Without it, what the transponder says is used.

Identifies the own vessel among AIS targets, so it is not treated as another one.

- Type: text matching `^(?!000000000)(?!97[024])[0-9]{9}$`
- Not stated: what the AIS transponder reports is used
- A change applies: at once

## display

### `display.time_offset`

Minutes ahead of UTC of the fixed time zone.

How many minutes ahead of UTC the clock of screens is when display.time_zone is fixed; negative is behind. It has no effect with another choice.

- Type: whole number, -720 to 840
- Default: 0
- A change applies: at once
- Related: display.time_zone

### `display.time_zone`

Which time zone screens show times in.

Which zone times are shown in: that of the computer, UTC, that where the course arrives, that where the boat is, a fixed offset, or a named zone. It changes no stored time.

- Type: one of computer, utc, arrival, position, fixed, named
- Default: computer
- A change applies: at once
- Related: display.time_offset, display.zone_name

### `display.zone_name`

The time zone when the choice is a named one.

A name of the IANA time zone database, such as Europe/Paris, used when display.time_zone is named. A name that the zone file does not have leaves the computer's zone.

- Type: text matching `^[A-Za-z0-9_+/-]{1,64}$`
- Not stated: the computer's zone is shown
- A change applies: at once
- Related: display.time_zone

## navigation

### `navigation.arrival_radius`

How near a point of the course counts as arrived, where its leg says nothing.

The course moves on to the next point within this distance of one, unless its leg sets another, and also when the boat passes the end of the leg. Larger moves on earlier.

- Type: number, 10 to 2000 m
- Default: 185.2
- A change applies: after a restart

### `navigation.variation_source`

Which magnetic variation is used when the model and an instrument both give one.

Decides which magnetic variation is used when the built-in model and an instrument both give one.

- Type: one of model, instruments
- Default: model
- A change applies: after a restart

## recording

### `track.interval`

Seconds between the points of the current track.

The time between recorded points of the current track. Longer makes a smaller and coarser track.

- Type: whole number, 1 to 3600
- Default: 30
- A change applies: after a restart

### `values.limit`

The most bytes the kept values take; the oldest go first.

The disk space that kept values may use; when it is full the oldest are dropped. Larger keeps a longer history.

- Type: whole number, 10000000 to 1000000000000
- Default: 1000000000
- A change applies: after a restart

## signal k

### `signalk.address`

The IP address and port to serve Signal K on. With no value nothing is served.

The server listens here for Signal K clients. An address other than this computer's loopback also needs signalk.allow.

- Type: text matching `^\S+:[0-9]{1,5}$`
- Not stated: no Signal K server runs
- A change applies: after a restart
- Related: signalk.allow

### `signalk.allow`

Who may connect to the Signal K server besides this computer.

Which other computers may connect, as addresses or ranges. This computer may always connect. It is required when signalk.address is not loopback.

- Type: at most 64 texts, each matching `^[^,]+$`
- Not stated: only this computer may connect
- A change applies: after a restart
- Related: signalk.address

### `signalk.course`

Whether the Signal K server gives the active course.

Turns on serving the active course to Signal K clients.

- Type: true or false
- Default: false
- A change applies: after a restart
- Related: signalk.address

### `signalk.relay`

The measured values that the Signal K server passes on; none when absent.

The kinds of measured value that the server passes on to its clients. Each must be listed to be served.

- Type: at most 16 texts, each matching `^(position|cog-sog|heading|depth|speed|wind|water-temperature|rudder|ais|other)$`
- Not stated: no measured value is passed on
- A change applies: after a restart
- Related: signalk.address

## watches

### `watch.receive`

Whether the crew's watches may report to this computer over Bluetooth.

On, the computer offers a Bluetooth service that watches write their records to; they are kept in watch-sessions/ of the data directory and change nothing else.

- Type: true or false
- Default: false
- A change applies: after a restart
- Related: watch.send

### `watch.send`

Whether the boat's values are sent over Bluetooth to any watch near it.

On, the wind, speed, heading, depth and active course values are sent over Bluetooth about once a second. Any watch near the boat can read them.

- Type: true or false
- Default: false
- A change applies: after a restart
- Related: watch.receive
