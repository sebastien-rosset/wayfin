# route

Route check, look-ahead, coastal and weather routing (ADR-0009).

- A route is shown as valid only after the vector route check passes at the user's settings.
- Never route outside chart coverage or through overscaled data.
- CPU implementations are the reference; any GPU path must match them in tests.
- Routing results are deterministic for the same inputs.
