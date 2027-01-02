# Using the engine from the command line

This covers routes, waypoints and tracks, the values the boat measured, and magnetic variation. Run the
program with no arguments it knows to see the list of every command.

Each command below is written as `cargo run -p cli -- …`, from a checkout.

## Data directory

Everything the engine keeps is in one directory. Without `--data-dir` it is your platform's directory for
application data, and the program says which it is on the error output. `--data-dir PATH` uses another
directory, which must exist, and comes before the command.

```sh
mkdir -p season
cargo run -p cli -- --data-dir season routes
```

## Routes, waypoints and tracks

```sh
cargo run -p cli -- import plans.gpx     # keep the waypoints and routes of a GPX file
cargo run -p cli -- waypoints            # list them, each with its id
cargo run -p cli -- routes
cargo run -p cli -- tracks               # where the boat has been
cargo run -p cli -- export > all.gpx     # all waypoints and routes as GPX
cargo run -p cli -- export ID > one.gpx  # or only those with these ids, tracks included
cargo run -p cli -- delete ID
```

While the engine runs, it adds a point to the current track every 30 s. To change that, put this in
`track.toml` in the data directory; it applies at the next start.

```toml
schema = 1
interval = 10   # seconds, 1 to 3600
```

## What the boat measured

While the engine runs on live connections, it also keeps every live value of the boat at each track interval,
in `values.db`. A replayed log adds nothing.

```sh
cargo run -p cli -- values                                           # every value
cargo run -p cli -- values --from 2027-06-01 --to 2027-06-02         # of a time
cargo run -p cli -- values navigation.speedOverGround                # of the named paths
cargo run -p cli -- export --deltas > values.jsonl                   # Signal K deltas, one a line
cargo run -p cli -- export --vtk ID > track.vtk                      # one track, for Velocitek tools
cargo run -p cli -- export --from 2027-06-01 ID > day.gpx            # part of a track
```

A date alone is taken in UTC. A time can also be given with an offset or a time zone, as the list of commands
shows.

The values take at most 1 GB; at the limit the oldest go first, and track points are never removed by it. To
change the limit, put this in `values.toml` in the data directory; it applies at the next start.

```toml
schema = 1
limit = 2_000_000_000   # bytes, 10 MB to 1 TB
```

## Magnetic variation

```sh
cargo run -p cli -- variation 48.1 -4.5               # latitude and longitude, today
cargo run -p cli -- variation 48.1 -4.5 2027-06-01    # or on a date
cargo run -p cli -- magnetic status                   # the models in use
cargo run -p cli -- magnetic update                   # fetch a newer World Magnetic Model
cargo run -p cli -- magnetic update high              # or NOAA's high resolution one
```

The models WMM2015v2, WMM2020 and WMM2025 (valid to 2030) are built in, so that a recording from 2015 on has
the variation of its own time. A newer coefficient file, fetched with `magnetic update` or copied into the
data directory as `WMM.COF` or `WMMHR.COF`, answers the dates from its epoch on, and a running engine takes
it without a restart. Nothing is fetched unless you ask for it.
