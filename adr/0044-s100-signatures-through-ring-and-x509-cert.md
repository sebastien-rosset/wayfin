# ADR-0044: S-100 signatures are checked with `ring`, certificates read with `x509-cert`

- **Date:** 2026-12-29
- **Decider:** product owner

## Context

S-100 Part 15 signs every file of an exchange set with ECDSA over NIST P-384 and SHA-384. The
signing certificate is an X.509 certificate that the Scheme Administrator (the IHO), or a domain
coordinator under it, has signed. The chart compiler has to verify both (#883). This is input from
outside that decides whether a chart is taken, so neither the mathematics nor the reading of
certificates should be written here.

## Options

1. **`ring`** for the signatures and **`x509-cert`** (RustCrypto, pure Rust, MIT or Apache-2.0) for
   reading certificates. `ring` is already built into the engine for downloads (ADR-0038).
   `x509-cert` adds `der`, `spki` and `const-oid`.
2. **`p384` and `ecdsa`** (RustCrypto) with `x509-cert`: pure Rust throughout, but a second
   implementation of the curve beside `ring`, with more dependencies and no independent audit of the
   versions current today.
3. **`rustls-webpki`**, already in the tree: it verifies certificate paths for TLS and asks for
   what TLS certificates carry (extended key usage, names). S-100 certificates need carry neither.
4. **OpenSSL**: a C library to build for every target.

## Decision

Option 1. `chart-compiler` depends on `ring` and `x509-cert`, both with default features off where
they have them. Core crates do not depend on either.

## Consequences

- `tools/allowed-deps.txt` lists both.
- What the compiler reads of a certificate gets a fuzz target.
- The IHO's root certificate is not shipped with the program; the user installs it.

## Revisit when

S-100 moves to another algorithm, or `ring` stops being maintained.
