//! SPEC-0321, criteria 6 to 10: the IHO S-164 display tests, as far as a picture can be checked.
//! The test data is not committed: `mise run data:s164` fetches it. Without it these tests say so
//! and pass, unless `S164_REQUIRED` is set, as in `mise run test:rust`.

#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chart::portray::{Sheet, draw_cells};
use chart::query::Stored;
use engine_api::{
    Area, ChartLayer, ChartPicture, ChartPictureRequest, ChartValue, DisplayCategory, Distance,
    Palette, PictureShape, When,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogue() -> PathBuf {
    root().join("third-party-data/iho/s101-portrayal-catalogue-2.0.0")
}

/// The test data, when it has been fetched.
fn data() -> Option<PathBuf> {
    let data = root().join("target/test-data/s164");
    if data.is_dir() {
        return Some(data);
    }
    assert!(
        std::env::var_os("S164_REQUIRED").is_none(),
        "the S-164 test data is missing: run `mise run data:s164`"
    );
    eprintln!("skipped: the S-164 test data is missing (`mise run data:s164`)");
    None
}

/// One exchange set of the test data, compiled.
struct Set {
    directory: PathBuf,
    names: Vec<String>,
    refused: Vec<String>,
}

impl Set {
    fn compile(data: &Path, name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "s164-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let set = data.join(name).join("S100_ROOT");
        let report = chart_compiler::compile::compile(&set, &directory).unwrap();
        let charts = database::chart::Charts::open(&directory).unwrap();
        let (mut names, mut refused) = (Vec::new(), Vec::new());
        for cell in &report.cells {
            if charts.whole_cell(&cell.name).unwrap().is_some() {
                names.push(cell.name.clone());
            } else {
                refused.push(cell.name.clone());
            }
        }
        names.sort();
        Self {
            directory,
            names,
            refused,
        }
    }

    /// A picture of one cell, of the features that `keep` takes, with the settings of `ask`.
    fn picture_of(
        &self,
        cell: &str,
        keep: impl Fn(&str) -> bool,
        ask: impl FnOnce(&mut ChartPictureRequest),
    ) -> ChartPicture {
        let charts = database::chart::Charts::open(&self.directory).unwrap();
        let whole = charts.whole_cell(cell).unwrap().unwrap();
        let features: Vec<_> = whole
            .features
            .iter()
            .filter(|one| keep(&one.record.name))
            .map(|one| Stored {
                cell: &one.cell,
                place: one.place,
                class: one.class,
                record: &one.record,
                pieces: &one.pieces,
            })
            .collect();
        let header = charts
            .cells()
            .unwrap()
            .into_iter()
            .find(|one| one.name == cell);
        let scale = header.and_then(|one| match one.scale {
            ChartValue::Given(scale) => Some(scale),
            _ => None,
        });
        let sheet = Sheet {
            cell,
            scale,
            features: &features,
            topology: &whole.topology,
        };
        let mut request = ChartPictureRequest::new(cell, catalogue());
        ask(&mut request);
        // Dates are judged by the day of the request's instant, in UTC here.
        let on = match request.at {
            Some(When::Utc(millis)) => Some(millis),
            _ => None,
        };
        draw_cells(&[sheet], &request, on, None).unwrap()
    }

    fn picture(&self, cell: &str, ask: impl FnOnce(&mut ChartPictureRequest)) -> ChartPicture {
        self.picture_of(cell, |_| true, ask)
    }

    /// The area that `cell` covers, narrowed about its middle to a share of it.
    fn part(&self, cell: &str, share: f64) -> Area {
        let charts = database::chart::Charts::open(&self.directory).unwrap();
        let whole = charts.whole_cell(cell).unwrap().unwrap();
        let bounds = whole
            .features
            .iter()
            .flat_map(|feature| feature.pieces.iter())
            .filter_map(|piece| piece.shape.bounds());
        let [mut west, mut east, mut south, mut north] = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
        for one in bounds {
            west = west.min(one.west);
            east = east.max(one.east);
            south = south.min(one.south);
            north = north.max(one.north);
        }
        let [west, east, south, north] = [west, east, south, north].map(|at| f64::from(at) / 1e7);
        let (across, down) = ((east - west) * share / 2.0, (north - south) * share / 2.0);
        let (middle, level) = (f64::midpoint(west, east), f64::midpoint(south, north));
        Area {
            west: middle - across,
            east: middle + across,
            south: level - down,
            north: level + down,
        }
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// The settings that S-164 gives with most cases: symbolized boundaries, paper chart symbols, no
/// text, no highlights, no contour labels and no isolated dangers in shallow water.
fn settings(request: &mut ChartPictureRequest) {
    request.width = 1000;
    request.safety_contour = Some(Distance::from_metres(10.0));
    request.safety_depth = Some(Distance::from_metres(10.0));
    request.shallow_contour = Some(Distance::from_metres(2.0));
    request.deep_contour = Some(Distance::from_metres(30.0));
    request.plain_boundaries = Some(false);
    request.simplified_symbols = Some(false);
    request.full_light_lines = Some(false);
    request.shallow_water_dangers = Some(false);
    request.hidden.extend([
        ChartLayer::Information,
        ChartLayer::ContourLabels,
        ChartLayer::ImportantText,
        ChartLayer::Names,
        ChartLayer::LightDescriptions,
        ChartLayer::OtherText,
    ]);
}

fn category(category: DisplayCategory) -> impl FnOnce(&mut ChartPictureRequest) {
    move |request| {
        settings(request);
        request.category = category;
    }
}

fn beyond(picture: &ChartPicture) -> usize {
    picture
        .left_out
        .get("DisplayCategory")
        .copied()
        .unwrap_or(0)
}

/// The features of the display base that the display test sets hold besides their own kind.
const BASE: [&str; 3] = ["DepthArea", "LandArea", "Coastline"];

/// SPEC-0321, criterion 6. S-164 DisplayBase.
#[test]
fn display_base() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "DisplayBase");
    let cell = &set.names[0];
    let base = set.picture(cell, category(DisplayCategory::Base));
    let all = set.picture(cell, category(DisplayCategory::All));
    // The set holds a few features of the standard display too; base leaves those out.
    assert_eq!(beyond(&base), 10);
    assert_eq!(base.features_drawn + beyond(&base), all.features_drawn);
    assert_eq!(beyond(&all), 0);
}

/// SPEC-0321, criterion 6. S-164 DisplayStandard.
#[test]
fn display_standard() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "DisplayStandard");
    let cell = &set.names[0];
    let standard = set.picture(cell, category(DisplayCategory::Standard));
    let all = set.picture(cell, category(DisplayCategory::All));
    assert_eq!(beyond(&standard), 0);
    assert_eq!(standard.shapes, all.shapes);
    // Switched to base, the depth and land areas stay and the rest goes.
    let base = set.picture(cell, category(DisplayCategory::Base));
    let of_base = set.picture_of(
        cell,
        |name| BASE.contains(&name),
        category(DisplayCategory::All),
    );
    assert_eq!(base.shapes, of_base.shapes);
    assert!(beyond(&base) > 100, "{}", beyond(&base));
}

