#!/usr/bin/env python3
"""Generates the PGN catalogue of `ingest::n2k::pgn` from the vendored canboat database (SPEC-0026).

    python3 tools/gen_pgn_tables.py            # write crates/ingest/src/n2k/pgn/catalogue.rs
    python3 tools/gen_pgn_tables.py --check    # fail if that file is not what would be written
"""

import sys


def main(argv: list) -> int:
    raise SystemExit("not implemented")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
