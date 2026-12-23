# gpsd test logs (recorded receiver and instrument output)

Recordings that people submitted to the gpsd project from real receivers, chartplotters, instruments and
AIS stations. `crates/ingest/tests/recordings.rs` runs the decoders over every one of them.

| Folder | Entry in `sources.json` | What | Source |
| --- | --- | --- | --- |
| `gpsd-logs/` | `gpsd-test-logs` | `test/daemon/*.log`, `test/sample.aivdm` (AIS sentences of every message type) and `COPYING` | https://gitlab.com/gpsd/gpsd, commit `007bd8539af1e48d7b90c89e0e75a963bc0e7392` (2026-12-21), fetched 2026-12-22 |

**Terms.** BSD-2-Clause: `gpsd-logs/COPYING`, which carries the copyright notice that the licence asks
to keep. Most logs name the licence in their header; the others are covered by the project's
compilation copyright. Some headers name the person who submitted the recording and roughly where it
was made; they are public in gpsd's repository.

Nothing here is edited. To take newer logs, run
`python3 tools/fetch_third_party_data.py update gpsd-test-logs --ref master`; the test then says which
counts changed.
