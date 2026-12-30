# ADR-0043: A Garmin watch app, in `garmin/`, built with the Connect IQ SDK

- **Date:** 2026-12-29
- **Decider:** product owner
- **Open:** the Bluetooth service between watch and boat, and what rate and range it reaches (#915).

## Context

The maintainer and their crew wear Garmin watches and want tactical information on them, and later
to know what the crew are doing. The first use is to record the helm's wrist motion, to see whether
it follows the rudder. What the app does will change over many pull requests; its place in the
repository and the way it is built should not.

Connect IQ, with its language Monkey C, is the only way to run an app on a Garmin watch. Its SDK is
Garmin's own, under Garmin's licence, and the files that describe each watch are downloaded after a
Garmin sign-in.

## Options

1. **A directory of this repository.** The app changes together with the engine it reads and records
   for, under one review and one set of rules. It brings a second language that the Rust checks do not
   cover.
2. **A repository of its own.** Keeps this one all Rust. A change that touches both sides becomes two
   pull requests that must be merged in step, with the rules copied to the second repository.

## Decision

Option 1.

- The app is in `garmin/`, named for the platform: one directory for whatever runs on Garmin devices.
- It is a client of the engine (ADR-0003). It holds no navigation logic, and what the engine decides
  (values, freshness, alarms) is shown or recorded as the engine gives it. It converts units itself.
- **The watch collects; the app on the boat analyses.** The watch sends what it measured over
  Bluetooth to a computer on the boat that runs the engine, periodically, and the analysis is the engine's, not the watch's
  or a script beside it. Until there is a way to send, the watch's activity file is copied by hand
  and read there.
- It is built with the Connect IQ SDK through `tools/garmin.py` and the `sdk:garmin`, `build:garmin`, `test:garmin` and `package:garmin` tasks of
  `mise.garmin.toml` (ADR-0024). `MISE_ENV=garmin mise install` installs Java and
  [`connect-iq-sdk-manager`](https://github.com/lindell/connect-iq-sdk-manager-cli), a community tool
  (Apache-2.0, not Garmin's) that downloads the SDK and device files into Garmin's usual folders. The
  version of each is pinned in the repository. Each developer signs in with their own Garmin account,
  reads and accepts Garmin's licence themselves, and keeps a signing key outside the repository.
  `mise run check` needs none of this.
- No SDK file, device file or key is committed. The project's own source is MPL-2.0 (ADR-0001).

## Consequences

- The download tool handles a Garmin sign-in. It is pinned by version and checksum, and signing in
  through the browser keeps the password out of it.
- A contributor without the SDK can change everything else. Whoever changes `garmin/` runs
  `mise run build:garmin` and `test:garmin` and says so in the pull request.
- CI compiles the app for every device in its manifest, and does not run its tests, which need the
  simulator. It signs in with a saved browser sign-in of the maintainer's own Garmin account, the
  one their watch is on, a secret of the GitHub environment `garmin`,
  because the download tool cannot fill in Garmin's sign-in form. The sign-in can expire, and a
  person then renews it. A reviewer approves each run
  before it can read the sign-in. That account also holds the watch's health and location data, so
  whoever gets hold of the sign-in may reach them.
- A Connect IQ app cannot read back what its sensor logger writes, so sending while sailing needs the
  watch to collect the samples itself.
- A Connect IQ app can only connect out over Bluetooth, so the boat's computer is the peripheral that
  the watch connects to.
- Nothing in the crates may depend on anything in `garmin/`.

## Revisit when

A second watch platform is wanted, or the app needs so much of its own tooling that it gets in the
way of the engine's.
