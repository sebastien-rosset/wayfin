# Architecture decision records

ADRs on `main` are the current design direction: follow them. They are high level and leave many
details to later, so they are kept up to date like code. When the work shows that one is wrong or out
of date, change it in a pull request of its own and follow the new text once it is merged; merging is
the approval. A decision that replaces another is a new record, and the old one gets a
`Superseded by` line. Never work around an ADR in code, and never change one inside an unrelated
pull request. Full context for each is in `docs/plan.md`.

| ADR | Decision |
| --- | --- |
| [0001](0001-licence-mpl-2.0.md) | Licence: MPL-2.0 |
| [0002](0002-core-language-rust.md) | Core language: Rust |
| [0003](0003-engine-head-split.md) | The engine is a library; screens and tools are its clients |
| [0004](0004-ui-toolkit.md) | UI toolkit: Slint, pending bake-off |
| [0005](0005-plugin-interface.md) | Plugins: WASI 0.3 components in a separate host process |
| [0006](0006-chart-store.md) | Compiled chart store in SQLite |
| [0007](0007-environment-store.md) | Environment store and time model |
| [0008](0008-expression-language.md) | CEL for derived values and alarm rules |
| [0009](0009-compute-profiles.md) | Compute profiles and CPU-reference compute |
| [0010](0010-wasmtime-release-line.md) | Wasmtime release line and patching |
| [0011](0011-portrayal-engine.md) | One portrayal engine for S-57 and S-101 |
| [0012](0012-gpu-layer-wgpu.md) | GPU layer: wgpu |
| [0013](0013-data-model-signal-k.md) | Internal data model: Signal K paths, SI units |
| [0014](0014-pure-core-crates.md) | Core crates are pure: no UI, windowing, GPU or browser code |
| [0015](0015-performance-model.md) | One performance model for polars, targets and routing |
| [0016](0016-history-store.md) | History store, raw recording and high-rate data |
| [0017](0017-conditional-safety-settings.md) | Safety settings that change with conditions |
| [0018](0018-routing-problem-model.md) | Routing problem model |
| [0019](0019-s100-gridded-import.md) | S-102, S-104 and S-111 are read by a library crate of our own on the pure-Rust `hdf5-pure` |
| [0020](0020-multiscale-routing.md) | Multi-scale routing from dock to dock |
| [0021](0021-routing-profiles.md) | Named routing profiles |
| [0022](0022-geodesy-library.md) | Geodesy library and property-test framework |
| [0023](0023-fuzzing-and-benchmarks.md) | Fuzzing and benchmark tooling |
| [0024](0024-mise-tool-and-task-runner.md) | mise for tool versions and tasks |
| [0025](0025-test-quality-goals.md) | Test quality goals: mutation score gate, line coverage floor |
| [0026](0026-nmea-definition-sources.md) | Where NMEA 0183 and NMEA 2000 definitions come from |
| [0027](0027-snapshot-cell.md) | How readers get the store's snapshot: a bounded-hold lock, not "no locks" |
| [0028](0028-serial-and-sockets.md) | Serial ports and sockets: the `serialport` crate, standard threads, a `transport` crate |
| [0029](0029-configuration.md) | One configuration system: typed settings and named documents |
| [0030](0030-no-compatibility-before-pre-release.md) | No backward compatibility before pre-release |
| [0031](0031-compressed-recording-files.md) | Recorded files are compressed with gzip, through `flate2` |
| [0032](0032-routes-tracks-and-the-active-course.md) | Routes, waypoints, tracks and the active course |
| [0033](0033-xml-through-quick-xml.md) | XML is read and written with `quick-xml` |
| [0034](0034-socketcan-through-the-socketcan-crate.md) | SocketCAN is read through the `socketcan` crate |
| [0035](0035-one-model-codecs-and-time.md) | One model for boat data, a codec for each protocol, time in every statement |
| [0036](0036-tcp-output-options-through-socket2.md) | What TCP holds back is bounded through the `socket2` crate |
| [0037](0037-time-zones-through-jiff-and-iana-time-zone.md) | Time zone rules through `jiff`, the computer's zone name through `iana-time-zone` |
| [0038](0038-http-downloads-through-ureq.md) | Downloads use `ureq` with rustls, from `engine` only |
| [0039](0039-signal-k-server.md) | Signal K is served by a small server crate, with `tungstenite`, `httparse` and `serde_json` |
| [0040](0040-documents-edited-through-toml-edit.md) | The engine edits saved documents through `toml_edit` |
| [0041](0041-triangulation-through-spade.md) | The routing mesh is triangulated by the `spade` crate |
| [0042](0042-routing-decisions-are-settings.md) | Every routing decision is a setting; one that is off runs no code |
| [0043](0043-garmin-watch-app.md) | The Garmin watch app is in `garmin/`, built with the Connect IQ SDK |
| [0044](0044-cryptography-through-aws-lc-rs.md) | Cryptography is done by `aws-lc-rs`, certificates read with `x509-cert` |
| [0045](0045-s63-through-blowfish-and-dsa.md) | S-63 is read with the `blowfish` and `dsa` crates |
| [0046](0046-grib2-through-the-grib-crate.md) | GRIB2 is decoded by the `grib` crate, behind the project's own framing check |
| [0047](0047-bluetooth-peripheral-through-ble-peripheral-rust.md) | The boat is a Bluetooth peripheral through `ble-peripheral-rust`, on a Mac first |
| [0048](0048-client-protocols.md) | Other programs: Signal K for existing apps, HTTP and WebSocket with JSON for the network API, no gRPC |
| [0049](0049-raster-chart-tiles.md) | Raster charts are read by our own code and tiled as lossless WebP with `image-webp` |
| [0050](0050-geotiff-through-tiff.md) | GeoTIFF is read through the `tiff` crate, placed by our own code |
| [0051](0051-download-manager.md) | One download manager in `engine`; configuration may ask for downloads, under rules |
| [0052](0052-portrayal-rules-in-lua-and-cpu-pictures.md) | The IHO portrayal rules run in Lua 5.4 through `mlua`; headless pictures are drawn on the CPU by our own code |
| [0053](0053-chart-pictures-drawn-with-wgpu.md) | Chart pictures are drawn with wgpu by `chart-render`, the renderer the screen will use |
| [0054](0054-world-map.md) | The coarse world map is OpenStreetMap land with Natural Earth lakes, outside the chart store |

Ideas that shaped these records are GitHub issues labelled `idea`; `arch-now` marks the ones that
affect a data model or interface the basics define now.
| [0055](0055-email-through-our-own-clients.md) | The engine sends and collects email by our own SMTP, IMAP and POP3 clients, through an account the crew sets |
| [0056](0056-shared-app-layers.md) | The screens share a map view crate and the renderer; platform shells are thin |
| [0057](0057-secrets-in-key-stores.md) | Secrets are kept in the system's key store, with a private file where there is none |
