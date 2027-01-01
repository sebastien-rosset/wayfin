//! SPEC-0187, criteria 1 and 8.

use crate::model::SetValue as _;
use proptest::prelude::*;

use super::*;
use crate::model::{Class, Quality, Typed, Value};

fn full() -> Record {
    let mut values = Values::default();
    for (which, text) in [
        (Typed::DepthFrom, "-1.5"),
        (Typed::DepthTo, ""),
        (Typed::ContourDepth, "5"),
        (Typed::SoundingDepth, "3.25"),
        (Typed::VerticalClearance, "20"),
        (Typed::ClosedClearance, "4"),
        (Typed::OpenClearance, "40"),
        (Typed::SafeClearance, "18"),
        (Typed::HorizontalClearance, "30"),
        (Typed::SoundingAccuracy, "0.5"),
        (Typed::PositionAccuracy, "10"),
        (Typed::WaterLevel, "3"),
        (Typed::SoundingQuality, "1,6"),
        (Typed::Exposition, "2"),
        (Typed::VerticalDatum, "12"),
        (Typed::CoverageCategory, "1"),
        (Typed::ZoneOfConfidence, "6"),
        (Typed::ScaleMinimum, "90000"),
    ] {
        values.set(which, text).unwrap();
    }
    let id = FeatureId {
        agency: 550,
        number: u32::MAX,
        subdivision: 7,
    };
    let link = |association: Option<&str>, role: Option<&str>| Link {
        target: id,
        association: association.map(Into::into),
        role: role.map(Into::into),
    };
    Record {
        id,
        source: Code::Name("DepthArea".into()),
        name: "".into(),
        values,
        attributes: vec![Attribute {
            code: Code::Number(116),
            text: "Île aux Œufs".into(),
            national: true,
        }],
        written: Vec::new(),
        links: vec![
            link(Some("StructureEquipment"), Some("theStructure")),
            link(Some("TextAssociation"), None),
            link(None, None),
        ],
        qualities: vec![
            Quality::default(),
            Quality {
                position: Value::Unknown,
                accuracy: Value::Given(2.5),
            },
        ],
    }
}

#[test]
fn a_record_comes_back_from_its_bytes() {
    let empty = Record {
        source: Code::Number(42),
        name: "".into(),
        values: Values::default(),
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
        ..full()
    };
    for record in [full(), empty] {
        assert_eq!(decode(&encode(&record)), Some(record));
    }
    for quality in &full().qualities {
        assert_eq!(
            decode_quality(&encode_quality(quality)),
            Some(quality.clone())
        );
    }
}

#[test]
fn bytes_cut_short_or_followed_by_more_are_no_record() {
    let good = encode(&full());
    for end in 0..good.len() {
        assert_eq!(decode(&good[..end]), None, "{end}");
    }
    let mut longer = good;
    longer.push(0);
    assert_eq!(decode(&longer), None);
}

#[test]
fn every_class_has_a_name_of_its_own() {
    for class in Class::ALL {
        assert_eq!(Class::from_name(&class.name()), Some(class));
    }
    assert_eq!(Class::from_name("Reef"), None);
}

proptest! {
    #[test]
    fn no_bytes_make_the_record_reader_panic(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        let _ = (decode(&bytes), decode_quality(&bytes));
    }
}

/// SPEC-0191, criterion 12: a number that is none is damage, not a depth.
#[test]
fn a_number_that_is_not_finite_is_no_record() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut record = full();
        record.values.depth_from = Value::Given(bad);
        assert_eq!(decode(&encode(&record)), None, "{bad}");
        let quality = Quality {
            position: Value::Absent,
            accuracy: Value::Given(bad),
        };
        assert_eq!(decode_quality(&encode_quality(&quality)), None, "{bad}");
    }
}
