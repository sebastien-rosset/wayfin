# ADR-0031: Recorded files are compressed with gzip, through `flate2`

- **Date:** 2026-12-24
- **Decider:** product owner

## Context

SPEC-0095 writes recordings as plain text. A recorder keeps them on a small computer's SD card, under a
size limit per recording, so their size decides how far back a boat can look. ADR-0016 wants the full
recording compressed, and a new dependency needs a record (#343).

The exchange forms (`candump` and timed NMEA 0183) exist so that other tools can read them, and a
summary is opened in a spreadsheet. A compressed file has to stay easy to open.

Measured on 2026-12-24 on five public sample logs (19 kB to 3 MB, from the canboat and Signal K server
repositories), one core of a 4-core x86 machine:

| Method | Size reduction | Compression speed |
| --- | --- | --- |
| gzip level 6 (`flate2`, Rust back end) | 6.7 to 11.4 times | 40 to 108 MB/s |
| zstd level 3 | 6.3 to 12.7 times | 225 to 370 MB/s |
| zstd level 9 | 7.7 to 13.5 times | 31 to 118 MB/s |
| lz4 (`lz4_flex`) | 3.5 to 6.5 times | 480 to 1200 MB/s |

Reading gzip back ran at 480 to 820 MB/s. A Raspberry Pi 5 was not measured.

## Options

1. **gzip, with `flate2` and its Rust back end.** Every desktop system and most tools open it
   (`zcat`, `zless`, file managers). No C code. `flate2` and what it pulls in (`miniz_oxide`,
   `adler2`, `crc32fast`, `simd-adler32`, `cfg-if`) pass the licences of `deny.toml`. Some of them use
   `unsafe` for SIMD; ours does not.
2. **zstd (`zstd`, bindings to the C library).** Several times faster at about the same size, or up to a
   fifth smaller at level 9. It builds C code for every target, and fewer users can open the files.
3. **zstd in Rust only.** The established Rust crate (`ruzstd`) is first a decoder; we would depend on a
   young encoder.
4. **lz4.** Fastest, and keeps about twice as much on disk as gzip.
5. **Call the system's `gzip`.** No crate, but not there on Windows, iOS or Android.
6. **No compression.** A 1 GB limit holds 6 to 11 days of full data (SPEC-0095, Decision 3).

## Decision

Option 1.

- `flate2` with its default Rust back end is added to `tools/allowed-deps.txt`, used by `engine` (to
  write) and `transport` (to read).
- A compressed file of a recording is a standard gzip file named `<name>.gz`, which any gzip tool reads.
- Whatever replays a log reads gzip as well as plain text, and knows it by its first bytes.
- This covers the files of SPEC-0095. The native full recording (#122) chooses its own framing, since it
  has to be compressed while it is written.

## Consequences

- The same limit keeps several times more history.
- An open file stays plain text; only a closed one is compressed.
- Compression costs processor time once per file, away from the input path.

## Revisit when

Compression is a measurable part of the load on the smallest supported device, or the native full
recording picks a method that would serve these files too.