/// SPEC-0321, criterion 6. S-164 DisplayOther.
#[test]
fn display_other() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "DisplayOther");
    let cell = &set.names[0];
    let all = set.picture(cell, category(DisplayCategory::All));
    assert_eq!(beyond(&all), 0);
    for smaller in [DisplayCategory::Standard, DisplayCategory::Base] {
        let less = set.picture(cell, category(smaller));
        assert!(beyond(&less) > 0, "{smaller:?}");
        assert!(less.shapes.len() < all.shapes.len(), "{smaller:?}");
    }
}

/// The colour of a token in the day palette.
fn colour(token: &str) -> [u8; 3] {
    let profile =
        std::fs::read_to_string(catalogue().join("ColorProfiles/colorProfile.xml")).unwrap();
    let item = profile
        .split("<palette name=\"Day\"")
        .nth(1)
        .unwrap()
        .split(&format!("token=\"{token}\""))
        .nth(1)
        .unwrap();
    let part = |name: &str| {
        let text = item.split(&format!("<{name}>")).nth(1).unwrap();
        text.split('<').next().unwrap().trim().parse().unwrap()
    };
    [part("red"), part("green"), part("blue")]
}

/// The segments that a picture strokes as the safety contour: its colour and width.
fn safety_contour(picture: &ChartPicture) -> BTreeSet<String> {
    let emphasised = colour("DEPSC");
    // 0.64 mm on a screen of 96 pixels an inch.
    let wide = 0.64 * 96.0 / 25.4;
    picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Stroke {
                segments,
                colour,
                width,
            } if *colour == emphasised && (width - wide).abs() < 0.01 => Some(segments),
            _ => None,
        })
        .flatten()
        .map(|segment| format!("{segment:.1?}"))
        .collect()
}

