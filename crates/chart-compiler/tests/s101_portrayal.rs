//! SPEC-0302: every IHO S-101 test cell is drawn by the IHO rules.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use chart::portray::{Sheet, draw_cells};
use chart::query::Stored;
use engine_api::ChartPictureRequest;

/// The features of each cell that the rules cannot portray, and why. Each is a fault of the test
/// data against catalogue 2.0.0; a cell not named has none.
const FAILING: [(&str, usize); 9] = [
    // `UpdateInformation` that does not say what kind of update it is.
    ("101AA00DS0003", 3),
    // Geometry of a kind the feature's rule does not take.
    ("101AA00DS0006", 1),
    // Feature names from before S-101 2.0, which the catalogue has no rule for (SPEC-0295), and
    // geometry of the wrong kind.
    ("101AA00DS0008", 11),
    ("101AA00DS0013", 8),
    // Old feature names only.
    ("101AA00DS0015", 46),
    // Geometry of the wrong kind.
    ("101AA00DS0016", 1),
    // Old feature names only.
    ("101AA00DS0017", 27),
    ("101AA00DS0020", 69),
    ("101AA00DS0021", 2),
];

/// SPEC-0302, criterion 1.
#[test]
fn every_feature_of_the_test_cells_has_its_rule() {
    let third = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/iho");
    let set = third.join("s101-test-datasets/exports/2.0/IHO_V12/S100_ROOT");
    let catalogue = third.join("s101-portrayal-catalogue-2.0.0");
    let data = std::env::temp_dir().join(format!("s101-drawn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let report = chart_compiler::compile::compile(&set, &data).unwrap();
    assert_eq!(report.cells.len(), 19);
    let charts = database::chart::Charts::open(&data).unwrap();
    let mut failing = Vec::new();
    for cell in &report.cells {
        let whole = charts.whole_cell(&cell.name).unwrap().unwrap();
        let features: Vec<_> = whole
            .features
            .iter()
            .map(|one| Stored {
                cell: &one.cell,
                place: one.place,
                class: one.class,
                record: &one.record,
                pieces: &one.pieces,
            })
            .collect();
        let sheet = Sheet {
            cell: &cell.name,
            scale: None,
            features: &features,
            topology: &whole.topology,
        };
        let request = ChartPictureRequest::new(cell.name.clone(), &catalogue);
        let picture = draw_cells(&[sheet], &request, None, None).unwrap();
        assert!(picture.features_drawn > 0, "{}", cell.name);
        if picture.rules_failed > 0 {
            failing.push((cell.name.clone(), picture.rules_failed));
        }
    }
    failing.sort();
    let expected: Vec<_> = FAILING.map(|(cell, count)| (cell.to_owned(), count)).into();
    assert_eq!(failing, expected);
    let _ = std::fs::remove_dir_all(&data);
}
