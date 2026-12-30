# Security policy

This software reads charts, instrument data and weather files, and can serve data on a boat's
network and send a course to other equipment. A vulnerability in it can matter for safety, so
please report one privately.

**Status:** pre-alpha. It is not ready to navigate by, and no version of it has been released.

## Report a vulnerability

Use [**Report a vulnerability**](../../security/advisories/new) (also under the repository's
**Security** tab). The report is visible only to you and the maintainer. Do not open a public issue,
discussion or pull request for a vulnerability.

Include what you can of:

- the commit you tested, the platform and how it was built;
- what an attacker needs (on the boat's network, a crafted file, a serial device, ...) and what they
  gain;
- steps, an input file or a test that reproduces it;
- whether it is already public, and any date you plan to publish.

A report without all of this is still welcome. Please test only on your own equipment, never on a
system that someone is using to navigate.

## What to expect

One person maintains this project in their spare time, so these are aims, not guarantees:

- an acknowledgement within 7 days;
- a first assessment (accepted or not, and how serious) within 14 days;
- a fix on `main`, then a published GitHub security advisory that credits you, unless you prefer not
  to be named.

Please keep the report private until the fix is public, or for 90 days from the report, whichever
comes first. There is no bug bounty.

## Supported versions

Only the current `main` branch gets fixes. Nothing is backported before a first release.

## What is in scope

For example:

- a crash, hang, unbounded memory or disk use, or code execution caused by input from outside:
  charts and exchange sets, NMEA 0183, NMEA 2000, AIS, Signal K, GPX, GRIB, recordings, downloaded
  data files;
- a connection that gets past an allow list, or reads or changes more than it was allowed to;
- a chart or a downloaded file that is accepted although its check should have rejected it;
- something sent to the autopilot, the alarms or an output that the user's settings do not allow;
- a stale or replayed value presented as live because of crafted input;
- a secret or a position written or sent where the user did not ask for it;
- a weakness in the build, CI or release files of this repository.

A vulnerability in a dependency is best reported to its own project. Tell us too if this software
uses it in a way that is affected.

## Known limits, by design

These are not vulnerabilities on their own. A way to get further than they describe is.

- NMEA 0183 and NMEA 2000 carry no authentication. Whoever can send on a connection you have set up
  can feed it false data. A UDP input takes datagrams from any sender that can reach it.
- The NMEA 0183 TCP server and the Signal K server have no password and no encryption. They are off
  until you set them up, and an allow list says who may connect from another computer. Anyone on that
  list can read what is served, the boat's position included.

Run the boat's network as one you trust: a password on the Wi-Fi, no guests on it, and no ports
forwarded to it from the internet.
