# engine

Assembles services behind `engine-api` and runs them on its own thread. The command-line tool is `cli`.

- No business logic here; it belongs in the service crates.
- Heads and tools may depend on this crate only to start an in-process engine or to open the
  library of a data directory. Its modules are
  private: what a client needs goes into `engine-api`.
