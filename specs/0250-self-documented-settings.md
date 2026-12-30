# SPEC-0250: Every setting documents itself

- **Charter job:** Plan
- **Owner:** maintainer
- **Decision records:** ADR-0003, ADR-0014, ADR-0021, ADR-0029
- **Issues:** #1039. Relates to #275 (reading and changing values).

Not implemented: #1039

## User story

As a skipper, or someone writing a client, I want to ask the engine what each setting means, what it
affects and what it may be, so that what I read always matches the version that I run.

## What this is

Routing profiles will have well over a hundred settings. A manual written beside the code falls
behind it. So the documentation of a setting is part of its declaration (ADR-0029), in the crate
that reads it. Everything else that describes a setting is generated from that declaration.

It covers **everything declared through `config`**, not only routing profiles: the settings of the
registry (`vessel.mmsi` and the others) and each kind of document (routing profile, connection,
action, anchor, limit, recording).

Today each declaration has a name and a one-line description, and a document field also has a type,
limits and sometimes a default. The committed JSON Schemas hold those. Missing from them are: a
longer explanation, which way is safer, and Standard's night, minimum and close-quarters values. No
client of `engine-api` and no command can read any of it.

## What an entry holds

| Part | What it is | Required |
| --- | --- | --- |
| kind | `settings`, or the kind of document, such as `routing-profile` | yes |
| name | the key, or the field with its table: `land`, `night.land`, `minimum.land` | yes |
| topic | a heading to list it under, such as `clearances` or `traffic` | yes |
| summary | one line of at most 100 characters | yes |
| details | what it changes in a result, when it applies, and what a larger or smaller value does | yes |
| type | yes or no, whole number, number, text, one of some words, list | yes |
| unit and limits | SI, for numbers; the words, for a choice | where the type has them |
| default | what applies when nothing states it, including what Standard says for a table | or words that say what its absence means |
| safer | larger or smaller (ADR-0017) | for a safety setting |
| when a change applies | at once or after a restart | for a setting of the registry |
| related | names of entries of the same kind that act with it | no |

A rule between two settings, such as a minimum being at most its wanted value, is said in the
details of both.

## The reference

- `engine-api` gives the reference: the kinds, and the entries of a kind in the order of their topics
  and then of declaration. It is the same for every data directory and needs none. It is read
  (ADR-0003).
- The command line has `describe`:

  | Command | Prints |
  | --- | --- |
  | `describe` | the kinds |
  | `describe KIND` | each entry's name and summary, under its topic |
  | `describe KIND NAME` | the whole entry |
  | `describe find WORD` | the kind, name and summary of each entry whose name, summary or details hold the word, upper and lower case alike |

  An unknown kind or name is an error that says so.
- `docs/reference/<kind>.md` is generated from the same entries and committed, and a test fails when
  it differs. A pull request that changes what a setting says therefore shows the change as text.
- The JSON Schemas keep their `description`, which is the summary, and take the other parts that
  they can hold as `x-` members.

## Keeping it true

The type, unit, limits, default and safer direction are the values that the engine itself uses, so
they cannot differ from what it does. A new setting does not build without a topic, a summary and
details.

The words can still go stale when someone changes what the code does with a setting and leaves the
declaration alone. No test can tell that. The implementation adds to the definition of done in
`CONTRIBUTING.md`: a change in what a setting does changes its details.

## Acceptance criteria

1. **Given** any declared setting or document field, **then** the reference has exactly one entry for
   it, with every part that the table above requires.
2. **Given** an entry with an empty topic, summary or details, a summary of more than 100 characters
   or of more than one line, or a related name that is not an entry of its kind, **then** a test of
   the declarations fails and names the entry.
3. **Given** an entry, **then** its type, unit, limits, default and safer direction are those that
   reading a document or a setting uses: a value at a limit is taken, one beyond it is refused, and a
   document that states nothing has the default.
4. **Given** the routing profile, **then** the entries of `night`, `minimum` and `close_quarters`
   give the value that Standard has there, and say so where Standard has none.
5. **Given** a client of `engine-api` with no data directory, **then** it reads the kinds and the
   entries of each.
6. **Given** each form of `describe`, **then** it prints what the table says; **given** an unknown
   kind or name, **then** it fails and says which.
7. **Given** the declarations, **then** the committed files of `docs/reference/` and the committed
   schemas are what they generate.
8. **Given** a number that a routing profile or a route check takes, **then** its unit, its limits and
   Standard's value in each set of margins are declared once, and the document, its schema, the
   shipped profile and the check read that declaration.

## Design

No UI. A screen can later show the same entries. No new dependency. The entry type is in the
`config` crate, beside `Definition` and `Field`, and `engine-api` passes it on. The collection of all
kinds is in `engine`, which already sees every declaration.

The declaring of a routing profile's settings, today partly in one macro and partly in separate
constants, becomes one form for all of them, so that no setting can skip a part.

## Budgets

None of `goals/budgets.toml` changes.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The words live in the declaration, not in separate files.** Alternative: a Markdown file per
   setting, built into the program, with a test that every setting has one. Longer texts are nicer
   to edit there, but they are further from the code, and a change to the code is easier to make
   without seeing them. Cost if wrong: moving the texts, which no client sees.
2. **All declared settings and documents, not only routing profiles.** One mechanism costs about the
   same, and the others will grow too. Cost: details have to be written for every existing field
   when this is implemented.
3. **Details are required for every entry.** Alternative: optional, which leaves most of them empty.
   Cost: each new setting takes a few sentences more.
4. **English only.** Translating changes what an entry holds; it can be added when a screen needs
   another language.
5. **The generated reference is committed.** It repeats the schemas in part. The gain is that review
   sees the text that changed. Cost: it must be regenerated when a text changes.
6. **100 characters for a summary**, so that a listing fits a line of a wide terminal. It is a
   constant.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `config::reference::tests`, and a test over every declaration in `engine` | unit |
| 4 | `route::profile::tests` | unit |
| 5 | `crates/engine/tests/reference.rs` | integration |
| 6 | `crates/engine/tests/binary.rs` | integration |
| 7 | `engine::config::tests` | unit |
| 8 | `route::profile::tests`, `route::check::tests` | unit |

## Out of scope

Reading and changing the values in force: #275. What a request states for one calculation, such as
the departure time and the boat's dimensions, is documented on the `engine-api` types. Settings of
plugins: there is no plugin host yet.
