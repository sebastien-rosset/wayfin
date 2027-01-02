//! The world map as drawing data.

use engine_api::{
    ChartPicture, Palette, PictureShape, PlaceName, Position, TextAcross, TextDown, TextFace,
    WorldMap,
};

use crate::Camera;
use crate::camera::world;

/// The size of a name, in points.
const NAME: f64 = 13.0;

struct Colours {
    water: [u8; 3],
    land: [u8; 3],
    name: [u8; 3],
}

fn colours(palette: Palette) -> Colours {
    match palette {
        Palette::Day => Colours {
            water: [170, 211, 223],
            land: [242, 239, 233],
            name: [40, 40, 40],
        },
        Palette::Dusk => Colours {
            water: [56, 82, 96],
            land: [112, 108, 98],
            name: [230, 226, 214],
        },
        Palette::Night => Colours {
            water: [6, 10, 16],
            land: [30, 26, 20],
            name: [120, 90, 60],
        },
    }
}

/// The rings that meet the screen, on each turn of the world that shows them. No ring of the
/// world map crosses 180°, which its tiles cut.
pub(crate) fn placed(rings: &[Vec<Position>], camera: &Camera) -> Vec<Vec<(f64, f64)>> {
    let (width, height) = camera.screen_size();
    let mut found = Vec::new();
    for ring in rings {
        let ring: Vec<_> = ring.iter().map(|&position| world(position)).collect();
        let mut low = (f64::INFINITY, f64::INFINITY);
        let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &(x, y) in &ring {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        for turns in [-1.0, 0.0, 1.0] {
            // The box around the ring's box as the screen sees it, which may be turned.
            let corners = [low, (high.0, low.1), high, (low.0, high.1)]
                .map(|corner| camera.on_screen(corner, turns));
            let (mut left, mut top) = (f64::INFINITY, f64::INFINITY);
            let (mut right, mut bottom) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for (x, y) in corners {
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x), bottom.max(y));
            }
            if right >= 0.0 && left <= f64::from(width) && bottom >= 0.0 && top <= f64::from(height)
            {
                found.push(ring.iter().map(|&at| camera.on_screen(at, turns)).collect());
            }
        }
    }
    found
}

/// The names that have room, in the order given: the important first.
fn names(places: &[PlaceName], camera: &Camera, colour: [u8; 3], scale: f64) -> Vec<PictureShape> {
    let (width, height) = camera.screen_size();
    let size = NAME * scale;
    // Left, top, right and bottom of what is written. The width is an estimate: the renderer
    // has the font, this crate does not.
    let mut taken: Vec<[f64; 4]> = Vec::new();
    let mut shapes = Vec::new();
    for place in places {
        let at = camera.screen(place.position);
        #[allow(clippy::cast_precision_loss)]
        let half = place.name.chars().count() as f64 * size * 0.3;
        let space = [
            at.0 - half,
            at.1 - size * 0.6,
            at.0 + half,
            at.1 + size * 0.6,
        ];
        let seen = space[2] >= 0.0
            && space[0] <= f64::from(width)
            && space[3] >= 0.0
            && space[1] <= f64::from(height);
        let free = taken.iter().all(|other| {
            space[2] <= other[0]
                || space[0] >= other[2]
                || space[3] <= other[1]
                || space[1] >= other[3]
        });
        if seen && free {
            taken.push(space);
            shapes.push(PictureShape::Text {
                at,
                text: place.name.clone(),
                size,
                colour,
                across: TextAcross::Centre,
                down: TextDown::Centre,
                face: TextFace::Regular,
                turn: 0.0,
            });
        }
    }
    shapes
}

/// The map as a camera sees it. `scale` is the screen's pixels for each point of text.
#[must_use]
pub fn world_picture(
    map: &WorldMap,
    camera: &Camera,
    palette: Palette,
    scale: f64,
) -> ChartPicture {
    let colours = colours(palette);
    let mut shapes = Vec::new();
    // Lakes are the water's colour, over the land.
    for (rings, colour) in [(&map.land, colours.land), (&map.lakes, colours.water)] {
        let rings = placed(rings, camera);
        if !rings.is_empty() {
            shapes.push(PictureShape::Fill {
                rings,
                colour,
                cover: 1.0,
                soft: false,
            });
        }
    }
    shapes.extend(names(&map.names, camera, colours.name, scale));
    let (width, height) = camera.screen_size();
    ChartPicture {
        background: colours.water,
        shapes,
        width,
        height,
        ..ChartPicture::default()
    }
}

#[cfg(test)]
mod tests;
