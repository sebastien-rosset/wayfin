# ADR-0037: Time zone rules through `jiff`, the computer's zone name through `iana-time-zone`

- **Date:** 2026-12-26
- **Decider:** product owner

## Context

SPEC-0155 shows local time. It needs to apply the rules of a zone (the offset at an instant, with daylight
saving) read from the project's own time zone file, the same on every platform, and to learn the name of the
computer's zone. The file is gzip. Core crates may not reach files, clocks or the network (ADR-0014).

## Options

For the rules:

1. **`jiff`** (Unlicense or MIT). Reads TZif given as bytes, needs no system database, and can be built with
   no default features. One author.
2. **`chrono` with `chrono-tz`.** Widely used, but the rules are compiled into the program, so a new file
   would not take effect without a rebuild.
3. **`tz-rs`** (MIT or Apache-2.0). Reads TZif bytes, small. Far fewer users.
4. **Our own TZif reader.** No dependency; the version 2+ footer rules are easy to get subtly wrong.

For the computer's zone name:

1. **`iana-time-zone`** (MIT or Apache-2.0). Does that one thing on Linux, macOS, Windows, iOS and Android.
2. **`jiff`'s system support.** It looks the zone up in a database as it finds it, which needs the system's
   database or a second, bundled copy in the program.
3. **Read `/etc/localtime` ourselves.** Linux and macOS only.

## Decision

- `jiff`, default features off, is used only by the `timezones` crate, to apply TZif bytes from the file.
- `iana-time-zone` is used only by `engine`, to read the name of the computer's zone. The `TZ` variable, when
  set to a zone name, comes first.
- `flate2` (ADR-0031) is also used by `timezones`, to unpack the file, and by its tests to make one.
- Both new crates are added to `tools/allowed-deps.txt` with the code that uses them.

## Consequences

- The program carries no time zone database besides the project's file, and reads none of the system's.
- `iana-time-zone` brings the platform's binding crates on Windows and macOS.

## Revisit when

`jiff` stops being maintained, or a platform's zone name cannot be read by `iana-time-zone`.
