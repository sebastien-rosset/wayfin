# SPEC-0302: The IHO test cells are drawn

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052
- **Issues:** part of #1268 (part of #712)

## User story

As a developer of the chart display, I want every IHO S-101 test cell drawn by the rules in CI, so
that a change that stops a feature from being portrayed is seen.

## Acceptance criteria

1. **Given** the IHO S-101 test exchange set, **then** every cell is compiled and drawn, and the
   features that the rules cannot portray are exactly those recorded with their reason.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- How the pictures look: comparing them with the S-164 display tests, whose expected pictures are
  not in the test data here: #1268.
