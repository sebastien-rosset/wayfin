# cli

The command-line tool: arguments, printing and words. A client of the engine like any other.

- Uses `engine` only to start one or to open its library; what it reads and changes goes through
  `engine-api`.
- Other crates only in tests (`tools/check-deps.py`). Nothing depends on this crate.
