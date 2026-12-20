# envstore

Environment store and timeline engine (ADR-0007).

- Alarms use *now*; display uses *view time*. Never mix them.
- Wind and currents interpolate as vectors (u, v).
- Every sample returns units and a quality flag (interpolated, beyond horizon, missing).
