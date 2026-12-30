# ADR-0045: S-63 is read with the `blowfish` and `dsa` crates

- **Date:** 2026-12-30
- **Decider:** product owner
- **Amends:** ADR-0044

## Context

IHO S-63 edition 1.2.1, the protection of the S-57 charts that resellers sell, encrypts cell files
and permits with Blowfish (ECB) and signs cell files with DSA over SHA-1, with keys of 512 and 160
bits (#823). `aws-lc-rs` (ADR-0044) offers neither Blowfish nor DSA. It does offer SHA-1, and CRC-32
and ZIP are already in the tree. The program only decrypts and verifies: it holds no private
signing key.

## Options

1. **`blowfish` and `dsa`** (RustCrypto): pure Rust, MIT or Apache-2.0, maintained. `dsa` takes keys
   as short as S-63's only through its `hazmat` feature. Both were tried on 2026-12-30 against IHO's
   S-63 test data: permits and cells decrypt and both signatures of a cell verify.
2. **OpenSSL:** has both, in its legacy set; a C library to find or build for every target, which
   ADR-0044 turned down.
3. **Calling AWS-LC's old C functions** through `aws-lc-sys`: needs `unsafe` in the chart compiler.
4. **Writing them here:** not for cryptography.

## Decision

Option 1. Only `chart-compiler` depends on `blowfish` and `dsa`. They are used for S-63 only: nothing
new is designed with them.

## Consequences

- `tools/allowed-deps.txt` lists `blowfish` and `dsa`.
- `dsa` brings further RustCrypto crates (`crypto-bigint`, `crypto-primes`, `signature`) into the
  compiler.
- The cryptography of S-63 is weak by today's standards. It is what the data is made with, and the
  program relies on it only as far as S-63 does.

## Revisit when

A library of ADR-0044 offers both, or S-63 is withdrawn.
