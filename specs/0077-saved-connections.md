# SPEC-0077: Saved connections, changed while the engine runs

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0029, ADR-0013, ADR-0014, ADR-0023, ADR-0028

## User story

As a skipper, I want to describe each instrument connection once, have it back at every start, and add,
correct or remove one while the engine runs, so that a new gateway or a wrong baud rate never costs me the
data from everything else.

## Scope

The first documents of ADR-0029: connections (#211). It builds on the registry and the data directory of
SPEC-0076, and takes over the XDR assignments of SPEC-0075. It replaces the connection arguments
(`name=kind:address` of SPEC-0051, with the format of SPEC-0065 and `late=` of SPEC-0074) and the `xdr:`
argument, as ADR-0029 says. Those specs keep their behaviour; the pull request that implements this one
changes how they say a connection is given.

## A connection document

One file for each connection, `<data directory>/connections/<id>.toml`:

```toml
schema = 1
name = "Masthead wind"
kind = "udp"
host = "0.0.0.0"
port = 10110
priority = 10

[[transducer]]
type = "C"
name = "TEMP2"
path = "environment.inside.refrigerator.temperature"
```

The **id** is the file's name without `.toml`: 1 to 32 ASCII letters, digits, `-` or `_`. It is what sources
are called (`nmea0183:<id>:GPRMC`), so it does not change when the name does.

| Field | Values | When absent |
| --- | --- | --- |
| `name` | what the crew calls it, 1 to 64 characters | the id |
| `kind` | `tcp`, `udp`, `serial`, `log`, `listen` | refused |
| `enabled` | yes or no | yes |
| `priority` | 1 to 1000, lower is preferred | 100 |
| `format` | `nmea0183`, `ydraw`, `actisense`, `ikonvert` | `nmea0183` |
| `late` | 0 to 600 seconds (SPEC-0074) | 0 |
| `transducer` | up to 64 assignments of `type`, `name`, `path` (SPEC-0075) | none |

The other fields belong to a kind, and a field of another kind is refused:

| Kind | Fields |
| --- | --- |
| `tcp`, `udp` | `host`, `port` (1 to 65535), both required |
| `serial` | `path`, required; `speed`, above 0, detected when absent; a gateway format needs it |
| `log` | `file`, required |
| `listen` | `port` and `allow`, a list of addresses or ranges (SPEC-0030), both required |

## Rules

**Order of preference.** Connections are preferred by `priority`, then by id. A late connection comes after
every one that is not late, whatever its `priority` says (this replaces SPEC-0074's refusal).

**A wrong document.** A file that is not TOML, has an unknown key, a refused value or a missing field, or
takes a name that another has (the places of a server are `<id>-1` to `<id>-4`; the earlier id keeps it), is
reported and not applied. The other documents are. If the connection was running, it goes on as last applied.
A name that is taken is the exception: the connection with the later id is closed, also when it was running.
No input makes the engine panic (fuzz target).

**Reading while running.** The engine reads the directory once a second and applies a file when two readings a
second apart are the same, so a file half written by an editor is not taken. A new file adds a connection, a
changed one changes it, a removed one removes it. The first reading, at start, is applied at once. Hidden
files are not read. A directory that cannot be listed leaves every connection as it is. Nothing is written.

**What a change does.**

- `name` or `priority`: nothing is reconnected. The selected source follows the new order within 1 s, without
  waiting for the failback time, and so does the received course.
- `kind`, a field of a kind, `format`, `late`, `transducer` or `enabled`: that connection is stopped and
  started as it now is. No other connection is touched.
- A connection that is stopped, changed this way or removed gives no valid data at once: another source takes
  over, and with none the value is shown as not live. Its received course and what it said the own MMSI is are
  forgotten. AIS targets it heard stay and age as usual. Nothing read before the change is applied after it.

**At start.** The engine is started with `--data-dir PATH`, and `--set` as before; without `--data-dir` it
says how to use it and stops. Disabled connections are not opened. With no connection it runs and waits for
one. A connection that cannot be opened, a server's port in use included, is retried and the others work. The
engine exits after a log ends only when every enabled connection is a log that has ended.

**Limit.** Up to 64 documents, each up to 64 KiB. Those beyond, by id, and larger files are reported and not
applied.

## Acceptance criteria

1. **Given** a document of each kind and format, **then** it reads to its settings; each wrong value, missing
   or unknown field, field of another kind, bad id and name collision of the rules is reported with the file
   and the field, and the other documents are applied.
2. **Given** any bytes as a document, **then** nothing panics (property test and fuzz target).
3. **Given** the app's registry, **then** the committed `docs/connection.schema.json` is what it generates.
4. **Given** two connections with the same quantity, **then** the lower `priority` is selected, the lower id
   when equal, and a late one after a live one whatever their numbers.
5. **Given** a running engine, **when** a document is added, **then** within 3 s its data is in the store.
6. **Given** a file that is different at each reading, **then** it is not applied until two agree.
7. **Given** a changed `priority` or `name`, **then** no connection is reopened and the selected source
   follows the new order within 1 s.
8. **Given** a connection removed or disabled, **then** its values are not live at once, the next source is
   selected, its course and own MMSI are gone, and no line it had read is applied afterwards.
9. **Given** a changed address, speed, format, delay or assignment, **then** that connection is started anew
   and the others lose no line.
10. **Given** a running connection whose file becomes wrong, **then** it goes on as before and the problem is
    said once.
11. **Given** a TCP server that is removed and added again on the same port, **then** it listens again.
12. **Given** the binary with a data directory, **then** it opens the enabled connections, says each problem,
    runs with none, and exits after the logs end when logs are all it has; the old connection arguments are
    refused.
13. **Given** a stop, **then** every thread ends within 2 s, also during a change.

## Design

No UI. A core crate change in `config`: documents, a choice type and lists of tables, and the schema of a
document. `engine::inputs`, which opens the connections, declares their fields, reads the directory, compares
it with what runs, and starts and stops connections. `navcore::store` takes a new order of preference and
withdraws the sources of a connection while keeping their last readings. Applying a new set of connections is
one function, which #275 will call when a head asks for a change.

## Budgets

The store budgets of `goals/budgets.toml` apply unchanged. Reading 64 small files a second is not on the path
of a line.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **How does a change reach a running engine?** Now: the engine reads the files again, so editing, adding or
   deleting one is enough. Alternative: only a call of `engine-api` (#275), which no head makes yet, so
   nobody could change a connection until one does. Recommendation: the files now, and #275 adds the call and
   the writing over the same apply step. Cost: up to 2 s before a change is seen, and a small read each
   second. If wrong: the reading loop is removed.
2. **What happens to the values of a connection that is changed or removed?** Now: not live at once.
   Alternative: let them go stale by their timeouts, as for a pulled cable (SPEC-0051, Decision 3), which
   shows the old value for up to 60 s. The crew has just said that the connection is gone or was wrong
   (a wrong delay, a wrong transducer path), so showing its value as live is not safe. Cost if wrong: a gap of
   a second or two when a connection is only corrected.
3. **How is preference written?** Now: a `priority` number in each document. Alternative: one file that lists
   the ids in order, which cannot have ties but is a second file to keep in step with the documents. Cost if
   wrong: a field.
4. **May a late connection be preferred?** Now: no, it is ranked after the live ones. Alternative: refuse the
   document, as SPEC-0074 refuses the arguments, which would lose the feed over an ordering number.
   Recommendation: rank it last. Cost if wrong: one rule.
5. **One string or separate fields for the address?** Now: `host`, `port`, `path`, `speed`, `file`, `allow`.
   Alternative: the argument's `address = "/dev/ttyUSB0@4800"`. Separate fields are checked one by one, named
   in a problem, and can each be a box on a settings screen. Cost if wrong: the files are rewritten by hand,
   which pre-alpha allows.
6. **Versions of a document.** ADR-0029 says documents have versions. Now: only the file's `schema`; no
   history of earlier forms (#281). This does less than the ADR's wording. Alternative: keep each replaced
   file, which needs a rule for how many and a way to read them that nothing has yet. Cost if wrong: history
   from before #281 is not there.
7. **The numbers.** Read every 1 s: a change is seen within 2 s. 64 documents: more than a boat has
   (SPEC-0030 allows one server 16 peers), few enough that a directory of junk cannot start thousands of
   threads. 64 KiB: a document with 64 assignments is under 10 KiB. `priority` 100 leaves room above and
   below. Cost if wrong: numbers.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `config::document::tests`, `engine::inputs::documents::tests`, `crates/engine/fuzz/fuzz_targets/connection_file.rs` | unit, property, fuzz |
| 3 | `engine::config::tests` | unit |
| 4, 7, 8 | `engine::inputs::tests`, `navcore::store::tests` | unit, manual clock |
| 6, 10 | `engine::inputs::documents::tests` | unit, manual clock |
| 5, 9, 11, 13 | `crates/engine/tests/inputs.rs` | integration, loopback |
| 12 | `crates/engine/tests/binary.rs` | integration |

## Out of scope

- Changing and saving connections through `engine-api`, and writing the files: #275.
- The default data directory of each platform: #277.
- Earlier versions of a document: #281.
- Finding serial ports, UDP multicast, the sender's address, Android USB and Bluetooth: #210.
- Outputs and relaying on a connection: #150, #206.
- A settings screen.
