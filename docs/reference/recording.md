# recording

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## files

### `segment`

Seconds in one file.

A new file is started this often. Shorter makes more and smaller files.

- Type: whole number, 60 to 86400
- Default: 3600
- Related: limit

### `limit`

The most bytes its files take; the oldest goes first.

When the files of the recording use more than this, the oldest is deleted. Larger keeps a longer history.

- Type: whole number, 10000000 to 1000000000000
- Default: 1000000000
- Related: segment, compress

### `compress`

Whether closed files are gzip; yes when absent.

Compresses a file with gzip once it is closed, which fits more history under limit.

- Type: true or false
- Default: true
- Related: limit

## recording

### `name`

What the crew calls it.

Shown for the recording; it changes nothing that is kept.

- Type: text matching `^.{1,64}$`
- Not stated: the name of the file

### `enabled`

Whether it records.

A recording that is off writes nothing.

- Type: true or false
- Default: true

## what is kept

### `format`

candump for NMEA 2000, nmea0183 for sentences.

Whether the recording keeps NMEA 2000 frames or sentences.

- Type: one of candump, nmea0183
- Required

### `connections`

The connections it records; all when absent.

Limits the recording to what arrives on these connections.

- Type: at most 64 texts, each matching `^[A-Za-z0-9_-]{1,32}$`
- Not stated: all connections
