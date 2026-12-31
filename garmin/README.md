# The Garmin watch app

A Connect IQ app, written in Monkey C, for Garmin watches (ADR-0043). While it is open it reports to
the boat's computer over Bluetooth (SPEC-0232), and shows whether it is connected, how many records
wait and which build it is, on its status page. It shows the boat's values on pages of a wind dial,
numbers, trends and the next point, when the boat's `watch.toml` says `send = true` (SPEC-0234,
SPEC-0235). UP and DOWN turn the pages, and holding UP changes them. It can also record: START begins an activity with the raw accelerometer
and gyroscope samples in its FIT file, and START again stops it, to resume, save or discard. While
it records, the lower right button, or at any time a hold on the screen, marks that you are at the helm, and again that you have left it (SPEC-0236).

| Path | Holds |
| --- | --- |
| `manifest.xml` | the devices and permissions |
| `source/`, `resources/` | the app |
| `source/tests/` | unit tests, built only for `test:garmin` |

## Watches

The names are the SDK's devices. A quatix takes the build of the watch it shares its hardware with.

| Watch | Device |
| --- | --- |
| fēnix 8 AMOLED 43 mm | `fenix843mm` |
| fēnix 8 AMOLED 47 and 51 mm, quatix 8 | `fenix847mm` |
| fēnix 8 Solar 47 and 51 mm | `fenix8solar47mm`, `fenix8solar51mm` |
| fēnix 8 Pro 47 and 51 mm, quatix 8 Pro | `fenix8pro47mm` |
| fēnix 7, quatix 7 | `fenix7` |
| fēnix 7X, quatix 7X Solar | `fenix7x` |
| epix (Gen 2), quatix 7 Sapphire | `epix2` |
| epix Pro 47 mm, quatix 7 Pro | `epix2pro47mm` |
| fēnix 6 Pro, quatix 6 | `fenix6pro` |
| fēnix 6X Pro, quatix 6X | `fenix6xpro` |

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
