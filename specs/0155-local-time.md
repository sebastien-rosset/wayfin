# SPEC-0155: Local time, and a time zone file that updates without a rebuild

- **Charter job:** Plan, Navigate, Anchor, Review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0029; two to come before implementation (see "Design")
- **Builds on:** SPEC-0076 (settings, data directory), SPEC-0086 (engine-api), SPEC-0143 (active course),
  SPEC-0153 (the engine's date; [PR 566](https://github.com/sebastien-rosset/wayfin/pull/566), to merge first)

## User story

As a sailor, I want times shown in the zone I choose (local time along a coast, UTC in an ocean race, or
the time where I am going), and the zone rules kept current without installing a new version of the app.

## What stays in UTC

Every date and time that the engine keeps, computes with, records or exports is UTC. A zone is applied only
to what a person reads.

## The display zone

One setting for the boat, `display.time_zone`, so that every screen on board shows the same clock.

| Value | The zone is that of | When that cannot be known |
| --- | --- | --- |
| `computer` (default) | the computer the engine runs on | UTC |
| `utc` | UTC | |
| `arrival` | the position of the active course's last point (the go to point, or the route's last point in the direction followed) | with no active course, `computer` |
| `position` | own position | the last known position since the engine started; before any, `computer` |
| `fixed` | `display.time_offset`, minutes ahead of UTC, -720 to 840 | |

A named zone follows its daylight saving rules for the instant being shown, so an arrival next week has the
offset of next week. A position inside a country's territorial waters has that country's zone. Farther out it
has the nautical zone, a whole number of hours by longitude, so `position` changes as the boat crosses one.

`display.time_offset` is 0 by default. Both settings apply at once. "Now" is the engine's date (SPEC-0153):
while that is unknown there is no local time, only the zone, and the offset of `utc` and `fixed`.

A time is never shown without its offset (`14:32 UTC+2`, `UTC−6`, `UTC+5:45`), so that a fallback is visible.
Abbreviations such as CST are not used, as one can name several offsets.

## The time zone file

One file holds what local time needs:

