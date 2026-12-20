# engine

Assembles services behind `engine-api` and provides the headless engine binary.

- No business logic here; it belongs in the service crates.
- Heads may depend on this crate only to start an in-process engine.
