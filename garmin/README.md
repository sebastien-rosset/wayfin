# The Garmin watch app

A Connect IQ app, written in Monkey C, for Garmin watches (ADR-0043). While it is open it reports to
the boat's computer over Bluetooth (SPEC-0232), and shows whether it is connected, how many records
wait and which build it is. It can also record: START begins an activity with the raw accelerometer
and gyroscope samples in its FIT file, and START twice within 3 s saves it.

| Path | Holds |
| --- | --- |
| `manifest.xml` | the devices and permissions |
| `source/`, `resources/` | the app |
| `source/tests/` | unit tests, built only for `test:garmin` |

## Set up once

From the repository's root:

```sh
export MISE_ENV=garmin
mise install                                  # Java and the SDK download tool
connect-iq-sdk-manager agreement view         # Garmin's licence: read it
connect-iq-sdk-manager agreement accept
connect-iq-sdk-manager login                  # your Garmin account, in the browser
mise run sdk:garmin                           # the SDK and the fēnix 8 files
```

Make a signing key, outside the repository. Keep it: the store ties an app to its key.

```sh
mkdir -p ~/.Garmin && cd ~/.Garmin
openssl genrsa -out developer_key.pem 4096
openssl pkcs8 -topk8 -inform PEM -outform DER -in developer_key.pem -out developer_key.der -nocrypt
```

`CONNECTIQ_SDK` and `CONNECTIQ_KEY` name another SDK or key.

## Build, test, install

With `MISE_ENV=garmin`:

```sh
mise run build:garmin              # fenix847mm; or name a device of the manifest
mise run build                     # everything, the app included
mise run run:garmin                # the app in the simulator; its START button is Enter
mise run test:garmin               # unit tests; starts the simulator if none is running
mise run package:garmin            # the .iq for the store
```

To install, connect the watch by USB and copy `garmin/bin/<device>.prg` to `GARMIN/Apps`. The watch
uses MTP, so a Mac needs a tool such as OpenMTP.

## What happens to a recording

The app on the boat analyses it, not anything here (ADR-0043, SPEC-0212). Until the watch can send its
samples, copy the newest file in `GARMIN/Activity` from the watch.

## Reporting to the boat

On the boat's computer (a Mac, or Linux with BlueZ), put these two lines in `watch.toml` in the data directory, `schema = 1` and `receive = true`, and run the engine. The
Mac asks once for leave to use Bluetooth. The records of a run are in `watch-sessions/`.
