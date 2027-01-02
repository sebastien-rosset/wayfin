//! SPEC-0237, criteria 5 to 7 and 9.

use super::*;
use crate::kap::tests::{file_of, header_of};

/// A chart of `width` by `height` pixels, its left half of colour 1 and its right of colour 2.
fn halves(width: u32, height: u32, more: &str) -> Kap {
    let row: &[(u8, usize)] = &[(1, width as usize / 2), (2, width as usize / 2)];
    let rows: Vec<&[(u8, usize)]> = (0..height).map(|_| row).collect();
    kap::read(&file_of(&header_of(width, height, more), &rows)).unwrap()
}

/// The pixel of a chart of `halves` that the middle of a tile's pixel is at.
fn chart_pixel(chart: &Kap, zoom: u8, x: u32, y: u32, at: usize) -> (f64, f64) {
    let across = 256.0 * f64::from(1_u32 << zoom);
    let u = (f64::from(x) * 256.0 + (at % 256) as f64 + 0.5) / across;
    let v = (f64::from(y) * 256.0 + (at / 256) as f64 + 0.5) / across;
    place(chart).unwrap().to_pixel.at((u, v))
}

#[test]
fn a_position_is_at_its_pixel() {
    let kap = halves(500, 400, "");
    let placed = place(&kap).unwrap();
    // The longitude halfway is the pixel halfway.
    let (x, y) = placed.to_pixel.at(world(48.0, -123.0));
    assert!(
        (x - 250.0).abs() < 0.01 && (y - 200.0).abs() < 1.0,
        "{x} {y}"
    );
    let (x, y) = placed.to_pixel.at(world(48.1, -123.1));
    assert!(x.abs() < 0.01 && y.abs() < 0.01, "{x} {y}");
    let back = placed.to_world.at((500.0, 400.0));
    let (u, v) = world(47.9, -122.9);
    assert!((back.0 - u).abs() < 1e-9 && (back.1 - v).abs() < 1e-9);
}

#[test]
fn the_datum_shift_is_applied() {
    // 36 seconds is 0.01°: a WGS84 position is at the pixel of the chart position south and west.
    let kap = halves(500, 400, "DTM/36,36\r\n");
    let (x, y) = place(&kap).unwrap().to_pixel.at(world(48.11, -123.09));
    assert!(x.abs() < 0.01 && y.abs() < 0.01, "{x} {y}");
}

#[test]
fn a_second_order_fit_follows_a_curve() {
    let pairs: Vec<Pair> = (0..3)
        .flat_map(|i| (0..3).map(move |j| (f64::from(i), f64::from(j))))
        .map(|(a, b)| ((a, b), (1.0 + 2.0 * a * a + a * b, b * b - a)))
        .collect();
    let fit = Fit::of(&pairs, 6).unwrap();
    let (x, y) = fit.at((1.5, 0.5));
    assert!(
        (x - 6.25).abs() < 1e-9 && (y + 1.25).abs() < 1e-9,
        "{x} {y}"
    );
}

#[test]
fn points_on_one_line_place_nothing() {
    let line: Vec<_> = (0..6)
        .map(|i| ((f64::from(i), f64::from(i)), (0.0, 0.0)))
        .collect();
    assert!(Fit::of(&line, 3).is_none());
    assert!(Fit::of(&line[..2], 3).is_none());
    assert!(Fit::of(&[line[0]; 4], 3).is_none());
}

// SPEC-0237, criterion 14.
#[test]
fn a_chart_across_the_date_line_has_its_tiles_on_both_sides() {
    let mut kap = halves(500, 400, "");
    // The chart of `halves`, moved so that its middle, at 123° W, is on the meridian.
    for one in &mut kap.references {
        one.longitude -= 57.0;
        if one.longitude < -180.0 {
            one.longitude += 360.0;
        }
    }
    for (_, longitude) in &mut kap.outline {
        *longitude -= 57.0;
        if *longitude < -180.0 {
            *longitude += 360.0;
        }
    }
    let (chart, tiles) = pyramid(kap).unwrap();
    assert!(
        (chart.bounds.west - 179.9).abs() < 1e-6,
        "{:?}",
        chart.bounds
    );
    assert!(
        (chart.bounds.east + 179.9).abs() < 1e-6,
        "{:?}",
        chart.bounds
    );
    assert_eq!(chart.max_zoom, 12);
    let colour_at = |x: u32| {
        let found = tiles
            .iter()
            .filter(|(key, _)| key.0 == 12 && key.1 == x)
            .flat_map(|(_, tile)| decoded(tile).unwrap())
            .collect::<Vec<u8>>();
        found
            .as_chunks::<4>()
            .0
            .iter()
            .find(|pixel| pixel[3] == 255)
            .copied()
    };
    // The western half of the picture is at the eastern edge of the world, and the other way.
    assert_eq!(colour_at(4095), Some([10, 20, 30, 255]));
    assert_eq!(colour_at(0), Some([40, 50, 60, 255]));
    assert!(tiles.keys().all(|key| key.1 < 1 << key.0));
}

