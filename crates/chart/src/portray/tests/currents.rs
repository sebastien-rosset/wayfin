//! SPEC-0277, criteria 2, 3 and 6: arrows in a picture, with a stand-in catalogue.

use std::path::PathBuf;

use engine_api::{ChartCurrents, ChartPictureError, When};

use super::{catalogue, land, pixel, request, rules_of};
use crate::pieces::Topology;
use crate::portray::{Arrow, Flow, Sheet, draw_cells};
use crate::query::Stored;

const RED: [u8; 3] = [200, 0, 0];

/// A folder with one colour and an arrow that points up from its pivot.
fn arrows() -> PathBuf {
    let directory = rules_of("");
    std::fs::create_dir_all(directory.join("Symbols")).unwrap();
    let colours = r#"<colorProfile><palette name="Day"><item token="SCBN3"><srgb>
        <red>200</red><green>0</green><blue>0</blue></srgb></item></palette></colorProfile>"#;
    std::fs::write(directory.join("ColorProfiles/colorProfile.xml"), colours).unwrap();
    let svg = r#"<svg><path d="M -3,0 L 3,0 L 3,-30 L -3,-30 Z" class="fSCBN3"/></svg>"#;
    std::fs::write(directory.join("Symbols/SCAROW03.svg"), svg).unwrap();
    directory
}

fn picture(folder: PathBuf, flow: &Flow<'_>) -> Result<super::Painted, ChartPictureError> {
    picture_of_width(folder, 80, flow)
}

fn picture_of_width(
    folder: PathBuf,
    width: u32,
    flow: &Flow<'_>,
) -> Result<super::Painted, ChartPictureError> {
    let made = land(0.0);
    let features = [Stored {
        cell: "TEST",
        place: 0,
        class: made.class,
        record: &made.record,
        pieces: &made.pieces,
    }];
    let mut request = request();
    request.catalogue = catalogue();
    request.width = width;
    request.area = Some(engine_api::Area {
        south: 0.0,
        west: 0.0,
        north: 1.0,
        east: 1.0,
    });
    request.currents = Some(ChartCurrents {
        catalogue: folder,
        at: When::Utc(0),
    });
    let sheet = Sheet {
        cell: "TEST",
        scale: None,
        features: &features,
        topology: &Topology::default(),
    };
    draw_cells(&[sheet], &request, None, Some(flow)).map(super::Painted::of)
}

/// SPEC-0277, criteria 2 and 3.
#[test]
fn an_arrow_points_where_the_water_goes() {
    let folder = arrows();
    // 1.5 knots to the east.
    let east = Arrow {
        speed: 1.5 * 1852.0 / 3600.0,
        towards: std::f64::consts::FRAC_PI_2,
    };
    let drawn = picture(folder.clone(), &|at| {
        assert_eq!(at.len(), 1);
        assert!(
            (at[0].longitude_degrees() - 0.5).abs() < 0.01,
            "{:?}",
            at[0]
        );
        Ok(vec![Some(east)])
    })
    .unwrap();
    assert_eq!(drawn.arrows, 1);
    assert_eq!(pixel(&drawn, 50, 40), RED);
    assert_ne!(pixel(&drawn, 30, 40), RED);
    assert_ne!(pixel(&drawn, 40, 30), RED);

    let none = picture(folder.clone(), &|at| Ok(vec![None; at.len()])).unwrap();
    assert_eq!(none.arrows, 0);
    assert_ne!(pixel(&none, 50, 40), RED);
    std::fs::remove_dir_all(folder).unwrap();
}

/// SPEC-0277, criterion 6.
#[test]
fn a_folder_without_the_catalogue_gives_no_picture() {
    let one = Arrow {
        speed: 0.0,
        towards: 0.0,
    };
    let folder = arrows();
    // The band of a slack current has no symbol here.
    let lacking = picture(folder.clone(), &|at| Ok(vec![Some(one); at.len()]));
    assert!(
        matches!(lacking, Err(ChartPictureError::Catalogue(_))),
        "{lacking:?}"
    );
    let missing = picture(folder.join("nowhere"), &|at| Ok(vec![None; at.len()]));
    assert!(
        matches!(missing, Err(ChartPictureError::Catalogue(_))),
        "{missing:?}"
    );
    let failed = picture(folder.clone(), &|_| Err("no store".to_owned()));
    assert_eq!(
        failed,
        Err(ChartPictureError::Forecast("no store".to_owned()))
    );
    std::fs::remove_dir_all(folder).unwrap();
}

/// SPEC-0277, criterion 2: every arrow of a picture is drawn, two of a band among them, and one
/// that is no number is left out.
#[test]
fn every_value_has_its_arrow() {
    let folder = arrows();
    let speed = 1.5 * 1852.0 / 3600.0;
    let good = Arrow {
        speed,
        towards: 0.0,
    };
    let picture = picture_of_width(folder.clone(), 240, &|at| {
        assert_eq!(at.len(), 9);
        let mut all = vec![Some(good); 7];
        all.push(Some(Arrow {
            speed: f64::NAN,
            towards: 0.0,
        }));
        all.push(Some(Arrow {
            speed,
            towards: f64::INFINITY,
        }));
        Ok(all)
    })
    .unwrap();
    assert_eq!(picture.arrows, 7);
    std::fs::remove_dir_all(folder).unwrap();
}

/// SPEC-0277, criterion 2: values of two bands each draw their own arrow.
#[test]
fn two_bands_have_two_symbols() {
    let folder = arrows();
    std::fs::copy(
        folder.join("Symbols/SCAROW03.svg"),
        folder.join("Symbols/SCAROW09.svg"),
    )
    .unwrap();
    let knot = 1852.0 / 3600.0;
    let picture = picture_of_width(folder.clone(), 240, &|at| {
        Ok((0..at.len())
            .map(|place| {
                Some(Arrow {
                    speed: if place % 2 == 0 { 1.5 } else { 20.0 } * knot,
                    towards: 0.0,
                })
            })
            .collect())
    })
    .unwrap();
    assert_eq!(picture.arrows, 9);
    std::fs::remove_dir_all(folder).unwrap();
}
