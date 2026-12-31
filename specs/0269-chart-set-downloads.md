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

## Budgets

None set. The archive is read from disk one file at a time.

## Out of scope

- Reading which sets and cells are due from NOAA's product catalogue, other publishers, and removing
  cells that left a set.

Not implemented: #1155
