# head

Native UI application (toolkit per ADR-0004).

- Talks to the engine only through `engine-api`.
- Build only designed screens and states; unfinished UI stays behind a feature flag.
- Night mode covers the whole UI. Touch targets follow the design tokens.
- Visual baselines are approved by the designer, never by Claude.
