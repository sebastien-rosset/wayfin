# ADR-0033: XML is read and written with `quick-xml`

- **Date:** 2026-12-24
- **Decider:** product owner

## Context

ADR-0032 has the engine read and write GPX, and later IEC 61174 RTZ: both are XML. Imported files come
from other tools and may be large, broken or hostile, and a new dependency needs a record.

## Options

1. **`quick-xml`** (MIT, Rust). Reads a stream of events, so memory does not grow with the file, and
   writes too. It does not expand entities that a document declares. We write the tree walking.
2. **`roxmltree`** (MIT or Apache-2.0, Rust). A simpler tree to walk, read only, and the whole document
   is held in memory.
3. **Our own parser for the part of XML that GPX uses.** No dependency, and every tool writes XML its
   own way: namespaces, character references, CDATA and encodings are where it would go wrong.

## Decision

Option 1, with default features off. `quick-xml` is added to `tools/allowed-deps.txt`. A document type
definition in an input is refused.

## Consequences

- Every XML reader has a fuzz target (ADR-0023).

## Revisit when

A format needs schema validation or signatures, as S-100 exchange sets may.
