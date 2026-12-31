# routing-profile

<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->

## cables

### `cable_margin`

The clearance kept under a cable that charts no safe clearance.

Lets a route pass under a cable that charts no safe clearance, keeping the mast this far below its charted height. Larger rejects more cables. Not stated, such a cable is in the way.

- Type: number, 0.1 to 50 m
- Not stated: such a cable is in the way

## clearances

### `under_keel`

The clearance under the keel.

Water this much deeper than the draft is needed; shallower water is in the way. Larger keeps to deeper water and may find no way. The minimum is what is never passed, and may not exceed the wanted value.

- Type: number, 0.1 to 50 m
- Default: 0.5
- Safer: larger

### `overhead`

The clearance above the mast.

Bridges and cables must clear the mast by this much. Larger rejects lower ones.

- Type: number, 0.1 to 50 m
- Default: 1
- Safer: larger

### `land`

The clearance from land and coastline.

A route keeps this far from land. Larger keeps further off and may close narrow passages. A wanted value may not be under its minimum, and at night the safer of the day's and the night's value applies.

- Type: number, 1 to 3704 m
- Default: 50
- Safer: larger

### `dangers`

The clearance from shoals, dangers and unsurveyed water.

A route keeps this far from shoals, rocks, wrecks and unsurveyed water. Larger keeps further off and may close narrow passages.

- Type: number, 1 to 3704 m
- Default: 50
- Safer: larger

### `lit_marks`

The clearance from marks with a light.

A route keeps this far from buoys and beacons that carry a light. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 20
- Safer: larger

### `unlit_marks`

The clearance from marks without a light.

A route keeps this far from buoys and beacons without a light, which are hard to see at night. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 30
- Safer: larger

### `structures`

The clearance from structures in the water.

A route keeps this far from piers, platforms and other structures in the water. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 20
- Safer: larger

### `zone_margin`

The margin of position of zones of confidence C, D and U.

Where the chart's zone of confidence is C, D or U, positions are taken to be this uncertain and the margin is added. Larger is more cautious and may close narrow passages or slow the search.

- Type: number, 50 to 500 m
- Default: 500
- Safer: larger

### `course_mark`

The least distance from a position of a race course that is rounded or passed between.

The closest a race course is passed to a mark that is rounded or passed between. Larger keeps further off.

- Type: number, 1 to 1852 m
- Default: 100
- Safer: larger

### `minimum.under_keel`

The clearance under the keel.

Water this much deeper than the draft is needed; shallower water is in the way. Larger keeps to deeper water and may find no way. The minimum is what is never passed, and may not exceed the wanted value.

- Type: number, 0.1 to 50 m
- Default: 0.3
- Safer: larger

### `minimum.land`

The clearance from land and coastline.

A route keeps this far from land. Larger keeps further off and may close narrow passages. A wanted value may not be under its minimum, and at night the safer of the day's and the night's value applies.

- Type: number, 1 to 3704 m
- Default: 25
- Safer: larger

### `minimum.dangers`

The clearance from shoals, dangers and unsurveyed water.

A route keeps this far from shoals, rocks, wrecks and unsurveyed water. Larger keeps further off and may close narrow passages.

- Type: number, 1 to 3704 m
- Default: 25
- Safer: larger

### `minimum.lit_marks`

The clearance from marks with a light.

A route keeps this far from buoys and beacons that carry a light. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 10
- Safer: larger

### `minimum.unlit_marks`

The clearance from marks without a light.

A route keeps this far from buoys and beacons without a light, which are hard to see at night. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 15
- Safer: larger

### `minimum.structures`

The clearance from structures in the water.

A route keeps this far from piers, platforms and other structures in the water. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 10
- Safer: larger

### `minimum.zone_margin`

The margin of position of zones of confidence C, D and U.

Where the chart's zone of confidence is C, D or U, positions are taken to be this uncertain and the margin is added. Larger is more cautious and may close narrow passages or slow the search.

- Type: number, 50 to 500 m
- Default: 50
- Safer: larger

### `close_quarters.under_keel`

The clearance under the keel.

Water this much deeper than the draft is needed; shallower water is in the way. Larger keeps to deeper water and may find no way. The minimum is what is never passed, and may not exceed the wanted value.

- Type: number, 0.1 to 50 m
- Default: 0.2
- Safer: larger

### `close_quarters.land`

The clearance from land and coastline.

A route keeps this far from land. Larger keeps further off and may close narrow passages. A wanted value may not be under its minimum, and at night the safer of the day's and the night's value applies.

- Type: number, 0 to 3704 m
- Default: 0.5
- Safer: larger

### `close_quarters.dangers`

The clearance from shoals, dangers and unsurveyed water.

A route keeps this far from shoals, rocks, wrecks and unsurveyed water. Larger keeps further off and may close narrow passages.

- Type: number, 0 to 3704 m
- Default: 0.5
- Safer: larger

### `close_quarters.lit_marks`

The clearance from marks with a light.

A route keeps this far from buoys and beacons that carry a light. Larger keeps further off.

- Type: number, 0 to 3704 m
- Default: 0.5
- Safer: larger

### `close_quarters.unlit_marks`

The clearance from marks without a light.

A route keeps this far from buoys and beacons without a light, which are hard to see at night. Larger keeps further off.

- Type: number, 0 to 3704 m
- Default: 0.5
- Safer: larger

### `close_quarters.structures`

The clearance from structures in the water.

A route keeps this far from piers, platforms and other structures in the water. Larger keeps further off.

