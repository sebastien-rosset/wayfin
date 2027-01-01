//! SPEC-0274, criteria 1 to 4.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use proptest::prelude::*;

use super::{Style, lay, read};
use crate::portray::canvas::At;

const ANCHORAGE: &str = r#"<?xml version="1.0"?>
<?S100Meta name="X"?>
<ls:lineStyle xmlns:ls="http://www.iho.int/S100LineStyle/5.2">
   <intervalLength>32.3</intervalLength>
   <pen width="0.32"><color>CHMGD</color></pen>
   <dash><start>2</start><length>6</length></dash>
   <dash><start>18.2</start><length>6</length></dash>
   <symbol reference="EMAREMG1"><position>5</position></symbol>
   <symbol reference="EMACHAR1"><position>13.1</position></symbol>
</ls:lineStyle>"#;

/// SPEC-0274, criterion 1.
#[test]
fn a_line_style_is_read() {
    let style = read(ANCHORAGE).unwrap();
    assert_eq!(
        style,
        Style {
            interval: 32.3,
            width: 0.32,
            colour: "CHMGD".into(),
            dashes: vec![(2.0, 6.0), (18.2, 6.0)],
            symbols: vec![("EMAREMG1".into(), 5.0), ("EMACHAR1".into(), 13.1)],
        }
    );
}

/// SPEC-0274, criterion 1.
#[test]
fn a_dash_of_a_negative_length_runs_back() {
    let text = r#"<lineStyle><intervalLength>22</intervalLength>
        <pen width="0.32"><color>A</color></pen>
        <dash><start>5</start><length>-3</length></dash></lineStyle>"#;
    assert_eq!(read(text).unwrap().dashes, vec![(2.0, 3.0)]);
}

/// SPEC-0274, criterion 6.
#[test]
fn a_composite_or_incomplete_style_is_not_read() {
    let composite = r#"<compositeLineStyle><lineStyle><intervalLength>5</intervalLength>
        <pen width="1"><color>A</color></pen></lineStyle></compositeLineStyle>"#;
    assert!(read(composite).is_err());
    for text in [
        "",
        "<lineStyle/>",
        // No interval.
        r#"<lineStyle><pen width="1"><color>A</color></pen></lineStyle>"#,
        // No colour.
        r#"<lineStyle><intervalLength>5</intervalLength><pen width="1"/></lineStyle>"#,
        // An interval too small to step along a line.
        r#"<lineStyle><intervalLength>0.001</intervalLength><pen width="1"><color>A</color></pen></lineStyle>"#,
    ] {
        assert!(read(text).is_err(), "{text}");
    }
}

fn style(dashes: &[(f64, f64)], symbols: &[f64]) -> Style {
    Style {
        interval: 10.0,
        width: 1.0,
        colour: "A".into(),
        dashes: dashes.to_vec(),
        symbols: symbols.iter().map(|&at| ("S".into(), at)).collect(),
    }
}

fn close(a: At, b: At) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

/// SPEC-0274, criterion 3.
#[test]
fn dashes_repeat_bend_and_are_cut_at_the_end() {
    // Two pixels a millimetre: an interval of 20 pixels, a dash from 2 to 12 of each. The line
    // goes 8 right, then 17 down.
    let line = [(0.0, 0.0), (8.0, 0.0), (8.0, 17.0)];
    let dashed = style(&[(1.0, 5.0)], &[]);
    let laid = lay(&line, &dashed, 2.0);
    assert_eq!(laid.dashes.len(), 2);
    let first = &laid.dashes[0];
    assert_eq!(first.len(), 3);
    assert!(close(first[0], (2.0, 0.0)));
    assert!(close(first[1], (8.0, 0.0)));
    assert!(close(first[2], (8.0, 4.0)));
    let second = &laid.dashes[1];
    assert_eq!(second.len(), 2);
    assert!(close(second[0], (8.0, 14.0)));
    assert!(close(second[1], (8.0, 17.0)));
}

/// SPEC-0274, criterion 4.
#[test]
fn symbols_repeat_and_turn_with_the_line() {
    let line = [(0.0, 0.0), (8.0, 0.0), (8.0, 37.0)];
    // At 3 and then every 20 pixels: 3, 23 and 43 of 45.
    let marked = style(&[], &[1.5]);
    let laid = lay(&line, &marked, 2.0);
    let places: Vec<_> = laid.symbols.iter().map(|(name, a)| (*name, a.at)).collect();
    assert_eq!(places.len(), 3);
    assert!(places.iter().all(|(name, _)| *name == "S"));
    assert!(close(places[0].1, (3.0, 0.0)));
    assert!(close(places[1].1, (8.0, 15.0)));
    assert!(close(places[2].1, (8.0, 35.0)));
    assert!((laid.symbols[0].1.heading - 90.0).abs() < 1e-9);
    assert!((laid.symbols[1].1.heading - 180.0).abs() < 1e-9);
    assert!(laid.dashes.is_empty());
}

/// SPEC-0274, criterion 3: a pen without dashes is a solid line.
#[test]
fn a_style_without_dashes_or_symbols_is_solid() {
    let line = [(0.0, 0.0), (8.0, 0.0)];
    let solid = style(&[], &[]);
    let laid = lay(&line, &solid, 2.0);
    assert_eq!(laid.dashes, vec![line.to_vec()]);
    assert!(lay(&[], &solid, 2.0).dashes.is_empty());
}

proptest! {
    /// SPEC-0274, criterion 2.
    #[test]
    fn any_text_is_read_without_a_panic(text in "[<>/a-zA-Z=\" .0-9-]*") {
        let _ = read(&text);
    }
}
