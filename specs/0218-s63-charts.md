# SPEC-0218: S-63 encrypted charts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0023, ADR-0045
- **Issues:** #823 (tracker #715). Builds on SPEC-0185 to SPEC-0187, SPEC-0198 and SPEC-0213.

## User story

As a skipper who buys official charts from a reseller, I want to add their encrypted chart sets and
permits, so that I navigate by them as by any other chart.

## What this is

S-63 protects an S-57 exchange set: each cell file is zipped, encrypted with its cell's key and
signed. A reseller sells the keys as a permit file made for one system, which the reseller knows by
its user permit. The chart compiler reads permits and protected sets; a client of `engine-api` asks
for the user permit, adds permit files and adds sets with `add_set` as before.

## Sources

IHO [S-63 edition 1.2.1](https://iho.int/uploads/user/pubs/standards/s-63/S-63_2020_Ed1.2.1_EN_Draft_Clean.pdf),
and on IHO's [data protection page](https://iho.int/en/data-protection-s-100/s-57) the S-63 test data
set (edition 1.5), the Scheme Administrator's certificate and the generic credentials for testing.

## The system's credentials

A manufacturer ID (`M_ID`) and key (`M_KEY`) and a hardware ID (`HW_ID`) make this system known to
resellers. `chart-compiler set-credentials` takes them on its input as TOML (`m_id`, `m_key`, `hw_id`)
and keeps them as a secret (SPEC-0311). The program ships none. No operation gives `M_KEY`, `HW_ID` or a cell key back, and no message holds one.

## Operations

| Operation | Does |
| --- | --- |
| `user_permit()` (`ChartChange`) | the 28 characters to give a reseller, or none without credentials |
| `add_permits(file)` (`ChartChange`) | installs the records of a `PERMIT.TXT` and answers for each |
| `permits()` (`ChartChange`) | each installed permit: cell, data server, expiry date, whether it has expired or expires within 30 days |

A permit record is refused, alone, when it is not of the standard's form or its checksum is not this
system's. Each data server's permits are kept apart; a later one for the same cell and server takes
the earlier one's place. Each received file is kept as it came.

## Adding a protected set

A cell with a signature file beside it (S-63 5.3.2) is protected. For each of its files, in order:
the signatures are checked, the file is decrypted with the permit's first cell key and, failing
that, its second, unzipped, and read as SPEC-0185 and SPEC-0186 read a file, its catalogue checksum
being that of the plain file.

No decrypted file is written anywhere. Where the store keeps a cell's files to apply later updates
(SPEC-0187), it keeps a protected cell's as they were received, and opens them with the keys of any
permit installed for the cell, earlier ones included. Protected updates alone are not applied to a
cell that was added unencrypted: it is marked behind until its base cell is added.

A plain set may replace a protected cell, as it may any other. The answer then says so
(`ReplacedProtected`), because nothing signs what took its place.

A base cell that cannot be taken is refused, with the reason (no credentials, no permit, permit
expired, signature, does not decrypt), and a stored cell of its name is marked behind. An update that
cannot be taken counts as missing.

## Signatures

The Scheme Administrator's certificate is installed by the user as `IHO.CRT` in the data directory.
A cell file's signature file holds the data server's signature of the encrypted file and the
Administrator's signature of the data server's key, both DSA with SHA-1. As in SPEC-0213:

- **With the certificate,** both must hold, and a protected cell without a signature that does is not
  decrypted. An installed file that is not a certificate refuses every protected cell.
- **Without it,** the file must still match the key that its signature file holds, and each cell
  added is reported as `Unverified`.

A certificate past its date warns (`CertificateExpired`) and does not refuse.

## Expiry

A permit's expiry ends the right to newer data, not the use of the chart (S-63 10.5.5, 10.7.1.1):

- A base cell or update issued after the expiry date is not taken, nor one that does not say when
  it was issued once the permit has ended. A base refused for this leaves the stored cell unmarked,
  and the updates issued in time are still applied to it.
- A cell issued up to it is taken, and stays.
- While a stored protected cell's permit has expired, every answer that uses it reports it as
  behind (SPEC-0191) because the permit expired, unless it is already behind for another reason. The
  cell is never hidden or removed for it. Adding a later permit ends this without adding the set
  again.

The date is the system's. Where the store knows of an update that it does not hold, the cell is
reported as behind for that, which says more.

## The product listing

A set may hold `INFO/PRODUCTS.TXT` (S-63 6.2): the data server's current edition and latest update
of each cell. After the set's cells are compiled, each stored protected cell that the listing names
and that is older than it says, or that it says is cancelled (edition 0), is marked behind. The
listing is not signed. A false one can only add warnings, and it never removes one.

## Acceptance criteria

1. **Given** IHO's generic test credentials, **then** the user permit is the one IHO publishes for
   them; **given** none, **then** there is none; **given** a file that is not three well-formed
   values, **then** the operation says so.
2. **Given** a permit file, **then** its records are installed or refused as above, permits of two
   data servers are both kept, and `permits` lists them with their expiry.
3. **Given** a protected set and its permits, **then** `add_set` leaves in the store what the same
   set unencrypted would, with updates applied, also when only the second cell key opens a file, and
   when a later permit no longer holds the key of a file that is kept.
4. **Given** a protected cell without credentials or a permit, or whose keys do not open it, or whose
   plain file is not what the catalogue says, **then** it is refused as above; **given** such an
   update, **then** the cell is added and behind.
5. **Given** an installed certificate, **then** a changed file, a missing or wrong signature, or a
   data server key the certificate did not sign is refused before anything is decrypted; **given** a
   plain set that replaces a protected cell, **then** the answer says so.
6. **Given** no certificate, **then** a set is added with `Unverified`, and a file that does not match
   its signature file is still refused.
7. **Given** an expired permit, **then** only data issued up to its expiry is taken and every answer
   using the cell says the permit has expired; **given** a later permit, **then** it no longer does.
8. **Given** a protected set, **then** no file under the data directory holds a decrypted cell file,
   also when the stored cell was added unencrypted, and no answer or message holds `M_KEY`, `HW_ID`
   or a cell key.
9. **Given** any bytes as a permit file, signature file, certificate or cell file, **then** there is
   no panic, and no more is held than a cell file may be.
10. **Given** IHO's S-63 test data set, **then** its valid permits and cells are taken, and its
    erroneous permits, certificates, signature files and archives are refused.
11. **Given** a set with a `PRODUCTS.TXT`, **then** a stored protected cell of an edition or update
    older than its entry, or whose entry says it is cancelled, is marked behind.

## Design

No UI.

## Budgets

None in `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The program ships no manufacturer key.** A real permit needs an `M_ID` and `M_KEY`, which IHO
   gives under its OEM agreement to "the Company" that signs it, after it has passed the test data.
   The agreement forbids disclosing `M_KEY` without IHO's written consent, so it cannot be in this
   repository, and in a released binary it can be dug out. It also asks for compiled data that cannot
   be copied to another system (#970). The product owner chose on 2026-12-30 to build against the
   test credentials and to decide about applying later. **Until a key exists, no crew can use bought
   charts.**
2. **Credentials are a file in the data directory, not settings.** Settings are readable through
   `engine-api`, MCP included. Cost if wrong: one reader moves.
3. **Without the Administrator's certificate, sets are still taken,** as SPEC-0213 does for S-101.
   S-63 says to decrypt only what is authenticated. Alternative: refuse until it is installed. Cost
   if wrong: a forged chart is added with only the `Unverified` warning. IHO would likely not accept
   this in a compliance test.
4. **A data server key must be signed by the installed certificate.** S-63 10.6.2.1 lets a client warn
   and carry on for another signer. Refused here: with no screen, a warning is easy to miss.
5. **A plain set may replace a protected cell, with a warning.** A plain set is trusted for every
   other cell, and refusing would leave a skipper no way back from a lapsed subscription to a free
   chart. Cost if wrong: an unsigned file takes the place of an authenticated one, and only the
   answer to adding it says so. Alternative: refuse.
6. **IHO's test data is not committed.** Its terms allow testing only and no copying. Tests build
   their own sets; criterion 10 runs from a download that git ignores.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 9 | `chart-compiler::compile::tests::s63` | unit, on sets built in the test |
| 1, 2 | `crates/engine/tests/chart_library.rs`; `chart::report::tests` | integration, unit |
| 9 | fuzz `s63_permit`, `s63_signature` | fuzz |
| 10 | `crates/chart-compiler/tests/s63.rs` (`mise run data:s63`) | integration, on the downloaded test data |

## Out of scope

- Encrypted S-101 datasets (S-100 Part 15): #969.
- Protecting the compiled store, needed before a real manufacturer key: #970.
- Keeping the listing to judge cells added later. Sets on several media (S-63 Appendix 2): each media folder is added by itself.
- The ENC update status report of S-63 Annex C: type approval, which the charter does not ask for.
