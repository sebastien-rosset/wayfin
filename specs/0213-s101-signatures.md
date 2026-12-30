# SPEC-0213: signatures of S-101 exchange sets

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0044
- **Issues:** #883 (tracker #715). Changes SPEC-0208.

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

## Out of scope

- Revoked certificates: #919.
- Installing the certificate through `engine-api`, and reading whether a stored cell was verified:
  #920.
- Encrypted datasets: #714.
