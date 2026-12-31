# anchor

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## anchor watch

### `latitude`

Of the anchor, north positive.

Where the anchor is, in degrees north of the equator. With longitude and radius it sets the circle the boat must stay in.

- Type: number, -90 to 90 deg
- Required
- Related: longitude, radius

### `longitude`

Of the anchor, east positive.

Where the anchor is, in degrees east of Greenwich.

- Type: number, -180 to 180 deg
- Required
- Related: latitude, radius

### `radius`

How far from the anchor the boat may be.

The anchor alarm sounds when the boat is further from the anchor than this. Larger allows more swing and is later to warn of dragging.

- Type: number, 10 to 500 m
- Required
- Safer: smaller
- Related: latitude, longitude

### `by`

Who set it.

The name of the person or program that set the watch. It is only shown.

- Type: text matching `^.{1,64}$`
- Not stated: shown as unknown
