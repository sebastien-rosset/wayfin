# limit

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## alert

### `priority`

How urgent the alert is.

How urgent the raised alert is, which decides how it sounds and which rules take it.

- Type: one of alarm, warning, caution
- Default: alarm

### `delay`

Seconds past the limit before the alert.

The value must stay past the limit this long before the alert. Longer ignores brief excursions and warns later.

- Type: whole number, 0 to 600
- Default: 5

### `margin`

How far back inside the limit the value must come to end the alert.

The value must come back this far inside the limit before the alert ends. Larger stops an alert from ending and returning as the value wavers.

- Type: number, 0 to 1e15 SI
- Not stated: 0.3 m on a depth, 2 kn on a wind speed, 5 degrees on an angle (a quarter of the arc if less), 2 K on a temperature, 100 Pa on outside pressure, 5% of a fall or rise, else 5% of the limit

## bound

### `below`

Less than this is past the limit, in SI units.

An alert is raised when the value stays under this for delay seconds. Larger alerts sooner. A limit states one kind of bound.

- Type: number, -1e15 to 1e15 SI
- Not stated: no lower bound
- Related: above, margin, delay

### `above`

More than this is past the limit, in SI units.

An alert is raised when the value stays over this for delay seconds. Smaller alerts sooner. A limit states one kind of bound.

- Type: number, -1e15 to 1e15 SI
- Not stated: no upper bound
- Related: below, margin, delay

### `falls`

A fall of more than this within `over` is past the limit, in SI units.

An alert is raised when the value drops by more than this within over. Smaller alerts on smaller drops.

- Type: number, 0 to 1e15 SI
- Not stated: falls are not watched
- Related: over, rises

### `rises`

A rise of more than this within `over` is past the limit, in SI units.

An alert is raised when the value climbs by more than this within over. Smaller alerts on smaller climbs.

- Type: number, 0 to 1e15 SI
- Not stated: rises are not watched
- Related: over, falls

### `over`

The seconds that `falls` and `rises` look back.

How far back falls and rises compare with. Longer also catches slower changes.

- Type: whole number, 60 to 21600
- Not stated: there is nothing to look back over
- Related: falls, rises

### `from`

With `to`: an angle outside the arc clockwise from `from` to `to` is past the limit, in radians.

The start of the arc of allowed angles, which runs clockwise to to. An alert is raised when the angle is outside it.

- Type: number, -6.283185307179586 to 6.283185307179586 rad
- Not stated: no arc is watched
- Related: to

### `to`

Where the arc of `from` ends, in radians.

The end of the arc of allowed angles that starts at from.

- Type: number, -6.283185307179586 to 6.283185307179586 rad
- Not stated: no arc is watched
- Related: from

## value

### `path`

A number of the own vessel, such as environment.depth.belowKeel.

The number of the own vessel that the limit watches. It decides which of the defaults of margin applies.

- Type: text matching `^[a-zA-Z0-9.]+$`
- Required
- Related: below, above, falls, rises, from

### `magnitude`

Whether the absolute value is compared.

Compares the value without its sign, so that one limit covers both sides, as for a rate of turn or a cross-track error.

- Type: true or false
- Default: false