/// SPEC-0321, criterion 7. S-164 SafetyContourDisplay.
#[test]
fn safety_contour_display() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "InitialPowerUp");
    let cell = "10100AA_X0000";
    let at = |metres: f64| {
        let picture = set.picture(cell, |request| {
            settings(request);
            request.safety_contour = Some(Distance::from_metres(metres));
        });
        safety_contour(&picture)
    };
    let [ten, fifteen, twenty] = [at(10.0), at(15.0), at(20.0)];
    assert!(!at(30.0).is_empty());
    assert!(!ten.is_empty() && !twenty.is_empty());
    assert_ne!(ten, twenty);
    // The cell has no contour of 15 m: the next deeper one, of 20 m, is the safety contour. A few
    // other lines of the same look, about dangers no deeper than 15 m, come with it.
    assert!(twenty.is_subset(&fifteen));
    assert!(
        fifteen.len() - twenty.len() < 20,
        "{}",
        fifteen.len() - twenty.len()
    );
    assert!(ten.symmetric_difference(&fifteen).count() > 100);
}

/// SPEC-0321, criterion 8. S-164 ScaleMinimum.
#[test]
fn scale_minimum() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "ScaleMinimum");
    let cell = &set.names[0];
    let at = |share: f64| {
        let picture = set.picture(cell, |request| {
            settings(request);
            request.area = Some(set.part(cell, share));
        });
        picture.left_out.get("ScaleMinimum").copied().unwrap_or(0)
    };
    // The nearer the view, the larger its scale, and the fewer features are above their minimum.
    let [near, whole, far] = [at(0.2), at(1.0), at(8.0)];
    assert_eq!(near, 0);
    assert!(far > whole, "{far} {whole}");
}

/// SPEC-0321, criterion 9: the cells of each set, those that cannot be compiled, and the features
/// that the rules cannot portray.
#[test]
fn every_set_is_compiled_and_drawn() {
    let Some(data) = data() else { return };
    // The set, its cells that are drawn, and those refused with the reason in `cases.tsv`.
    let sets: [(&str, usize, &[&str]); 13] = [
        ("Chart1", 14, &[]),
        ("DisplayBase", 1, &[]),
        ("DisplayOther", 1, &[]),
        ("DisplayPriorities", 3, &[]),
        ("DisplayPriorities1", 0, &["1012J4X0001"]),
        ("DisplayStandard", 1, &[]),
        ("InitialPowerUp", 2, &[]),
        ("InvalidObjects", 1, &[]),
        ("Overlap", 1, &[]),
        ("PolarData", 3, &[]),
        ("PowerUp", 6, &[]),
        ("ScaleMinimum", 1, &[]),
        ("Settings", 1, &[]),
    ];
    let mut failing = BTreeMap::new();
    for (name, cells, refused) in sets {
        let set = Set::compile(&data, name);
        assert_eq!(set.names.len(), cells, "{name}");
        assert_eq!(set.refused, refused, "{name}");
        for cell in &set.names {
            let picture = set.picture(cell, settings);
            if picture.rules_failed > 0 {
                failing.insert(cell.clone(), picture.rules_failed);
            }
        }
    }
    assert_eq!(failing, BTreeMap::new());
}

/// The picture of a cell of the PowerUp set with one setting changed.
fn changed(set: &Set, cell: &str, ask: impl FnOnce(&mut ChartPictureRequest)) -> ChartPicture {
    set.picture(cell, |request| {
        settings(request);
        ask(request);
    })
}

/// S-164 settings that change what is drawn: each by the difference it makes.
#[test]
fn independent_selections_change_the_picture() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "PowerUp");
    let cell = "10100AA_X0000";
    let usual = set.picture(cell, settings);
    // SimplifiedSymbolsTrue and PlainBoundaries.
    for other in [
        changed(&set, cell, |request| {
            request.simplified_symbols = Some(true)
        }),
        changed(&set, cell, |request| request.plain_boundaries = Some(true)),
    ] {
        assert_ne!(other.shapes, usual.shapes);
    }
    // ShallowPattern.
    let patterns = |picture: &ChartPicture| {
        let shapes = picture.shapes.iter();
        shapes
            .filter(|shape| matches!(shape, PictureShape::Pattern { .. }))
            .count()
    };
    let shallow = changed(&set, cell, |request| {
        request
            .hidden
            .retain(|&layer| layer != ChartLayer::ShallowPattern);
    });
    assert!(patterns(&shallow) > patterns(&usual));
    // SafetyDepth: more soundings are in the colour of those not deeper than it.
    let dark = colour("SNDG2");
    let darkened = |metres: f64| {
        let picture = changed(&set, cell, |request| {
            request.safety_depth = Some(Distance::from_metres(metres));
        });
        let shapes = picture.shapes.into_iter();
        shapes
            .filter(|shape| matches!(shape, PictureShape::Stroke { colour, .. } if *colour == dark))
            .count()
    };
    assert!(darkened(30.0) > darkened(2.0));
    // ContourLabels.
    let labelled = changed(&set, "10100AA_X01NE", |request| {
        request
            .hidden
            .retain(|&layer| layer != ChartLayer::ContourLabels);
    });
    assert!(labelled.shapes.len() > set.picture("10100AA_X01NE", settings).shapes.len());
}

