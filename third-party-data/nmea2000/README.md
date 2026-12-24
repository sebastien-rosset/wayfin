# NMEA 2000 recordings

Public recordings of NMEA 2000 traffic. `crates/ingest/tests/n2k_recordings.rs` runs the decoders over
them: the start of each file in every test run, every line in the nightly workflow.

| Folder | Entry in `sources.json` | What | Source and commit (all fetched 2026-12-23) | Terms |
| --- | --- | --- | --- | --- |
| `canboat/` | `canboat-n2k-recordings` | `samples/` (recordings from many boats and devices) and the analyzer's test inputs | https://github.com/canboat/canboat, `c94a019a4e03` | Apache-2.0 (`LICENSE`) |
| `go-nmea-client/` | `go-nmea-client-n2k-recordings` | Actisense and SocketCAN captures | https://github.com/aldas/go-nmea-client, `75bc78b9f6f8` | Apache-2.0 (`LICENSE`) |
| `open-ships-n2k/` | `open-ships-n2k-recordings` | a `candump` log and H5000 messages | https://github.com/open-ships/n2k, `954c662cbda5` | MIT (`LICENSE`) |
| `signalk-server/` | `signalk-n2k-recordings` | `aava-n2k.data`, ten minutes under way | https://github.com/SignalK/signalk-server, `57e9dc5058a5` | Apache-2.0 (`LICENSE`) |
| `openskipper/` | `openskipper-n2k-recordings` | a long recording, a Yacht Devices RAW sample and a weather station | https://github.com/OpenSkipper/SampleLogs, `60a7eb103d10` | CC BY-SA 3.0 with two added conditions (`LICENSE`) |

**OpenSkipper.** The files are under Creative Commons Attribution-ShareAlike 3.0, not the repository's
licence. Its `LICENSE` asks that derived works are published under the same terms, and that software
using the files names their source: these recordings come from the OpenSkipper project,
http://www.openskipper.com. Do not copy lines from them into source files or other test data.

Nothing here is edited. Left out: canboat's `samples/merrimac-actisense-serial-2011.raw`, which is over
the 50 MB limit for a file (`exclude` in `sources.json`). The nightly run does not fetch it either: it is in the
canboat "plain" form, which the other files already give two million messages of, so a test that needs the
network would add little.

Some files are in forms that nothing reads; the test lists them with the reason. Positions in the recordings are
real and are public in the source repositories.
