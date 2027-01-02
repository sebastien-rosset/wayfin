# ADR-0057: Secrets are kept in the system's key store, with a private file where there is none

- **Date:** 2027-01-01
- **Decider:** maintainer
- **Amends:** ADR-0055 (where the mail password is kept)

## Context

The engine has to keep secrets: a mail password (ADR-0055), the S-63 manufacturer key (ADR-0045),
later OAuth tokens and the network API's keys. Each feature keeping its own would give each its own
mistakes. ADR-0055 keeps the mail password in a private file in plain text, which a stolen phone or
laptop, or a copy of the data directory, gives away. Android also copies an app's files to its backup
unless told not to.

A computer on a boat restarts after a power cut with nobody there, so what it needs to sign in it has
to be able to read by itself.

## Options

1. **A private file everywhere.** No dependency. Whoever has the disk or a copy has the secret.
2. **The system's key store where one works unattended, the file elsewhere.** Protects a stolen
   phone or laptop and copies of the data directory. A dependency and device testing per platform.
3. **A file encrypted with a key kept beside it.** Whoever copies one copies both.
4. **A file encrypted with a passphrase.** Protects a stolen disk, but nothing signs in after a
   restart until somebody types it.

## Decision

Option 2.

- **One crate, `secrets`, which only `engine` and `chart-compiler` may use**, keeps, reads and removes secrets by name.
  Every feature of the engine uses it. A secret is never in a log, debug output, export or report,
  and no client reads one back.
- **The system's key store** where there is one: Keystore on Android, Keychain on iOS and macOS,
  Credential Manager on Windows, through `keyring-core` and one store crate each.
- **On Linux, the first of these that works** when the secret is given:
  1. systemd's credential service, bound to a TPM.
  2. The same service with its host key, which only root reads. systemd chooses between the two; the
     engine asks for a credential of its own user and needs no privilege. systemd 256 or newer.
  3. The desktop's key ring (Secret Service), which needs somebody logged in.
  4. The private file.
- **A private file in `secrets/`** wherever no store can be used, except on a phone (Android, iOS),
  where keeping the secret fails instead: a file there would be copied to the phone's backup. A
  client can read what holds a secret, so a weaker store is never used silently.
- A secret that is in a key store and cannot be read from it is an error that names the store. It
  does not move to a file by itself.
- **A phone's backup never holds a secret that can be read.** A backup of a computer copies its
  private files, as it copies everything else.
- **The engine makes its data directory readable by its owner only**, which covers tracks and other
  private data.
- The S-63 credentials are given to `chart-compiler`, which keeps them as a secret too.
- **An Android app's `secrets/` and key store preferences are kept out of its backups** by its
  manifest's rules.
- The network API keeps a hash of each paired client's key, never the key.

## Consequences

- A copied data directory no longer carries the secrets kept in a key store: they are given again on
  the new computer.
- systemd's host key without a TPM is on the same disk as the secret: it protects a copied data
  directory or backup, not a stolen disk.
- Each key store is tried on a real device before it is relied on; CI can test only the file and a
  stand-in store.
- The crates are MIT or Apache-2.0. The Secret Service is reached through `dbus-secret-service`,
  which builds `libdbus` from source (as ADR-0047 does already).

## Revisit when

A crew needs a stolen disk protected on a computer with no TPM and nobody logged in, and accepts
typing a passphrase after each restart.