#[test]
fn each_finest_tile_pixel_is_the_chart_s() {
    let kap = halves(500, 400, "");
    let (chart, tiles) = pyramid(kap.clone()).unwrap();
    // 500 pixels over 0.2° are 0.0004° each; a tile pixel of zoom 12 is 0.00034°.
    assert_eq!(chart.max_zoom, 12);
    let (mut opaque, mut clear) = (0_u32, 0_u32);
    for (&(zoom, x, y), tile) in tiles.iter().filter(|(key, _)| key.0 == chart.max_zoom) {
        let rgba = decoded(tile).unwrap();
        for (at, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let (px, py) = chart_pixel(&kap, zoom, x, y, at);
            let inside = (0.0..500.0).contains(&px) && (0.0..400.0).contains(&py);
            if !inside {
                assert_eq!(pixel[3], 0);
                clear += 1;
            } else {
                let colour = if px < 250.0 {
                    [10, 20, 30]
                } else {
                    [40, 50, 60]
                };
                assert_eq!(pixel, &[colour[0], colour[1], colour[2], 255]);
                opaque += 1;
            }
        }
    }
    // The picture is about 582 by 695 tile pixels.
    assert!(opaque > 390_000 && clear > 0, "{opaque} {clear}");
    assert!((chart.bounds.north - 48.1).abs() < 1e-6 && (chart.bounds.south - 47.9).abs() < 1e-6);
    assert!((chart.bounds.west + 123.1).abs() < 1e-6 && (chart.bounds.east + 122.9).abs() < 1e-6);
}

#[test]
fn coarser_levels_go_up_to_one_tile_across() {
    let (chart, tiles) = pyramid(halves(500, 400, "")).unwrap();
    // 0.2° of longitude is within a tile of zoom 10 (0.35°), not of zoom 11 (0.18°); its height,
    // about 0.3° of the same measure, too.
    assert_eq!(chart.min_zoom, 10);
    for zoom in chart.min_zoom..=chart.max_zoom {
        let of_zoom: Vec<_> = tiles.keys().filter(|key| key.0 == zoom).collect();
        assert!(!of_zoom.is_empty(), "{zoom}");
        for &&(z, x, y) in &of_zoom {
            let covered = decoded(&tiles[&(z, x, y)]).unwrap();
            assert!(covered.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
            if z > chart.min_zoom {
                assert!(tiles.contains_key(&(z - 1, x / 2, y / 2)));
            }
        }
    }
    assert!(tiles.keys().all(|key| key.0 >= 10 && key.0 <= 12));
}

#[test]
fn a_coarser_pixel_is_the_mean_of_the_covered_ones() {
    let mut child = vec![0_u8; BYTES];
    // Two covered pixels of the first four, none of the next.
    child[0..4].copy_from_slice(&[10, 20, 30, 255]);
    child[4..8].copy_from_slice(&[30, 40, 50, 255]);
    let tiles = Tiles::from([((5, 3, 2), encoded(&child).unwrap())]);
    let parents = coarser(&tiles, 5).unwrap();
    assert_eq!(parents.keys().collect::<Vec<_>>(), [&(4, 1, 1)]);
    let parent = decoded(&parents[&(4, 1, 1)]).unwrap();
    // The child is the right and upper quarter.
    assert_eq!(&parent[128 * 4..128 * 4 + 4], [20, 30, 40, 255]);
    assert_eq!(parent[129 * 4 + 3], 0);
    assert_eq!(
        parent
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .count(),
        1
    );
}

#[test]
fn what_is_outside_the_outline_is_transparent() {
    let mut pixels = vec![1; 16];
    cut(
        &mut pixels,
        4,
        &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)],
    );
    #[rustfmt::skip]
    assert_eq!(pixels, [
        0, 0, 0, 0,
        0, 1, 1, 0,
        0, 1, 1, 0,
        0, 0, 0, 0,
    ]);
    // Fewer than three corners are no outline.
    let mut pixels = vec![1; 4];
    cut(&mut pixels, 2, &[(0.0, 0.0), (1.0, 1.0)]);
    assert_eq!(pixels, [1; 4]);
}