- **the rules** of each zone, compiled (TZif) from the [IANA time zone database](https://www.iana.org/time-zones)
  (public domain), which had six releases in 2026 up to October;
- **the map** from a position to a zone name, simplified from
  [timezone-boundary-builder](https://github.com/evansiroky/timezone-boundary-builder) with oceans (data under
  [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/));
- the two release names, the date the file was made, and the attribution and licence of the map.

Both travel together so that the map never names a zone that the rules lack. The computer's own time zone
database is not read, so every platform gives the same answer. Only the *name* of the computer's zone is
taken from the computer.

**Built in and updated.** A copy is built into the program. A file in the data directory is used instead
when it is valid and was made later. So a new file takes effect with no rebuild, in either of two ways:

- **Download:** `timezones update` (command line), or the same operation of `engine-api` (a **change**
  operation, ADR-0003), fetches the
  published file, checks it whole, and only then puts it in the data directory. It takes effect at once in
  that engine. Nothing downloads by itself.
- **By hand:** copy the file into the data directory, for example from a USB stick. It is read at start.

The built-in copy is a file committed to the repository, so that a build needs no network. It is replaced by
pull request.

**Publishing.** A tool in `tools/` builds the file from a named release of each source. A scheduled workflow
runs it when either source has a new release, and publishes the result as an asset of a fixed release of the
repository (tag `timezones-v1`, the number being that of the file format). The address is derived when the
program is built from the repository URL in `Cargo.toml`, as the data directory's name is.

## Acceptance criteria

1. **Given** any display zone, **then** recorded files, stored rows, exports and every time `engine-api`
   gives as an instant are unchanged and in UTC.
2. **Given** an unknown date, **then** there is no local time, and `utc` and `fixed` still give their offset.
3. **Given** no saved setting, **then** the zone is the computer's; **given** a computer whose zone name is
   unknown or not in the file, **then** it is UTC.
4. **Given** `display.time_zone` = `utc`, or `fixed` with an offset, **then** that offset is used whatever
   the position and date; an offset outside -720 to 840 is refused.
5. **Given** a named zone with daylight saving, **then** instants each side of a change have their own
   offsets.
6. **Given** `arrival` and an active route, **then** the zone is that of its last point in the direction
   followed; **given** a go to, of that point; **given** no course, the computer's.
7. **Given** `position` and a fix in territorial waters, **then** the zone is that country's; **given** one
   in mid-ocean, the nautical zone, on both sides of the antimeridian; **given** the position then lost, the
   zone stays; **given** no position yet, the computer's.
8. **Given** a position and an instant, **then** `engine-api` answers the zone name, the offset and the local
   time there; **given** a position out of range, it refuses.
9. **Given** the display setting, **then** `engine-api` answers the current offset, the zone name where there
   is one, and which rule gave it, including a fallback.
10. **Given** a list of test positions at ports on each side of land and sea borders, at least 2 km from the
   border, **then** each is in the right zone, and the built-in file is under 5 MB.
11. **Given** a valid file in the data directory made later than the built-in one, **then** it is used;
    **given** one that is not later, the built-in one is used; **given** one that is damaged or of another
    format, the built-in one is used and the problem is reported like a bad setting.
12. **Given** any bytes as a file, **then** the reader accepts or refuses them without panicking (fuzz
    target), and refuses one over 20 MB, or over 64 MB unpacked.
13. **Given** an update that fails (no network, not found, cut short, damaged, made before the one in use),
    **then** it says why, and the file in use and the data directory are unchanged.
14. **Given** a published file made on the same date as the one in use, **then** the update succeeds, saying
    it is up to date, and writes nothing. **Given** a successful update, **then** later answers follow the new file without a restart.
15. **Given** `timezones status`, **then** it prints the releases, the date made and where the file in use
    came from.
16. **Given** two named source releases, **then** the builder writes a file that the engine reads, with the
    releases and the attribution in it.
17. **Given** any time printed for a person by `cli time [LAT LON]`, **then** it has its offset as
    `UTC`, `UTC+2` or `UTC+5:45`, and no abbreviation.
18. **Given** a running engine that is asked for no update, **then** it opens no connection for the file.


## Design

No screen: a head shows times and the choice once it has a design. A new core crate, `timezones`, reads the
file from bytes and answers for a position and an instant, with no clock, network or file access of its own.
It refuses a damaged file (gzip's checksum, then every length). `engine` picks the file, applies the setting,
and does the download; tests give it the address and the trusted certificate. `timezones` is added to the core
crates in `tools/check-deps.py`. `cli` has `time [LAT LON]`, `timezones status` and `timezones update`.

Three decision records come before the code, each in its own pull request:

- the library that reads TZif rules and finds the computer's zone name
  ([jiff](https://docs.rs/jiff) reads rules given as bytes);
- an HTTP client with TLS, the project's first, and which crate may use it;
- `flate2` in `timezones` (ADR-0031 allows it for recorded files).

## Budgets

No entry of `goals/budgets.toml` changes. The built-in file adds under 5 MB to the program. A position is
looked up when it moves or the setting changes, not at every store tick.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7, 9 | `engine::local_time::tests`, `crates/engine/tests` | unit, integration |
| 5, 8, 10 | `timezones::tests` | unit, table-driven |
| 8 | `crates/engine/tests` | integration |
| 11, 14 | `engine::local_time::tests` | unit |
| 12 | `timezones::tests`, fuzz target `zone_file` | unit, fuzz |
| 13, 14, 17 | `engine::local_time::tests` with a local test server | integration |
| 15, 16 | `crates/cli` binary tests | integration |
| 18 | `tools/tests` builds a small fixture; `timezones::tests` reads the committed copy | unit |

## Out of scope

- Implementing this spec: #569.
- Waypoint and arrival times on planning screens: #570. `engine-api` already answers them (criterion 7).
- Reading or sending the time offset of ZDA and PGN 129033: #571.
- Rejected: a different zone for each screen. One clock on board is what keeps a crew from misreading a time.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **The map is under ODbL.** We credit it, and publish our simplified copy under ODbL, which the file and the
   repository then say. The program's code stays MPL-2.0; this is a reading of the licence, not legal advice.
   Alternative: [Natural Earth](https://www.naturalearthdata.com/downloads/10m-cultural-vectors/timezones/)
   (public domain), which gives offsets and no zone names, so no daylight saving. Recommendation: ODbL, as
   arrival time would otherwise be wrong for part of the year. Cost if wrong: the source and builder are
   replaced.
2. **We build and publish our own file.** Alternative: download the
   [`tzdata` package on PyPI](https://pypi.org/project/tzdata/) (about 350 KB, rules only, follows IANA within
   days) and ship the map with the app: no workflow to keep, but the map changes only with a new build, and
   there are two formats. Recommendation: ours, as you asked for updates without a rebuild and both parts
   change. Cost if wrong: if the workflow breaks, updates stop until it is fixed; a fork publishes its own.
3. **The built-in copy is committed.** Alternative: fetch it when building, which keeps the repository small but
   needs a network and a pinned checksum to build. Recommendation: commit it. Cost if wrong: each replacement
   adds up to 5 MB to the history for good.
4. **The computer's zone database is not used.** Alternative: the system's copy on Linux, macOS and Android,
   which the system keeps current. It may name zones the map lacks, and differs between machines.
   Recommendation: our file, for the same answer everywhere. Cost if wrong: a boat that never updates has rules
   as old as the app, even if its system is newer.
5. **Downloads are on request only.** Alternative: check when there is a network, which keeps rules current but
   spends satellite or roaming data unasked. Recommendation: on request, as rules change a few times a year.
   Cost if wrong: an off-by-default setting is added.
6. **HTTPS is the only proof of where a file came from.** Alternative: sign the file, which also covers a copy
   passed on a USB stick, at the cost of a key to guard and another dependency. Recommendation: no signature, as
   a false file shifts displayed times only. Cost if wrong: files must then be signed and the format changes.
7. **One setting for the boat, default `computer`.** Alternative default: `position`, right on any coast, but
   the clock then changes by itself under way. Recommendation: `computer`, which needs no setup and handles
   daylight saving. Cost if wrong: one default; a boat computer left on UTC shows UTC until it is changed.
8. **`position` keeps the last zone when the fix is lost.** Alternative: the computer's zone, which jumps the
   clock each time the receiver drops. Recommendation: keep it, as a zone is not a live measurement. Cost if
   wrong: after a long outage the zone can be out of date; its offset is always shown.
9. **Limits.** Built in, under 5 MB: the size of our file is not measured, a published simplified map is
   [2.2 MB packed](https://crates.io/crates/tzf-dist), and 5 leaves it room. Test ports at least 2 km from a
   border: the margin for simplifying the outlines. Downloads of 20 MB and 64 MB unpacked: four times the
   built-in limit, and about three times that again for unpacking, to bound memory on a small computer.
   Recommendation: keep them and raise one in this spec if the built file does not fit. Cost if wrong: a number.
