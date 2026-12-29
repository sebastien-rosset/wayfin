# SPEC-0206: Say which limits stop a route, and stop at a time limit

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0018 (problem and result), ADR-0020 (time limit), ADR-0021 (profiles)

## User story

As a skipper, I want to know which of my limits stands in the way when there is no route, and to get
an answer within a time I chose, so that I can decide what to change and never wait without end.

## Acceptance criteria

Binding limits. SPEC-0003 criterion 10, case S11.

1. **Given** no way because the water is too shallow, **when** solved, **then** the answer names the
   depth the boat needs, a place where the way is closed and the depth charted there.
2. **Given** no way because of something overhead, **then** it names the air draft with its
   clearance, the structure or cable and what that charts.
3. **Given** no way because of a margin from land, a structure, a mark or a danger, **then** it names
   that margin, its value and the place.
4. **Given** no way because entry is prohibited or a lane runs against it, **then** it names the area.
5. **Given** any of these, **then** no route is returned and no limit is relaxed to find the names.
6. **Given** a place where what closes the way cannot be told, **then** the answer says so and names
   no limit.

Time limit. SPEC-0003 criterion 21, case S19.

7. **Given** a profile with a solve-time limit, **when** solved, **then** the answer comes within
   that limit and 10% more.
8. **Given** the limit reached after a checked route was found, **then** that route is returned and
   says that the search was cut short.
9. **Given** the limit reached before any checked route was found, **then** the answer says that no
   checked route was found in time; never that there is no route, and never an unchecked route.
10. **Given** a solve that ends before the limit, **then** the answer is the same as with no limit.
11. **Given** a client that stops a solve, **then** it ends within 1 s and returns nothing.

Not implemented: #805

## Design

Backend only; a client reads the names and the flag from the route answer.

- A limit is named from what the check finds where the search stopped (SPEC-0003 criterion 28):
  the kind of finding says which limit, and the feature says what is charted.
- The profile gains a solve-time limit in seconds: Standard 600, from 1 to 600.
  It is a backstop, not the time a route should take: it is long so that it does not get in the way
  while the router is being made faster, and the performance budgets still apply (maintainer,
  2026-12-29).
- The search looks at the clock as it goes. An index half built when the limit is reached is
  dropped. The clock is given to the router, so that tests set it.

## Budgets

`routing.coastal_route_s_max_pi5` is unchanged. Looking at the clock costs at most 1% of a solve.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `route::router::tests`, `crates/route/tests/reference.rs` | unit and reference cases |
| 7 to 11 | `route::router::tests` with a clock given by the test | unit |

## Out of scope

- The accuracy target and how near a cut-short route came to it (#803).
- Saying how far a limit would have to be relaxed for a way to exist (#805).
