# SPEC-0311: Passwords and other secrets

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0057, ADR-0055, ADR-0045

## User story

As a crew member, I want the passwords I give the engine kept where my computer or phone keeps
secrets, so that a lost device or a copied data directory does not give them away.

## Acceptance criteria

A secret has a name of lower-case letters, digits and hyphens, and is UTF-8 text.

### Keeping

1. A secret is kept in the first of the computer's stores that takes it and gives it back. A store
   that does not is passed over. When none does, it is a private file, `secrets/<name>` in the data
   directory; where the system has no private file (Android, iOS), keeping it fails and says why.
2. A private file is readable by its owner only, as is `secrets/` (Unix), and holds the secret as it
   is.
3. Of a secret in a store, the data directory holds `secrets/<name>.store`: which store, and what
   that store needs to find it. The secret is nowhere in it.
4. Keeping a secret anew leaves one copy: the file or the item in a store that held the old one is
   removed. Removing a secret removes it from where it is, with what a cut write left; removing one
   that is not there succeeds, and so does removing the record of a store this computer lacks.
5. Reading a secret whose store does not give it back is an error that names the store. No other
   store and no file is tried.
6. What holds a secret can be asked without reading it.
7. Nothing formats a secret as text: its debug form does not hold it.
8. A `.store` file that is not one is an error; no bytes in it cause a panic.

### Linux

9. The stores are, in this order, systemd's credential service and the desktop's Secret Service.
10. The credential service is asked over its socket for a credential of the engine's own user. Only a
    blob encrypted with the host key, alone or with a TPM, is taken; which of the two is what the
    secret is said to be held by. An answer that is an error, cut short or not such a blob passes
    the store over, and none causes a panic.
11. The Secret Service is not used where there is no session bus, and reading never waits for a
    person to unlock a key ring.

### Other systems

12. Windows keeps secrets in the Credential Manager, for this computer only; macOS in the Keychain;
    iOS in the Keychain, readable after the first unlock and never leaving the device; Android under a
    Keystore key.

### The engine

13. The mail password is kept this way, and `MailRead` says what holds it. `cli mail` shows it.
14. The S-63 credentials are kept this way. `chart-compiler set-credentials` takes them on its
    input, keeps them only if they are credentials, and answers with the user permit;
    `remove-credentials` removes them. No message holds `M_KEY` or `HW_ID`.
15. A data directory that the engine creates is readable by its owner only (Unix).

### Phone backups

16. The Android app keeps `secrets/` and the Keystore store's preferences file out of the cloud
    backup and out of a transfer to another device.

## Design

No screen.

## Budgets

None: nothing on a render, routing or startup path.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 7 | `secrets::tests` | unit, with stand-in stores |
| 8 | `secrets::tests`, fuzz `secrets/stored` | unit, fuzz |
| 9 to 11 | `secrets::linux` tests, fuzz `secrets/reply` | unit with a stand-in service, fuzz |
| 13 | `engine::mailbox::tests`, `cli/tests/mail.rs` | unit, integration |
| 14 | `chart-compiler` tests | integration |
| 16 | `tools/tests/test_android_backup.py` | reads the manifest and its rules |
| 15 | `secrets::tests`, `cli/tests/mail.rs` | unit, integration |

Criterion 12 is the system's own stores, which CI does not have: the code for each is compiled for
its system, and tried by hand on a device.

Not implemented: #1288, criteria 12

## Out of scope

- Trying the stores of Android and iOS on a real device: #1288; of Windows and macOS: #1289.
- OAuth tokens (#1212, #1213) and the network API's keys (#311), which will use this.
- A passphrase at start (ADR-0057).
