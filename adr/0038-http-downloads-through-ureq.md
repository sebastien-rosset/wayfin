# ADR-0038: Downloads use `ureq` with rustls, from `engine` only

- **Date:** 2026-12-26
- **Decider:** product owner

## Context

SPEC-0155 downloads a newer time zone file when a person asks. It is the project's first HTTPS client. A
newer magnetic model (#544), charts and weather will want one too. The boat's link may be slow, metered or
absent, and nothing downloads unasked.

## Options

1. **`ureq`** (MIT or Apache-2.0) with rustls and `ring`. Blocking, so it fits the engine's plain threads
   (ADR-0028) with no async runtime. No C library to find on the target; `ring` compiles some C and assembly.
2. **`reqwest`.** Brings `tokio` and `hyper`, far more than one file at a time needs.
3. **`native-tls`.** The system's TLS; on Linux it needs OpenSSL and its headers when building.
4. **Run `curl`.** No crate, but not on every platform.
5. **No download:** files are only copied by hand. It does not meet SPEC-0155.

Certificates: the system's trust store (`rustls-platform-verifier`), or a copy of Mozilla's roots
(`webpki-roots`, licence CDLA-Permissive-2.0, which `deny.toml` does not allow, and which only changes with a
new build).

## Decision

Option 1, with the system's trust store.

- `ureq`, default features off, with its rustls and platform verifier features, is added to
  `tools/allowed-deps.txt` with the code that uses it. Only `engine` may use it.
- A download happens only on a request through `engine-api`. Every download has a size limit and a time
  limit, is checked whole before it replaces anything, and follows redirects to HTTPS only.

## Consequences

- TLS and its C code are built for every target that has `engine`.
- A system with no root certificates cannot download; copying the file by hand still works.
- A download blocks its thread, never the input pipeline.

## Revisit when

Downloads need resuming or many at once (charts, weather), or a target cannot build `ring`.
