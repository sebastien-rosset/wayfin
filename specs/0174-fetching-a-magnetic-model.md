# SPEC-0174: Fetching a newer magnetic model

- **Charter job:** Plan, Navigate, Anchor
- **Owner:** maintainer
- **Decision records:** ADR-0003 (change operations), ADR-0038 (HTTP client)
- **Builds on:** SPEC-0148 (magnetic variation), SPEC-0155 (the time zone file's download), SPEC-0086
  (engine-api)

## User story

As a sailor whose app is older than the current magnetic model, I want to fetch the newer model with one
request, so that my variation is right without copying a file or installing a new version.

## Behaviour

**What is fetched.** One of two coefficient files: the standard model (`WMM.COF`, degree 12, about 4 KB) or,
when asked for, the high resolution one (`WMMHR.COF`, degree 133, about 540 KB).

**From where.** The project publishes both, unchanged from NOAA, as assets of a fixed release of the
repository (tag `magnetic-v1`, the number being that of the file format). The address is derived when the
program is built from the repository URL in `Cargo.toml`, as the time zone file's is. A workflow publishes
the files of `crates/geodesy/data/` when they change on `main`, so a new model is published by the pull request
that adds it.

**Only on request.** A **change** operation of `engine-api` (ADR-0003), and `magnetic update [high]` on the
command line. Nothing is fetched by itself.

**What is accepted.** The fetched bytes are read whole before anything is written. They are refused when they
do not read as a model (SPEC-0148 criterion 5), when the degree is not the one asked for, and when the model
is older than what it would replace: the file of that name in the data directory, or the built-in model. Older
means an earlier epoch, or the same epoch and an earlier release date, which the first line of the file gives.
Release dates are compared only between files of the same degree, as NOAA releases each on its own day, and
a file whose date cannot be read counts as neither older nor newer. A file in the data directory that cannot be read is replaced.

**Installing.** The file is written beside its place in the data directory and renamed over it. A request whose
model is the one already there, or is the built-in one with no file there, succeeds as up to date and writes
nothing. A failed request leaves the data directory and the model in force as they were.

**Keeping the years before.** Before an update writes over a readable file of an earlier epoch, it saves that
file beside it under its epoch, as `WMM-2025.COF` or `WMMHR-2025.COF`, so that those years keep their model
(SPEC-0148 criterion 16). A later release for the same epoch replaces the file and nothing is kept. A file
kept before is not written over by an earlier release of the same model.

**Taking effect.** An engine that is asked uses the new model at once: the published variation, the magnetic courses
and every later answer follow it. Which model answers a date is chosen as in SPEC-0148, so a standard model
fetched beside a high resolution one of the same epoch is saved and does not answer, and a model whose epoch has
not come does not answer yet. The result names the model saved and the one that answers today.

**Files from outside.** A running engine looks at the model files of the data directory about once a second. When
one is added, changed or removed, as by `magnetic update` on the command line or a copy by hand, it reads them
again and uses them as it would at a start, and reports what is wrong with a file that is not used. A copy
by hand that is read half written is reported as cut short, and its model is missing until the next look.

## Acceptance criteria

1. **Given** a published standard model newer than the one in force, **when** it is asked for, **then** it is
   saved as `WMM.COF` in the data directory and the result names it, and the model that answers today.
2. **Given** a request for the high resolution model, **then** it is saved as `WMMHR.COF`, and a `WMM.COF`
   there is unchanged.
3. **Given** a fetch that fails (no network, not found, over 1 MiB), **then** the request says why, and the
   data directory and the model in force are unchanged.
4. **Given** bytes that do not read as a model, a model of the other degree, or one older than what it would
   replace (by epoch, or by release date within an epoch and degree), **then** it is refused with the reason, and nothing
   changes.
5. **Given** the published model is the one in the data directory, or the built-in one with no file there,
   **then** the request succeeds as up to date and writes nothing.
6. **Given** a running engine with a fresh position, **when** a model with another variation there is
   installed, **then** the published `navigation.magneticVariation` and the answers of `engine-api` follow it
   without a restart.
7. **Given** a data directory with no engine running, **then** the same request installs the file, and the
   next start uses it.
8. **Given** an engine that is asked for no update, **then** it opens no connection for a model.
9. **Given** `magnetic status`, **then** the tool prints the model that answers today, the last year it holds
   for and any model file that is not used; **given** `magnetic update [high]`, **then** it prints what was
   done, and a failure is a failing exit.
10. **Given** a readable file of an earlier epoch than the fetched model, **then** it is kept under its epoch and
    answers its years, also after a restart; **given** one of the same epoch, nothing else is written.
11. **Given** a running engine, **when** another process adds, changes or removes a model file, **then** the
    published variation and the answers of `engine-api` follow it without a restart, and a file that is not used
    is reported.

## Design

No screen: #629 covers one. `engine` shares one holder of the models between the running engine and its
handle, as it does for the time zone file, and both downloads use the same fetch and save code.
`Magnetic::problem` returns an owned string, as the models can now change while a client holds them.

## Budgets

No entry of `goals/budgets.toml` changes. The program grows by the download's few functions.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5, 8 | `engine::magnetic::tests::update` with a local test server | integration |
| 4 | `geodesy::magnetic::tests` (release date) | unit |
| 6 | `engine::magnetic::tests::update`, a running engine | integration |
| 7 | `engine::magnetic::tests::update` | unit |
| 9 | `crates/cli` binary tests | integration |
| 10, 11 | `engine::magnetic::tests::update`, also with a running engine | integration |

## Out of scope

- A screen that offers the update: #629.
- Telling a client that a newer model is published: nothing is asked of the network unasked. A model past its
  years raises the caution of SPEC-0148.
- Fetching from NOAA itself: see decision 1.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **The project publishes the files, as it does the time zone file.** The alternative is to fetch NOAA's
   archive. Its address holds the month of release and the model's name
   (`.../2024-12/WMM2025COF.zip`), so an app cannot know the next one, and reading it needs a zip library.
   Recommendation: publish. Cost if wrong: a new model reaches boats only after the project adds it, and a fork
   publishes its own.
2. **HTTPS is the only proof of where a file came from**, as for the time zone file (SPEC-0155). A false model
   matters more: it turns the magnetic bearings sent to an autopilot (SPEC-0170). The alternative is to sign the
   files, with a key to guard and a dependency to add. Recommendation: no signature, as writing the release
   needs write access to the repository, which also controls the program. Cost if wrong: files must then be
   signed.
3. **The high resolution model is fetched only when asked for.** It is over 100 times the size and about 80
   times as long to evaluate (SPEC-0148 decision 5). The alternative is to fetch both at each update. Cost if
   wrong: one default.
4. **A fetched model is used at once.** The alternative is at the next start.
   Variation then changes under way by the difference of the two models, only when someone asked for it. Cost
   if wrong: a restart is needed again.
5. **Limits:** 1 MiB (twice the high resolution file, the limit for a file in the data directory), 20 s to
   connect and 300 s in all, as for the time zone file: enough for 540 KB at 2 KB/s. A later model of a higher
   degree needs a new reader and a higher limit.
6. **The replaced model of earlier years is kept as `WMM-<year>.COF` or `WMMHR-<year>.COF`.** The files stay:
   one of each kind for each five years, 4 KB or 540 KB. The alternative is to build each model into the
   program when the next one appears, which covers the standard model only, and not until the app is updated.
