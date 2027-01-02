# SPEC-0269: downloading NOAA chart sets

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051, ADR-0006
- **Issues:** #1155 (tracker #1148)

## User story

As a skipper, I want to say which chart set I sail in and have it fetched and kept current, also
over a connection that drops.

## What this is

One more kind of job (SPEC-0263), of the category *charts* (SPEC-0264): one of the exchange sets NOAA
publishes as a ZIP file — every cell, one state, or one Coast Guard district. The file is downloaded
into the data directory, continued from where it stopped, and given to the chart compiler
(SPEC-0198), which also takes a ZIP file where it took a folder. `cli`:
`job add [...] chart-set all|STATE|cgdN`.

A download continues only when the server says the file is the one that was begun (its entity tag).
One that was compiled is not fetched again while the server's file is unchanged.

The ZIP reader is the one of SPEC-0208, extended to many files; no dependency is added. It refuses
names that leave the folder, encrypted or ZIP64 archives, more than 100,000 files, a file over
64 MiB, and more than 4 GiB in all. NOAA's whole set is 790 MB, about 3 GB unpacked.

## Acceptance criteria

1. **Given** a ZIP of an exchange set, **then** the compiler compiles it as it does the folder, and
   leaves no unpacked files.
2. **Given** an archive that is refused above, or damaged, **then** nothing is compiled and it says
   why; no file is written outside the folder unpacked into. Any bytes do not panic the reader.
3. **Given** a download that stopped, **when** run again, **then** only the rest is asked for; **given**
   the server's file changed meanwhile, **then** it starts over.
4. **Given** the file was compiled and is unchanged, **then** a run downloads nothing and succeeds.
5. **Given** a chart set job, **then** it is kept, held as charts, and `cli` adds and lists it.
6. **Given** the server has no such set, **then** the job fails.
7. **Given** a downloaded file is no set that can be read, **then** it is not downloaded again while
   the server's is the same. **Given** it could not be unpacked here (a full disk), **then** it is
   kept and compiled another time, and what a killed compiler left unpacked is removed.
8. **Given** a fetched set was not compiled for a day, **then** the server is asked whether it is
   still its set.
9. **Given** several chart set jobs, **then** they run one at a time, and one waiting for the server
   can still be stopped. A wait the server asks for holds for files too.
10. **Given** a job stopped while the compiler unpacks a set and reports nothing, **then** the
    compiler is ended within seconds, before its first cell, and what it was unpacking is removed.

## Budgets

None set. The archive is read from disk one file at a time.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `chart-compiler/tests/report.rs::a_zip_of_a_set_compiles_as_the_folder_does` | integration |
| 2 | `chart-compiler/src/s100/archive/tests.rs::every_file_of_a_set_is_read` | integration |
| 2 | `chart-compiler/src/s100/archive/tests.rs::a_set_that_could_do_harm_is_refused` | integration |
| 3 | `engine/src/download/file/tests.rs::a_file_cut_off_is_continued_from_where_it_stopped` | integration |
| 3 | `engine/src/download/file/tests.rs::a_file_that_changed_meanwhile_starts_over` | integration |
| 4 | `engine/src/download/file/tests.rs::a_file_known_already_is_not_fetched` | integration |
| 5 | `engine/src/jobs/tests.rs::a_chart_set_job_is_kept_and_held_as_charts` | integration |
| 5 | `cli/tests/jobs.rs::a_chart_set_job_is_added_and_listed` | integration |
| 6 | `engine/src/jobs/tests.rs::a_set_the_server_does_not_have_fails` | integration |
| 3 | `engine/src/download/file/tests.rs::a_part_that_is_the_whole_file_is_not_fetched_again` | integration |
| 7 and 8 | `engine/src/jobs/tests.rs::an_old_or_refused_set_is_asked_about` | integration |
| 7 | `chart-compiler/tests/report.rs::what_was_left_unpacked_is_removed` | integration |
| 9 | `engine/src/jobs/tests.rs::one_chart_set_runs_at_a_time` | integration |
| 9 | `engine/src/download/file/tests.rs::a_wait_asked_of_a_file_is_kept` | integration |
| 9 | `engine/src/download/file/tests.rs::a_file_waiting_for_the_server_can_be_stopped` | integration |
| 10 | `engine/src/jobs/selection/tests.rs::a_compile_is_stopped_while_it_says_nothing` | integration |

## Out of scope

- Reading which sets and cells are due from NOAA's product catalogue, other publishers, and removing
  cells that left a set.