/// S-164 ColourPalettes1.
#[test]
fn colour_palettes() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "PowerUp");
    let cell = "10100AA_X01NW";
    let [day, dusk, night] = [Palette::Day, Palette::Dusk, Palette::Night]
        .map(|palette| changed(&set, cell, |request| request.palette = palette));
    assert_eq!(day.shapes.len(), night.shapes.len());
    assert_ne!(day.background, night.background);
    assert_ne!(day.shapes, dusk.shapes);
    assert_ne!(dusk.shapes, night.shapes);
}

/// S-164 OverscaleIndication1.
#[test]
fn overscale_indication() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "PowerUp");
    let cell = "10100AA_X01SW";
    let at = |share: f64| {
        changed(&set, cell, |request| {
            request.area = Some(set.part(cell, share))
        })
        .overscale
    };
    assert_eq!(at(1.0), None);
    assert!(at(0.05).unwrap() > 2.0);
}

/// How many of the features of one class in the Settings set are left out for their date.
fn undated(set: &Set, class: &str, day: &str) -> usize {
    let at = engine_api::utc_millis(&format!("{day}T12:00:00Z")).unwrap();
    let picture = set.picture_of(
        "10100AA_X0001",
        |name| name == class,
        |request| {
            settings(request);
            request.at = Some(When::Utc(at));
        },
    );
    picture.left_out.get("Date").copied().unwrap_or(0)
}

/// SPEC-0321, criterion 9. S-164 FixedDateRange: a cardinal buoy until 2012-08-16, a special
/// purpose buoy from that day. In January no season of the set's other buoys is running.
#[test]
fn fixed_date_range() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "Settings");
    assert_eq!(undated(&set, "CardinalBuoy", "2011-01-15"), 0);
    assert_eq!(undated(&set, "CardinalBuoy", "2013-01-15"), 1);
    let before = undated(&set, "SpecialPurposeGeneralBuoy", "2011-01-15");
    let after = undated(&set, "SpecialPurposeGeneralBuoy", "2013-01-15");
    assert_eq!((before, after), (3, 2));
}

/// SPEC-0321, criterion 9. S-164 PeriodicDateRange: one buoy from March to October, one from
/// October to December.
#[test]
fn periodic_date_range() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "Settings");
    let months = ["01", "04", "10", "12"].map(|month| {
        undated(
            &set,
            "SpecialPurposeGeneralBuoy",
            &format!("2050-{month}-15"),
        )
    });
    assert_eq!(months, [2, 1, 0, 1]);
}

/// S-164 FullLightLines: the legs of sectored lights reach as far as the lights do.
#[test]
fn full_light_lines() {
    let Some(data) = data() else { return };
    let set = Set::compile(&data, "PowerUp");
    let cell = "10100AA_X0000";
    let short = set.picture(cell, settings);
    let full = changed(&set, cell, |request| request.full_light_lines = Some(true));
    assert_ne!(full.shapes, short.shapes);
}

/// SPEC-0321, criterion 10: every test reference is recorded, as run by a test of this file or as
/// not run with a reason.
#[test]
fn every_case_is_recorded() {
    let cases = include_str!("s164/cases.tsv");
    let source = include_str!("s164.rs");
    let mut seen = BTreeSet::new();
    for line in cases.lines().filter(|line| !line.starts_with('#')) {
        let mut parts = line.split('\t');
        let (reference, how, what) = (parts.next(), parts.next(), parts.next());
        let (reference, how, what) = (reference.unwrap(), how.unwrap(), what.unwrap());
        assert!(seen.insert(reference), "{reference} twice");
        match how {
            "run" => assert!(
                source.contains(&format!("fn {what}()")),
                "{reference}: {what}"
            ),
            "not run" => assert!(!what.trim().is_empty(), "{reference}"),
            _ => panic!("{reference}: {how}"),
        }
    }
    assert_eq!(seen.len(), 109);
}
