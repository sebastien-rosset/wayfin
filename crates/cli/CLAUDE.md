# cli

The command-line tool: arguments, printing and words. A client of the engine like any other.

- Uses `engine` only to start one; everything it reads goes through `engine-api`.
- Other crates only in tests (`tools/check-deps.py`). Nothing depends on this crate.
