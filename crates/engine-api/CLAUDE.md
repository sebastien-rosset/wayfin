# engine-api

Public contract for heads, plugins and remote clients.

- Depends on no other workspace crate. Keep it small and stable.
- Every public item is documented. Breaking changes need an ADR and a version bump in `API_VERSION`.
- Types are serialisable and transport-neutral (in-process or over the network).
