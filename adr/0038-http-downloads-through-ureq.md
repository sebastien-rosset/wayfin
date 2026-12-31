# ADR-0038: Downloads use `ureq` with rustls, from `engine` only

- **Date:** 2026-12-26
- **Decider:** product owner
- **Amended by:** ADR-0044 (rustls is given `aws-lc-rs`, not `ring`); ADR-0051 (the
  crew's configuration may ask for downloads)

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

Certificates:

- **The system's roots, read by `rustls-native-certs`** (MIT, Apache-2.0 or ISC).
- **The system's verifier, `rustls-platform-verifier`.** Better on phones, but it brings `webpki-root-certs`
  (licence CDLA-Permissive-2.0), which `deny.toml` does not allow.
- **A copy of Mozilla's roots, `webpki-roots`.** The same licence, and the roots only change with a new build.

## Decision

Option 1, with the system's roots.

- `ureq` with default features off and `rustls-no-provider`, `rustls` to give it the `ring` provider (its
  other provider brings a licence that `deny.toml` does not allow), and `rustls-native-certs` are added to
  `tools/allowed-deps.txt` with the code that uses them. Only `engine` may use them.
- A download happens only on a request through `engine-api`, or as the crew's configuration asks
  (ADR-0051). Every download has a size limit and a time
  limit, is checked whole before it replaces anything, and follows redirects to HTTPS only.

## Consequences

- TLS and its C code are built for every target that has `engine`.
- A system with no root certificates that can be read, iOS among them, cannot download; copying the file by
  hand still works.
- `rustls` marks its `ring` provider as deprecated, for having no post-quantum key exchange. What is
  downloaded is public.
- A download blocks its thread, never the input pipeline.

## Revisit when

Downloads need resuming or many at once (charts, weather), a target cannot build `ring` or read its roots, or `rustls` removes the `ring` provider.
