# plugin-host

WebAssembly plugin host, run as a separate low-privilege process (ADR-0005, ADR-0010).

- Plugins get only the capabilities they declared and the user approved.
- Enforce fuel and memory limits. Keep Wasmtime on the pinned, patched line.
- Files in `wit/` are contracts; change them only with an ADR.
