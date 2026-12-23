# Product charter

**Status:** Signed off by the product owner on 2026-12-20.
**Changes:** only through an accepted decision record (see `adr/`). This file is protected by a
Claude Code hook and by CODEOWNERS.

## What we are building

A marine navigation engine and chartplotter that sailors trust at sea and enjoy using: fast,
beautiful, offline, and honest about what it knows.

## Who it is for

1. **Cruising and offshore sailors** navigating their own boats, from coastal hops to ocean
   passages. They come first in every trade-off.
2. **Racing navigators**, served through progressive disclosure, never at the cost of (1).

## The five jobs

Every feature and every pull request serves at least one of these. Work that serves none is out.

| Job | Means |
| --- | --- |
| **Plan** | Build and check a route, with weather, tides and timing, coastal or offshore. |
| **Navigate** | Follow the plan safely: position, hazards, AIS, alarms, autopilot. |
| **Anchor** | Anchor watch and conditions while stopped. |
| **Review** | Tracks, logbook, replay, learning from past passages. |
| **Monitor** | Instruments and boat systems through dashboards. |

## Principles

1. **Map-first.** The chart is the app; controls appear when the task needs them.
2. **Offline-first.** Every navigation feature works with no network.
3. **Safety before features.** Nothing shown as valid unless checked; no stale value shown as live.
4. **The user decides what AI may do.** A model acts only through the engine's API, under the user's
   policy, which starts with read and propose. The engine's checks and safety floors apply to a model
   as to anyone.
5. **Native where it shapes the product, plugins at the edges.** (Plan: "Native or plugin".)
6. **Polished or hidden.** Unfinished UI stays behind a flag; the main build is always demo-ready.

## Quality bar

The budgets in `goals/budgets.toml` are part of this charter. In short:

- 60 fps pan, zoom and rotate at 1080p on a Raspberry Pi 5; map follows the finger within one frame.
- Cold start to live chart under 3 s on a Pi 5; under 500 MB with a full coastal ENC set.
- Passes IHO S-164 and S-64:100 test data for the portrayal in scope.
- Every screen designed in all its states before it is built; visual changes approved by design.

## Non-goals (first 12 months)

- IMO type approval as an ECDIS.
- Loading plugins written for other navigation software.
- CM93 charts and the long tail of legacy settings.
- Any feature that requires an account, a subscription or a network connection to navigate.

## Sign-off

- [x] Product owner: Sebastien Rosset, 2026-12-20
