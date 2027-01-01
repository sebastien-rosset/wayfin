# secrets

Where the engine keeps passwords and other secrets (ADR-0057, SPEC-0311). Only `engine` and `chart-compiler` may use it.

- A secret is never formatted, logged or put in an error's text.
- A secret that is in a store and cannot be read from it is an error. It never moves elsewhere by
  itself.
- The system's stores are tried by hand on a device; tests use stand-ins and must not write to a
  store of the computer that runs them.
