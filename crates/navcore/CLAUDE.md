# navcore

Live data store, navigation state, alert manager.

- Signal K paths, SI units; every value carries source, timestamp and quality (ADR-0013).
- Readers get immutable snapshots through `SnapshotCell` (ADR-0027); never block the render thread.
  No reader can delay the writer or another reader by more than a pointer copy, and no lock guard is
  visible outside the wrapper.
- Source failover raises a caution. Stale values are flagged, never shown as live.
- Alerts follow the alarm / warning / caution model with acknowledge and escalation. AI code
  acknowledges, silences or changes alerts only under the user's policy (ADR-0003).
