# ADR-0013: Internal data model

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

Live data uses Signal K paths and SI units internally. Every value carries its source, timestamp
and quality. Each path may have several sources with a priority order and staleness timeout;
failover raises a caution. The engine is a Signal K client and serves v2 Course and Resources
endpoints. Conversion to display units happens only in heads.
