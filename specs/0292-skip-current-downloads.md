# SPEC-0292: a published file the program already has is not downloaded again

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051, ADR-0038, ADR-0054
- **Issues:** #1255

## User story

As a skipper paying for every byte, I want a download to fetch nothing large when the program already
has the published file, also when that copy came with the program.

## What this is

It covers the files the project publishes as release assets: the world map (SPEC-0286), the time
zone file (SPEC-0155) and the magnetic models (SPEC-0174).

- The workflow that publishes a file also publishes `<name>.sha256` beside it: one line in the form
  `sha256sum` writes.
- A download job or update operation asks for that line first. It computes the SHA-256 of the copy
  in use: the file in the data directory, or, with none there, the one beside the program or built
  into it. For the world map it is the later built of the two. A damaged file in the data directory
  is always fetched again.
- When that copy has the published SHA-256, the answer is "up to date" and the file is not asked
  for.
- Otherwise the file is fetched, and is used only if it has the published SHA-256. The checks of its
  own spec still apply.

No table of versions or hashes is kept: they are computed from the files, so a file copied by hand
counts and nothing can fall out of step.

The other downloads know already what is current: a chart set by the server's entity tag
(SPEC-0269), a chart cell by the edition and update in NOAA's catalogue (SPEC-0285), and a forecast
by its run and hour (SPEC-0265).

## Acceptance criteria

1. **Given** the copy in use, in the data directory or beside the program, with the published SHA-256, **when**
   its download runs, **then** it succeeds as up to date, only the `.sha256` file is asked for, and
   nothing is written.
2. **Given** no file in the data directory and a built-in magnetic model or time zone file with the
   published SHA-256, **then** the same.
3. **Given** the copy in use does not have the published SHA-256, **then** the file is fetched, checked as its own
   spec says and installed.
4. **Given** a fetched file without the published SHA-256, **then** it is not installed, the copy
   held stays, and a job tries again later.
5. **Given** no `.sha256` file on the server, **then** the download does what it did before this
   spec.
6. **Given** any bytes as the `.sha256` file, **then** reading them does not panic, and what is not a
   SHA-256, or is over 1 KiB, fails the download and leaves the copy held.
7. **Given** a downloaded copy that is damaged, **then** it does not count, and the file is fetched.
8. **Given** the publishing workflows, **then** each uploads the `.sha256` of exactly the file it
   uploads, after it, removing the old one before the file is replaced, and the time zone workflow
   also publishes when the `.sha256` is missing.
9. **Given** a published world map older than the downloaded one, **then** it is fetched once and not
   again while the published SHA-256 is the same.
10. **Given** a bundled world map whose path a client gives, to its queue or to a running engine,
    that has the published SHA-256, **then** the job is complete and fetches only the SHA-256.

## Design

No UI. SHA-256 comes from `aws-lc-rs`, which the engine already links under TLS. No new dependency.

## Budgets

None in `goals/budgets.toml`. A download that finds nothing new is one request of under 1 KiB.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4, 7 | `engine/src/jobs/world/tests.rs`, `magnetic/tests/update.rs`, `local_time/tests.rs` | integration |
| 5 | the tests of SPEC-0155, 0174 and 0286, whose server publishes no `.sha256` | integration |
| 6 | `engine/src/download/published/tests.rs`, fuzz target `published_hash` | unit, property and fuzz |
| 8 | `tools/tests/test_published_sums.py` | unit |
| 9, 10 | `engine/src/jobs/world/tests.rs` | integration |

## Out of scope

- The Open Waters tide database, whose registry gives a version and a hash of its own: SPEC-0257,
  criterion 7.
- Telling a client that a newer file is published without being asked to download it.
- Putting the published world map in a release package: #1234.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A `.sha256` file beside each asset.** Alternative: ask GitHub's release API, which already gives
   a digest for each asset. That publishes nothing new, but ties the engine to GitHub's API, its JSON
   and its limit of 60 unsigned requests an hour for one address, which a marina's shared connection
   can use up. Recommended: the file. If wrong, the engine's reader and three workflow steps change.
2. **The release package must take the published world map, not build its own.** The map holds the
   day it was built, so a second build of the same coasts has another SHA-256. Alternative: leave the
   day out of the comparison, which needs a second hash that only the world map has. Recommended:
   package the published file (#1234). A map built for development counts as different.
3. **A monthly world map counts as new, although little differs.** OpenStreetMap coasts change
   somewhere every month, so a crew that repeats the job fetches 7.7 MB each time. Alternatives:
   publish quarterly, or publish per tile and fetch the changed ones. Recommended: keep monthly, as
   the job runs only when asked or configured.
4. **A file that does not match its published SHA-256 is refused**, and a job tries again later.
   Alternative: install it if it reads whole, which takes a newer file a moment early but loses the
   check. Recommended: refuse. The workflows remove the old `.sha256` before replacing a file, so a
   mismatch lasts only for a request that straddles a publication. It proves no origin, as both come
   from the same release. If wrong, one file is fetched twice.
5. **The line is at most 1 KiB.** A `sha256sum` line is 64 digits and a name, under 100 bytes here;
   the limit leaves room for a long name and keeps a wrong server from sending much. Each file has
   its own line, so it does not grow with the number of files.
