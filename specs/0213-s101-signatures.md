# SPEC-0213: signatures of S-101 exchange sets

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0044
- **Issues:** #883, #920 (tracker #715). Changes SPEC-0208.

## User story

As a skipper, I want a chart that was changed on the way, or that is not from who it says, to be
refused, so that I do not navigate by it.

## Sources

IHO [S-100 edition 5.2.0](https://iho.int/uploads/user/pubs/standards/s-100/S-100_5.2.0_Final_Clean.pdf),
Part 15, clause 15-8, and the signed S-101 trial sets of the UK and French hydrographic offices.

## What is signed

Every dataset and support file of an exchange set is signed with ECDSA on the curve P-384 with
SHA-384 (`ECDSA-384-SHA2`), before any compression. The catalogue lists each signature with the
certificate that made it, and `CATALOG.SIGN` signs the catalogue itself. A certificate is signed by
the Scheme Administrator, whose own certificate is not in the set, or by a domain coordinator whose
certificate is in the set and is itself signed by the Scheme Administrator.

## The installed certificate

The Scheme Administrator's certificate is installed by the user as `IHO.PEM` in the data directory,
as the IHO publishes it. It is not shipped with the program.

- **With it,** a set is taken only if `CATALOG.SIGN` signs its catalogue, and a file only if it is
  signed; each by a certificate that leads to the installed one. An installed file that is not a
  certificate refuses every S-100 set.
- **Without it,** who signed cannot be told. What can be checked still is: a signature that does not
  match its file, by the certificate that the set holds for it, refuses it. Each cell that is added
  is reported as `Unverified`.

A refused base cell is refused as `Signature`, a refused update counts as missing, a refused support
file is not kept, and a refused catalogue refuses the set.

A certificate that is past its date does not refuse: the cells are reported with the warning
`CertificateExpired`, every cell of the set when it is the catalogue's or a support file's.

An S-57 set is not signed. So that it cannot stand in for a signed cell, an S-57 cell that is named
as an S-101 one (`101` first), by its file or inside it, is refused as another product.

## Through `engine-api`

A client can install the certificate from a file it names, and read the installed one: the name it
was issued to, its last day, and whether that day is past. Installing copies the file to `IHO.PEM`,
and replaces the one there only with a certificate that can check S-100 signatures, one with a
P-384 key. It is not the S-63 certificate (`IHO.CRT`, SPEC-0218).

Each stored cell says whether who signed its data was established: `Verified`, `Unverified`, or
`NotSigned` for an S-57 cell that is not protected, which carries no signature. A cell is `Verified`
only if every file it was built from was: an update applied to an unverified cell leaves it
unverified, and is reported as `Unverified`. Installing the certificate does not change stored
cells; adding the set again does, and a cell that becomes `Verified` keeps none of the support files
it kept before. The text and picture files of an S-63 set carry no signature and do not count.

## Acceptance criteria

1. **Given** an installed certificate and a set signed under it, directly or through a domain
   coordinator, **then** its cells, updates and support files are added with no warning.
2. **Given** an installed certificate, **then** a file that is unsigned, changed, signed by another
   algorithm, by a certificate that is not under the installed one, or by one that is under a
   certificate that is not marked as an authority, is refused as above.
3. **Given** an installed certificate, **then** a set whose catalogue is changed or has no
   `CATALOG.SIGN` is refused.
4. **Given** no installed certificate, **then** a set is added with `Unverified`, signed or not, and a
   file that does not match its signature is still refused.
5. **Given** an installed certificate and a certificate past its date, **then** what it signed is added with
   `CertificateExpired`.
6. **Given** an installed file that is not a certificate, **then** an S-100 set is refused.
7. **Given** any bytes as a certificate, a signature or a `CATALOG.SIGN`, **then** there is no panic.
8. **Given** an S-57 cell named as an S-101 one, **then** it is refused and the stored cell is as it
   was.
9. **Given** a file that is a certificate, **when** a client installs it, **then** it is the
   installed one and reading it gives the name it was issued to, its last day and whether that is
   past. With none installed, reading says so.
10. **Given** a file that is not a certificate or cannot be read, **then** installing it is refused
    and the installed one is as it was.
11. **Given** stored cells, **then** each says `Verified`, `Unverified` or `NotSigned`, as above.
12. **Given** a cell added without the certificate, **when** a signed update is applied to it after
    the certificate is installed, **then** it stays `Unverified` and is reported so.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **Without the certificate, sets are still taken.** Alternative: refuse every S-100 set until it is
   installed. The IHO test sets are signed with an older algorithm and would be refused, and a new
   user could load nothing. Recommended while the project is pre-alpha; if wrong, a forged chart is
   added with only the `Unverified` warning.
2. **An expired certificate warns.** Alternative: refuse. The certificates of both trial sets expired
   during 2026, and a boat that has been away cannot fetch new charts; losing the chart is the worse
   danger. If wrong, a chart signed with a withdrawn key is taken.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 3, 5, 6 | `chart-compiler::compile::tests::signatures` | unit, on sets signed in the test |
| 8 | `chart-compiler::compile::tests::signatures` | unit |
| 4 | `chart-compiler::compile::tests::signatures`; `chart-compiler::s100::signature::tests` | unit |
| 7 | `chart-compiler::s100::signature::tests`; fuzz `s100_signature` | unit, fuzz |
| 9, 10 | `chart-compiler::compile::tests::signatures`; `engine` `chart_library` | unit, integration |
| 11, 12 | `chart-compiler::compile::tests::signatures`; `database` chart tests | unit |

## Out of scope

- Revoked certificates: #919.
- Encrypted datasets: #714.
