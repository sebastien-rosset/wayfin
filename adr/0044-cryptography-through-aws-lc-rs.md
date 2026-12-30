# ADR-0044: Cryptography is done by `aws-lc-rs`, certificates read with `x509-cert`

- **Date:** 2026-12-29
- **Decider:** product owner
- **Amends:** ADR-0038 (the provider that rustls is given)

## Context

S-100 Part 15 signs every file of an exchange set with ECDSA over NIST P-384 and SHA-384. The
signing certificate is an X.509 certificate that the Scheme Administrator (the IHO), or a domain
coordinator under it, has signed. The chart compiler has to verify both (#883). Downloads already
use a cryptography library under TLS (ADR-0038). This is input from outside that decides what is
trusted, so the mathematics should not be written here, and the choice should hold for years: one
library, maintained, with a way to the algorithms that may follow.

## Options

1. **`aws-lc-rs`**, the Rust interface to AWS-LC, and the provider rustls takes by default. Released
   often, maintained by AWS, has ML-DSA (post-quantum signatures). It builds C and assembly, which
   needs a C compiler and takes longer than `ring`'s. Its platform list has Linux on aarch64 and
   armv7, macOS, iOS, Android and Windows as tested. Its licences pass `deny.toml`.
2. **`ring`**, in the tree for TLS today. Smaller to build. Its last release was 0.17.14 in March
   2025, after its author stepped back and others took over security maintenance; no new algorithms,
   and `rustls` marks its `ring` provider as deprecated.
3. **`p384` and `ecdsa`** (RustCrypto): pure Rust, still before 1.0, and `p384` says of itself that
   it has never been independently audited. TLS would still need another library.
4. **OpenSSL**: a C library to find or build for every target.

Certificates are read by **`x509-cert`** (RustCrypto, pure Rust, MIT or Apache-2.0), which only
parses. `rustls-webpki` verifies TLS certificate paths and asks for what S-100 certificates need not
carry.

## Decision

Option 1 and `x509-cert`. `chart-compiler` depends on both, and `engine` gives rustls the
`aws-lc-rs` provider instead of the `ring` one. No crate of the project depends on `ring`. Core
crates depend on neither library.

## Consequences

- `tools/allowed-deps.txt` lists `aws-lc-rs` and `x509-cert`.
- The engine's move to the new provider is a change of its own; until then `ring` stays for TLS.
- Building the engine or the compiler for a new target needs a C compiler for it.
- What the compiler reads of a certificate gets a fuzz target.
- The IHO's root certificate is not shipped with the program; the user installs it.

## Revisit when

S-100 moves to another algorithm, a target cannot build `aws-lc-rs`, or it stops being maintained.
