---
name: new-adr
description: Draft a new architecture decision record when a change needs a dependency, interface, architecture or charter decision, or supersedes another record.
---

# New decision record

1. Find the next number in `adr/` and copy `adr/0000-template.md` to `adr/NNNN-short-title.md`.
2. Fill in context, at least two real options with trade-offs, the decision stated so it can be
   checked, consequences (what CI or hooks will enforce), and when to revisit.
3. An ADR has no status field; its pull request is the approval. Open the pull request ready when
   you consider the record complete (a draft only if more commits are coming), and let the
   maintainer request changes.
   Use an `Open:` line only for a decision that waits on a fact or an experiment.
4. If it supersedes or amends another record, say so in the new record and add `Superseded by` to
   the old one in the same pull request. An ADR that the work has outdated is updated in a pull
   request of its own, not inside an implementation pull request.
5. Add a row to `adr/README.md`.
6. If it adds a dependency, add it to `tools/allowed-deps.txt` in the same change and check its
   licence against `deny.toml`.
