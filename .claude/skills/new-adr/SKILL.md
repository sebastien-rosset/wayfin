---
name: new-adr
description: Draft a new architecture decision record when a change needs a dependency, interface, architecture or charter decision, or supersedes an accepted record.
---

# New decision record

1. Find the next number in `adr/` and copy `adr/0000-template.md` to `adr/NNNN-short-title.md`.
2. Fill in context, at least two real options with trade-offs, the decision stated so it can be
   checked, consequences (what CI or hooks will enforce), and when to revisit.
3. Set **Status: Proposed**. Never mark a record Accepted; only a maintainer does that.
4. If it supersedes an accepted record, say so in the new record. Do not edit the old one; a
   maintainer updates its status.
5. Add a row to `adr/README.md`.
6. If it adds a dependency, add it to `tools/allowed-deps.txt` in the same change and check its
   licence against `deny.toml`.