- Type: number, 0 to 3704 m
- Default: 0.5
- Safer: larger

### `close_quarters.zone_margin`

The margin of position of zones of confidence C, D and U.

Where the chart's zone of confidence is C, D or U, positions are taken to be this uncertain and the margin is added. Larger is more cautious and may close narrow passages or slow the search.

- Type: number, 0 to 500 m
- Default: 0
- Safer: larger

### `close_quarters.length`

The longest way out of a berth or into one.

The margins of close_quarters apply for at most this far out of a berth or into one. Longer keeps the tight margins over more of the passage, so shorter is safer.

- Type: number, 50 to 5000 m
- Default: 2000

### `night.under_keel`

The clearance under the keel.

Water this much deeper than the draft is needed; shallower water is in the way. Larger keeps to deeper water and may find no way. The minimum is what is never passed, and may not exceed the wanted value.

- Type: number, 0.1 to 50 m
- Default: 0.5
- Safer: larger

### `night.overhead`

The clearance above the mast.

Bridges and cables must clear the mast by this much. Larger rejects lower ones.

- Type: number, 0.1 to 50 m
- Default: 1
- Safer: larger

### `night.land`

The clearance from land and coastline.

A route keeps this far from land. Larger keeps further off and may close narrow passages. A wanted value may not be under its minimum, and at night the safer of the day's and the night's value applies.

- Type: number, 1 to 3704 m
- Default: 50
- Safer: larger

### `night.dangers`

The clearance from shoals, dangers and unsurveyed water.

A route keeps this far from shoals, rocks, wrecks and unsurveyed water. Larger keeps further off and may close narrow passages.

- Type: number, 1 to 3704 m
- Default: 50
- Safer: larger

### `night.lit_marks`

The clearance from marks with a light.

A route keeps this far from buoys and beacons that carry a light. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 20
- Safer: larger

### `night.unlit_marks`

The clearance from marks without a light.

A route keeps this far from buoys and beacons without a light, which are hard to see at night. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 50
- Safer: larger

### `night.structures`

The clearance from structures in the water.

A route keeps this far from piers, platforms and other structures in the water. Larger keeps further off.

- Type: number, 1 to 3704 m
- Default: 20
- Safer: larger

### `night.zone_margin`

The margin of position of zones of confidence C, D and U.

Where the chart's zone of confidence is C, D or U, positions are taken to be this uncertain and the margin is added. Larger is more cautious and may close narrow passages or slow the search.

- Type: number, 50 to 500 m
- Default: 500
- Safer: larger

### `night.course_mark`

The least distance from a position of a race course that is rounded or passed between.

The closest a race course is passed to a mark that is rounded or passed between. Larger keeps further off.

- Type: number, 1 to 1852 m
- Default: 100
- Safer: larger

## night

### `night_begins`

When the night begins and ends: at sunset, or at the end of a twilight.

Decides when the settings of the night table and Standard's night values apply. A later twilight makes the night shorter.

- Type: one of sunset, civil, nautical, astronomical
- Default: sunset

## preferences

### `channel_preference`

How much longer a way may be to stay in a dredged channel.

Lets a route be longer by up to this part of its length to stay in a dredged channel. The part is of the length of the way: 1 allows twice as long. Larger follows channels further out of the way; 0 takes no account of them.

- Type: number, 0 to 1
- Default: 1

### `turbulence_detour`

How much longer a way may be to keep clear of charted rough water.

Lets a route be longer to keep clear of charted overfalls, tide rips, eddies and breakers. The part is of the length the way would run through them. Larger goes further round them; 0 says nothing of them.

- Type: number, 0 to 5
- Default: 1

### `avoid_ship_channels`

Keep out of fairways where there is water enough outside them.

On, a route stays out of fairways where the water outside is deep enough, to keep clear of ships.

- Type: true or false
- Default: false

## profile

### `name`

What the crew calls the profile.

Shown for the profile, and needed. It changes nothing in a route.

- Type: text matching `^.{1,64}$`
- Required

## search

### `solve_time_limit`

The longest a route may be searched for.

The search for a route stops after this long and reports no way. Larger gives long passages a chance to be solved.

- Type: number, 1 to 600 s
- Default: 600

## traffic

### `traffic_rules`

Heed traffic lanes, separation zones and lines. Off, routes and checks say nothing of them.

On, routes follow traffic lanes and keep out of separation zones, and checks note what breaks the rules.

- Type: true or false
- Default: true

### `avoid_schemes`

Keep clear of traffic schemes where there is a way round.

On, a route goes round traffic separation schemes where it can, at scheme_distance.

- Type: true or false
- Default: false

### `scheme_distance`

How far to keep from a traffic scheme that is avoided.

How far a route stays from a traffic scheme when avoid_schemes is on; without it, it does nothing.

- Type: number, 1 to 3704 m
- Default: 200

### `lane_angle`

How far off a traffic lane's direction, or off square to it, a course is not noted.

A course within this angle of a traffic lane's direction, or of square to it, is not noted. Smaller notes more courses. It applies when traffic_rules is on.

- Type: number, 0.08726646259971647 to 0.7853981633974483 rad
- Default: 0.5235987755982989
- Safer: smaller

### `night.lane_angle`

How far off a traffic lane's direction, or off square to it, a course is not noted.

A course within this angle of a traffic lane's direction, or of square to it, is not noted. Smaller notes more courses. It applies when traffic_rules is on.

- Type: number, 0.08726646259971647 to 0.7853981633974483 rad
- Default: 0.5235987755982989
- Safer: smaller