#[test]
fn a_chart_with_nothing_covered_is_refused() {
    let outline = "PLY/1,10,10\r\nPLY/2,11,10\r\nPLY/3,11,11\r\n";
    let failure = pyramid(halves(10, 10, outline)).unwrap_err();
    assert_eq!(
        failure,
        RasterFailure::Refused("nothing of it is covered".into())
    );
}

/// SPEC-0240, criterion 2: placing is interpolated only where that is near enough.
#[test]
fn positions_are_interpolated_where_straight_and_exact_where_not() {
    let calls = std::cell::Cell::new(0);
    let straight = |column: usize, row: usize| {
        calls.set(calls.get() + 1);
        (
            2.0 * column as f64 + 3.0 * row as f64,
            column as f64 - row as f64,
        )
    };
    let found = positions(straight);
    assert_eq!(calls.get(), 5);
    let curved = |column: usize, row: usize| ((column * column) as f64, (row * row) as f64);
    let exact = positions(curved);
    for n in 0..BLOCK * BLOCK {
        let (column, row) = (n % BLOCK, n / BLOCK);
        let wanted = straight(column, row);
        assert!((found[n].0 - wanted.0).abs() < 1e-9 && (found[n].1 - wanted.1).abs() < 1e-9);
        assert_eq!(exact[n], curved(column, row));
    }
}

/// A picture laid straight over a rectangle of the world.
struct Over {
    west: f64,
    north: f64,
    east: f64,
    south: f64,
}

impl Placement for Over {
    fn world(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.west + x / 10.0 * (self.east - self.west),
            self.north + y / 10.0 * (self.south - self.north),
        )
    }

    fn pixel(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (
            (u - self.west) / (self.east - self.west) * 10.0,
            (v - self.north) / (self.south - self.north) * 10.0,
        )
    }
}

fn laid(west: f64, north: f64, east: f64, south: f64) -> Result<RasterChart, RasterFailure> {
    let colour = |_: usize, _: usize| Some([1, 2, 3]);
    let picture = Picture {
        number: "1".into(),
        name: "a".into(),
        scale: Some(25_000),
        width: 10,
        height: 10,
        colour: &colour,
    };
    let over = Over {
        west,
        north,
        east,
        south,
    };
    tiled(&picture, &over).map(|(chart, _)| chart)
}

// SPEC-0237, criterion 14: only a chart across the meridian goes past the east edge, and by less
// than half the world.
#[test]
fn a_picture_off_the_world_is_refused() {
    let off = RasterFailure::Refused("its position is off the world".into());
    for (west, north, east, south) in [
        (-0.1, 0.4, 0.1, 0.5),
        (1.1, 0.4, 1.2, 0.5),
        (0.4, 0.4, 0.4, 0.5),
        (0.1, 0.4, 1.2, 0.5),
        (0.9, 0.4, 1.6, 0.5),
        (0.4, -0.1, 0.5, 0.1),
        (0.4, 0.4, 0.5, 0.4),
        (0.4, 0.9, 0.5, 1.1),
    ] {
        assert_eq!(
            laid(west, north, east, south),
            Err(off.clone()),
            "{west} {north} {east} {south}"
        );
    }
}

// SPEC-0237, criterion 14: an edge on the meridian is not past it.
#[test]
fn an_east_edge_on_the_meridian_stays_east() {
    let chart = laid(0.999, 0.4, 1.0, 0.401).unwrap();
    assert_eq!(chart.bounds.east, 180.0);
}

// SPEC-0237, criterion 14.
#[test]
fn only_the_western_half_of_the_world_is_counted_on() {
    assert_eq!(unwrapped((0.25, 0.1), true), (1.25, 0.1));
    assert_eq!(unwrapped((0.5, 0.1), true), (0.5, 0.1));
    assert_eq!(unwrapped((0.25, 0.1), false), (0.25, 0.1));
}

/// A chart of `halves` with its first reference points at these longitudes.
fn referenced(longitudes: &[f64]) -> Kap {
    let mut kap = halves(10, 10, "");
    kap.references.truncate(longitudes.len());
    for (one, &longitude) in kap.references.iter_mut().zip(longitudes) {
        one.longitude = longitude;
    }
    kap
}

// SPEC-0237, criterion 14: half the way round the world is the most that is read.
#[test]
fn points_half_the_world_apart_are_still_one_chart() {
    let apart = place(&referenced(&[-90.0, 90.0, 90.0])).unwrap();
    assert!(!apart.crosses);
    let across = place(&referenced(&[-180.0, -90.0, 90.0])).unwrap();
    assert!(across.crosses);
    let round = place(&referenced(&[-170.0, -10.0, 100.0]));
    assert!(matches!(round, Err(RasterFailure::Refused(why)) if why.contains("half the way")));
}
