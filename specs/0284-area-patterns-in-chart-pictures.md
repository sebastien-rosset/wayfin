# SPEC-0284: Area patterns in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0053
- **Issues:** closes #1192 with SPEC-0274 and SPEC-0289

## User story

As a navigator, I want the patterns of a chart in its picture, so that marsh, foul ground, fish
farms and unsafe water are told apart.

## What this is

The rules ask for a pattern with `AreaFillReference`. The catalogue describes each in `AreaFills`:
a symbol that repeats on a lattice of two vectors in millimetres, cut to the area. The drawing
data of a picture holds the rings, the shapes of the symbol and the places of its repeats.

## Acceptance criteria

1. **Given** an area with a pattern, **then** the symbol is repeated at the places of its lattice,
   inside the area and nowhere else.
2. **Given** two pictures or two pieces of an area, **then** the lattice is the same on the ground:
   it is anchored to the world, not to the picture or the area.
3. **Given** a pattern, **then** it lies over the colour fills of its priority and under its lines,
   symbols and text, and a hidden layer takes its patterns with it.
4. **Given** a pattern that the catalogue does not have or that cannot be read, **then** nothing is
   drawn for it and it is counted as left out.
5. **Given** a lattice too fine to be seen, or more than 100,000 repeats in a picture, **then**
   what is past that is counted as left out.
6. **Given** drawing data with a pattern, **then** `chart-render` draws its shapes at each place,
   only inside the rings, and what comes after is not cut by them.
7. **Given** any file, rings or places, **then** nothing panics.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Hatch, pixmap and coverage fills: the S-101 rules do not ask for them.
