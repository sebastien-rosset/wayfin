//! SPEC-0273, criteria 1 and 2.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::Path;

use proptest::prelude::*;

use super::read;

/// SPEC-0273, criterion 1.
#[test]
fn paths_circles_and_rectangles_are_read_with_their_tokens() {
    let parts = read(
        "<svg><rect class=\"symbolBox layout\" x=\"0\" y=\"0\" width=\"1\" height=\"1\"/>\
         <path d=\" M 0,0 L 1,0 L 1,1 Z M2 2 3 3\" class=\"sl f0 sCHBLK\" stroke-width=\"0.32\"/>\
         <circle cx=\"1\" cy=\"2\" r=\"3\" class=\"fCHRED\" fill-opacity=\"0.5\"/>\
         <rect x=\"1\" y=\"2\" width=\"3\" height=\"4\" class=\"fCHGRN\"/></svg>",
    )
    .unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!(
        parts[0].runs,
        [
            vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0)],
            vec![(2.0, 2.0), (3.0, 3.0)]
        ]
    );
    assert_eq!(parts[0].fill, None);
    assert_eq!(parts[0].stroke, Some(("CHBLK".to_owned(), 0.32)));
    assert_eq!(parts[1].fill, Some(("CHRED".to_owned(), 0.5)));
    assert_eq!(parts[1].runs[0][0], (4.0, 2.0));
    assert_eq!(parts[1].runs[0].first(), parts[1].runs[0].last());
    assert_eq!(parts[2].runs[0][2], (4.0, 6.0));
    assert!(read("<svg><path d=\"M 1\"/></svg>").is_err());
    assert!(read("<svg><path d=\"M 1,inf\"/></svg>").is_err());
}

/// SPEC-0273, criterion 1: the whole catalogue is read.
#[test]
fn every_symbol_of_the_catalogue_is_read() {
    let symbols = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-portrayal-catalogue-2.0.0/Symbols");
    let mut drawn = 0;
    for entry in std::fs::read_dir(symbols).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "svg") {
            let parts = read(&std::fs::read_to_string(&path).unwrap());
            drawn += usize::from(!parts.unwrap().is_empty());
        }
    }
    assert!(drawn > 700, "{drawn}");
}

proptest! {
    /// SPEC-0273, criterion 2.
    #[test]
    fn any_text_is_read_without_a_panic(text in "[<>/a-zMLZ=\" ;:,.0-9-]*") {
        let _ = read(&text);
        let _ = read(&format!("<svg><path d=\"{text}\"/></svg>"));
    }
}
