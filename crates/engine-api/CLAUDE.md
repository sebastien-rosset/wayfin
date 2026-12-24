# engine-api

Public contract for heads, plugins and remote clients.

- Depends on no other workspace crate but `geodesy` and `config`. Keep it small.
- Records and how they are read; no logic of the store.
- Every public item is documented. No compatibility is kept before pre-release (ADR-0030): change the
  API and its users together, and leave `API_VERSION` as it is.
- Types are serialisable and transport-neutral (in-process or over the network).
