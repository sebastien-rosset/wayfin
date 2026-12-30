//! SPEC-0202, criteria 1 to 5.

use std::path::Path;

use chart::model::{Attribute, Code, Feature};

use super::super::tests::build::{CONNECTED, CellFile, Feature as Built, ISOLATED};
use super::super::{Warning, read_cell};
use super::table::{ATTRIBUTES, CLASSES};
use super::{Shape, To, convert};

fn built(class: u16, attributes: Vec<(u16, &'static str)>) -> Built {
    Built {
        primitive: 255,
        class,
        attributes,
        ..Built::default()
    }
}

/// The one feature of a cell that holds it, and the numbers of the attributes it warns of.
fn one(feature: Built) -> (Feature, Vec<u16>) {
    let mut cell = CellFile::default();
    cell.feature(feature);
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    let disallowed = read
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::Disallowed { attribute, .. } => Some(*attribute),
            _ => None,
        })
        .collect();
    (read.cell.features()[0].clone(), disallowed)
}

fn texts(feature: &Feature) -> Vec<(String, String)> {
    feature
        .attributes
        .iter()
        .map(|a| match &a.code {
            Code::Name(name) => (name.to_string(), a.text.clone()),
            Code::Number(number) => panic!("{number} is not converted"),
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|&(name, text)| (name.to_owned(), text.to_owned()))
        .collect()
}

#[test]
fn a_feature_has_its_s101_names_and_keeps_what_was_written() {
    // Criterion 1.
    let (buoy, warned) = one(built(17, vec![(36, "1"), (75, "3,1"), (4, "2")]));
    assert_eq!(&*buoy.name, "LateralBuoy");
    assert_eq!(buoy.source, Code::Number(17));
    assert_eq!(
        texts(&buoy),
        pairs(&[
            ("categoryOfLateralMark", "1"),
            ("colour", "3"),
            ("colour[2]", "1"),
            ("buoyShape", "2"),
        ])
    );
    let written: Vec<_> = buoy
        .written
        .iter()
        .map(|a| (a.code.clone(), a.text.as_str()))
        .collect();
    assert_eq!(
        written,
        [
            (Code::Number(36), "1"),
            (Code::Number(75), "3,1"),
            (Code::Number(4), "2"),
        ]
    );
    assert!(warned.is_empty());
}

#[test]
fn a_split_class_takes_the_type_its_attributes_choose() {
    // Criterion 2.
    for (class, attributes, name) in [
        (75, vec![], "LightAllAround"),
        (75, vec![(136, "10"), (137, "90")], "LightSectored"),
        (75, vec![(37, "6")], "LightAirObstruction"),
        (75, vec![(37, "7")], "LightFogDetector"),
        (11, vec![], "Bridge"),
        (11, vec![(181, "12")], "SpanFixed"),
        (11, vec![(98, "12")], "SpanFixed"),
        (11, vec![(182, "4")], "SpanOpening"),
        (11, vec![(183, "20")], "SpanOpening"),
        (84, vec![(40, "1")], "Dolphin"),
        (84, vec![(40, "3")], "Bollard"),
        (84, vec![(40, "7")], "MooringBuoy"),
        (84, vec![(40, "6")], "MORFAC"),
        (86, vec![(42, "7")], "FoulGround"),
        (86, vec![(42, "5")], "Obstruction"),
        (158, vec![(70, "3")], "Seagrass"),
        (33, vec![(16, "1")], "Landmark"),
        (33, vec![], "CTRPNT"),
        (129, vec![(125, "5")], "DepthNoBottomFound"),
        (306, vec![(117, "90")], "LocalDirectionOfBuoyage"),
        (306, vec![(109, "2")], "NavigationalSystemOfMarks"),
        (302, vec![(18, "1")], "DataCoverage"),
        (302, vec![(18, "2")], "M_COVR"),
        (
            163,
            vec![(191, "Virtual AtoN, Special Purpose")],
            "VirtualAISAidToNavigation",
        ),
        (163, vec![], "NEWOBJ"),
    ] {
        let (feature, warned) = one(built(class, attributes.clone()));
        assert_eq!(&*feature.name, name, "{class} {attributes:?}");
        assert!(warned.is_empty(), "{class} {attributes:?} {warned:?}");
    }
}

#[test]
fn sectors_bridges_and_booleans_are_written_as_s101_writes_them() {
    // Criterion 1.
    let (light, _) = one(built(75, vec![(75, "3"), (136, "10"), (107, "2")]));
    assert_eq!(
        texts(&light),
        pairs(&[
            ("sectorCharacteristics.lightSector.colour", "3"),
            (
                "sectorCharacteristics.lightSector.sectorLimit.sectorLimitOne.sectorBearing",
                "10"
            ),
            ("sectorCharacteristics.lightCharacteristic", "2"),
        ])
    );
    let (bridge, _) = one(built(11, vec![(9, "5"), (82, "2")]));
    assert_eq!(
        texts(&bridge),
        pairs(&[
            ("categoryOfOpeningBridge", "5"),
            ("openingBridge", "1"),
            ("radarConspicuous", "0"),
        ])
    );
    // TECSOU 7, found by laser, is 15.
    let (wreck, _) = one(built(159, vec![(156, "7")]));
    assert_eq!(
        texts(&wreck),
        pairs(&[("techniqueOfVerticalMeasurement", "15")])
    );
}

#[test]
fn names_and_the_topmark_are_nested_and_no_feature_is_lost() {
    // Criterion 3.
    let mut cell = CellFile::default();
    cell.node(ISOLATED, 1, 48.0, -123.0);
    cell.node(CONNECTED, 2, 48.1, -123.0);
    let at = vec![(ISOLATED, 1, 255, 255, 255)];
    cell.feature(Built {
        primitive: 1,
        class: 17,
        attributes: vec![(116, "Reef")],
        national: vec![(301, b"Riff".to_vec())],
        spatial: at.clone(),
        ..Built::default()
    });
    cell.feature(Built {
        primitive: 1,
        class: 144,
        attributes: vec![(171, "5"), (75, "3")],
        spatial: at,
        ..Built::default()
    });
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    let [buoy, topmark] = read.cell.features() else {
        panic!("{:?}", read.cell.features());
    };
    assert_eq!(
        texts(buoy),
        pairs(&[
            ("featureName.name", "Reef"),
            ("featureName[2].name", "Riff"),
            ("topmark.topmarkDaymarkShape", "5"),
            ("topmark.colour", "3"),
        ])
    );
    assert!(buoy.attributes[1].national);
    assert_eq!(&*topmark.name, "TOPMAR");
}

#[test]
fn every_class_and_attribute_of_appendix_a_is_in_the_table() {
    // Criterion 4. The list is GDAL's, which holds more than Appendix A.
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/gdal-s57/gdal-3.13.4");
    let listed = |file: &str| -> Vec<(u16, String)> {
        let text = std::fs::read(folder.join(file)).unwrap();
        String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|line| {
                let code = line.split(',').next()?.parse().ok()?;
                // The acronym is the third field; names before it may be quoted.
                let rest = match line.split_once('"') {
                    Some((_, quoted)) => quoted.split_once("\",")?.1,
                    None => line.splitn(3, ',').nth(2)?,
                };
                Some((code, rest.split(',').next()?.trim().to_owned()))
            })
            .collect()
    };
    let classes = |code| matches!(code, 1..=160 | 300..=312 | 400..=402 | 500..=504);
    let attributes = |code| matches!(code, 1..=189 | 300..=304 | 400..=402);
    let check = |file: &str, table: &[(u16, &str, To)], of_appendix: fn(u16) -> bool| {
        assert!(table.is_sorted_by_key(|entry| entry.0), "{file}");
        for (code, acronym) in listed(file).into_iter().filter(|c| of_appendix(c.0)) {
            let entry = table.iter().find(|entry| entry.0 == code);
            let &(_, ours, to) = entry.unwrap_or_else(|| panic!("{code} {acronym}"));
            assert_eq!(ours, acronym, "{code}");
            match to {
                To::Is(name) => assert!(!name.is_empty()),
                To::Not(reason) => assert!(!reason.is_empty()),
            }
        }
    };
    check("s57objectclasses.csv", CLASSES, classes);
    check("s57attributes.csv", ATTRIBUTES, attributes);
}

#[test]
fn what_s101_lacks_keeps_its_name_and_what_it_disallows_is_warned_of() {
    // Criterion 5.
    let (feature, warned) = one(built(33, vec![(148, "US,graph"), (9999, "x")]));
    assert_eq!(&*feature.name, "CTRPNT");
    assert_eq!(
        texts(&feature),
        pairs(&[("SORIND", "US,graph"), ("9999", "x")])
    );
    assert!(warned.is_empty());

    // Pink is a colour, but not of a light; 2 of the list is kept.
    let (light, warned) = one(built(75, vec![(75, "13,1")]));
    assert_eq!(texts(&light), pairs(&[("colour", "1")]));
    assert_eq!(warned, [75]);
    assert_eq!(light.written[0].text, "13,1");

    let (buoy, warned) = one(built(17, vec![(36, "99"), (4, "x"), (2, "")]));
    assert_eq!(texts(&buoy), pairs(&[("beaconShape", "")]));
    assert_eq!(warned, [36, 4]);
}

/// The type and the attributes of a feature of the class with this geometry, and what is warned of.
fn converted(
    class: u16,
    shape: Shape,
    written: &[(u16, &str)],
) -> (String, Vec<(String, String)>, Vec<u16>) {
    let written: Vec<Attribute> = written
        .iter()
        .map(|&(number, text)| Attribute {
            code: Code::Number(number),
            text: text.to_owned(),
            national: false,
        })
        .collect();
    let got = convert(class, Some(shape), &written, &[]);
    let attributes = got
        .attributes
        .iter()
        .map(|a| match &a.code {
            Code::Name(name) => (name.to_string(), a.text.clone()),
            Code::Number(number) => panic!("{number} is not converted"),
        })
        .collect();
    (got.name.to_string(), attributes, got.disallowed)
}

type Case<'a> = (
    u16,
    Shape,
    &'a [(u16, &'a str)],
    &'a str,
    &'a [(&'a str, &'a str)],
);

fn check(cases: &[Case<'_>]) {
    for &(class, shape, written, name, attributes) in cases {
        let got = converted(class, shape, written);
        assert_eq!(
            got,
            (name.to_owned(), pairs(attributes), Vec::new()),
            "{class} {shape:?} {written:?}"
        );
    }
}

#[test]
fn geometry_takes_part_in_choosing_the_type() {
    // Criterion 2.
    use Shape::{Area, Line, Point};
    check(&[
        (11, Point, &[], "Landmark", &[("categoryOfLandmark", "26")]),
        (38, Point, &[], "Landmark", &[("categoryOfLandmark", "27")]),
        (38, Line, &[], "Dam", &[]),
        (117, Point, &[(58, "2")], "Helipad", &[]),
        (117, Point, &[], "RUNWAY", &[]),
        (117, Area, &[], "Runway", &[]),
        (86, Area, &[(42, "7")], "FoulGround", &[]),
        (
            86,
            Line,
            &[(102, "Submerged weir")],
            "Dam",
            &[("information.text", "Submerged weir")],
        ),
        (74, Point, &[(35, "19")], "WindTurbine", &[]),
        (109, Area, &[], "RECTRC", &[]),
    ]);
    // Foul ground has no line, and an obstruction does not take its category.
    let got = converted(86, Line, &[(42, "7")]);
    assert_eq!(got, ("OBSTRN".to_owned(), Vec::new(), vec![42]));
}

#[test]
fn values_move_to_the_attributes_that_s101_has_for_them() {
    // Criterion 1.
    use Shape::{Area, Line, Point};
    check(&[
        (
            84,
            Point,
            &[(40, "2")],
            "Dolphin",
            &[("categoryOfDolphin", "2")],
        ),
        (
            84,
            Line,
            &[(40, "6"), (75, "1")],
            "CableSubmarine",
            &[("categoryOfCable", "9")],
        ),
        (
            84,
            Point,
            &[(40, "7")],
            "MooringBuoy",
            &[("buoyShape", "3")],
        ),
        // Each code that says whether the bridge opens: one that does wins.
        (
            11,
            Line,
            &[(9, "6,5")],
            "Bridge",
            &[
                ("bridgeConstruction", "3"),
                ("openingBridge", "1"),
                ("categoryOfOpeningBridge", "5"),
            ],
        ),
        (
            22,
            Line,
            &[(11, "4")],
            "CableSubmarine",
            &[("categoryOfCable", "10")],
        ),
        (
            159,
            Point,
            &[(156, "6")],
            "Wreck",
            &[("techniqueOfVerticalMeasurement", "18")],
        ),
        (
            4,
            Area,
            &[(8, "4")],
            "AnchorageArea",
            &[("categoryOfCargo", "7")],
        ),
        (4, Area, &[(8, "8")], "MooringArea", &[]),
        (
            30,
            Line,
            &[(15, "4")],
            "Coastline",
            &[("natureOfSurface", "5")],
        ),
        (
            33,
            Point,
            &[(16, "5")],
            "Landmark",
            &[("categoryOfLandmark", "23"), ("visualProminence", "2")],
        ),
        (
            163,
            Point,
            &[
                (191, "Virtual AtoN, Wreck Marking; marks a wreck"),
                (102, "x"),
            ],
            "VirtualAISAidToNavigation",
            &[("virtualAISAidToNavigationType", "12")],
        ),
        (
            19,
            Point,
            &[(66, "27"), (4, "4"), (75, "5,6"), (76, "2")],
            "EmergencyWreckMarkingBuoy",
            &[
                ("buoyShape", "4"),
                ("colour", "5"),
                ("colour[2]", "6"),
                ("colourPattern", "2"),
            ],
        ),
        // Sectors are not needed for a directional light to be a sectored one.
        (75, Point, &[(37, "1")], "LightSectored", &[]),
        // S-101 does not say this of a depth area.
        (42, Area, &[(125, "1")], "DepthArea", &[]),
    ]);
    // Only tank farms and wind farms mean the same as a category of offshore production area.
    let (name, attributes, warned) = converted(88, Area, &[(48, "9,1")]);
    assert_eq!(name, "OffshoreProductionArea");
    assert_eq!(
        attributes,
        pairs(&[("categoryOfOffshoreProductionArea", "1")])
    );
    assert_eq!(warned, [48]);
    // An obscured light has no S-101 feature, and still says that it is obscured.
    let (name, attributes, _) = converted(75, Point, &[(108, "7")]);
    assert_eq!(name, "LIGHTS");
    assert_eq!(attributes, pairs(&[("lightVisibility", "7")]));
}

#[test]
fn a_topmark_on_what_carries_none_is_a_daymark() {
    // Criterion 3.
    let mut cell = CellFile::default();
    cell.node(ISOLATED, 1, 48.0, -123.0);
    let at = vec![(ISOLATED, 1, 255, 255, 255)];
    // A light vessel and a topmark on it.
    for (class, attributes) in [(77, vec![]), (144, vec![(171, "5")])] {
        cell.feature(Built {
            primitive: 1,
            class,
            attributes,
            spatial: at.clone(),
            ..Built::default()
        });
    }
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    let [vessel, mark] = read.cell.features() else {
        panic!("{:?}", read.cell.features());
    };
    assert_eq!(&*vessel.name, "LightVessel");
    assert_eq!(texts(vessel), pairs(&[]));
    assert_eq!(&*mark.name, "Daymark");
}

#[test]
fn a_standard_phrase_in_a_note_gives_its_attribute() {
    // SPEC-0211, criteria 1 and 2.
    use Shape::{Area, Line, Point};
    let adds = |class: u16, shape: Shape, note: &str| {
        let (_, attributes, disallowed) = converted(class, shape, &[(102, note)]);
        assert_eq!(disallowed, Vec::<u16>::new(), "{note}");
        assert_eq!(
            attributes[0],
            ("information.text".to_owned(), note.to_owned())
        );
        attributes[1..].to_vec()
    };
    for (class, shape, note, attribute, value) in [
        (4, Point, "Reported anchorage", "categoryOfAnchorage", "15"),
        (
            4,
            Area,
            "Buoyed; REPORTED ANCHORAGE.",
            "categoryOfAnchorage",
            "15",
        ),
        (
            85,
            Line,
            "Measured distance = 1852 metres",
            "measuredDistance",
            "1852",
        ),
        (
            109,
            Line,
            "Maximum draught permitted = 11.5 metres",
            "maximumPermittedDraught",
            "11.5",
        ),
        (
            10,
            Point,
            "Deep\nMaximum draught permitted = 4 metres",
            "maximumPermittedDraught",
            "4",
        ),
        (
            47,
            Area,
            "Maximum draught permitted = 4 metres",
            "maximumPermittedDraught",
            "4",
        ),
        (
            57,
            Area,
            "Maximum draught permitted = 4 metres",
            "maximumPermittedDraught",
            "4",
        ),
        (
            45,
            Area,
            "Maximum draught permitted = 4 metres",
            "maximumPermittedDraught",
            "4",
        ),
        (
            88,
            Area,
            "Wave farm",
            "categoryOfOffshoreProductionArea",
            "2",
        ),
        (
            88,
            Area,
            "Current farm",
            "categoryOfOffshoreProductionArea",
            "3",
        ),
    ] {
        assert_eq!(
            adds(class, shape, note),
            pairs(&[(attribute, value)]),
            "{note}"
        );
    }
    for (class, shape, note) in [
        (4, Point, "Reported anchorage of old"),
        (4, Point, "Wave farm"),
        (71, Area, "Reported anchorage"),
        (85, Line, "Measured distance = about metres"),
        (85, Line, "Measured distance = 18.5 metres"),
        (85, Line, "Measured distance = -3 metres"),
        (85, Line, "Measured distance = 1852"),
        (109, Line, "Maximum draught permitted = inf metres"),
        (109, Line, "Maximum draught permitted = metres"),
        (109, Line, "Maximum draught permitted = é"),
        (85, Line, "Measured distance = 1852 meters"),
        (85, Line, "Measured distancf = 1852 metres"),
    ] {
        assert_eq!(adds(class, shape, note), Vec::new(), "{note}");
    }
}

#[test]
fn a_roofed_structure_over_water_is_its_own_feature() {
    // SPEC-0211, criterion 3.
    use Shape::{Area, Point};
    let note = "Structure over navigable water; Horizontal clearance = 12.5 metres; \
                Vertical clearance = 8 metres";
    check(&[
        (
            64,
            Area,
            &[(30, "3"), (102, note)],
            "StructureOverNavigableWater",
            &[
                ("categoryOfStructure", "5"),
                ("information.text", note),
                ("horizontalClearanceFixed.horizontalClearanceValue", "12.5"),
                ("verticalClearanceFixed.verticalClearanceValue", "8"),
            ],
        ),
        (
            64,
            Area,
            &[(30, "8,11"), (102, "Structure over navigable water")],
            "StructureOverNavigableWater",
            &[
                ("categoryOfStructure", "5"),
                ("categoryOfStructure[2]", "2"),
                ("information.text", "Structure over navigable water"),
            ],
        ),
        (
            64,
            Point,
            &[(30, "3"), (102, "Structure over navigable water")],
            "HarbourFacility",
            &[
                ("categoryOfHarbourFacility", "3"),
                ("information.text", "Structure over navigable water"),
            ],
        ),
    ]);
    // Its other codes convert as on any feature.
    let note = (102, "Structure over navigable water");
    let (_, attributes, disallowed) = converted(64, Area, &[note, (112, "1")]);
    assert_eq!(
        attributes[1],
        ("natureOfConstruction".to_owned(), "1".to_owned())
    );
    assert!(disallowed.is_empty());
    // A category that the structure has none for is warned of and left.
    let (_, _, disallowed) = converted(
        64,
        Area,
        &[(30, "4"), (102, "Structure over navigable water")],
    );
    assert_eq!(disallowed, [30]);
}

#[test]
fn a_zone_of_confidence_gives_what_its_table_says() {
    // SPEC-0211, criteria 4 and 5.
    let zone = |written: &[(u16, &str)]| converted(308, Shape::Area, written).1;
    let quality = |assessment, temporal, coverage, detected| {
        pairs(&[
            ("dataAssessment", assessment),
            ("categoryOfTemporalVariation", temporal),
            ("fullSeafloorCoverageAchieved", coverage),
            ("featuresDetected.significantFeaturesDetected", detected),
            (
                "featuresDetected.leastDepthOfDetectedFeaturesMeasured",
                detected,
            ),
        ])
    };
    let limits = |values: &[&str; 4]| {
        pairs(&[
            (
                "zoneOfConfidence.horizontalPositionUncertainty.uncertaintyFixed",
                values[0],
            ),
            (
                "zoneOfConfidence.horizontalPositionUncertainty.uncertaintyVariableFactor",
                values[1],
            ),
            (
                "zoneOfConfidence.verticalUncertainty.uncertaintyFixed",
                values[2],
            ),
            (
                "zoneOfConfidence.verticalUncertainty.uncertaintyVariableFactor",
                values[3],
            ),
        ])
    };
    let none = |values: [&str; 2]| {
        pairs(&[
            (
                "zoneOfConfidence.horizontalPositionUncertainty.uncertaintyFixed",
                values[0],
            ),
            (
                "zoneOfConfidence.verticalUncertainty.uncertaintyFixed",
                values[1],
            ),
            (
                "zoneOfConfidence.verticalUncertainty.uncertaintyVariableFactor",
                "0.02",
            ),
        ])
    };
    for (code, expected) in [
        (
            "1",
            [
                quality("1", "5", "1", "1"),
                limits(&["5", "0.05", "0.5", "0.01"]),
            ]
            .concat(),
        ),
        (
            "2",
            [quality("1", "5", "1", "1"), none(["20", "1"])].concat(),
        ),
        (
            "3",
            [quality("1", "5", "0", "0"), none(["50", "1"])].concat(),
        ),
        (
            "4",
            [quality("1", "5", "0", "0"), {
                let mut c = none(["500", "2"]);
                c[2].1 = "0.05".to_owned();
                c
            }]
            .concat(),
        ),
        ("5", quality("1", "5", "0", "0")),
        ("6", quality("3", "6", "0", "0")),
    ] {
        assert_eq!(
            zone(&[(72, code)]),
            {
                let mut all = pairs(&[("zoneOfConfidence.categoryOfZoneOfConfidenceInData", code)]);
                all.extend(expected);
                all
            },
            "{code}"
        );
    }
    // A written accuracy takes the place of the table's.
    let written = zone(&[(72, "1"), (401, "3")]);
    assert!(
        !written
            .iter()
            .any(|(name, _)| name.contains("horizontalPositionUncertainty.uncertaintyV"))
    );
    assert!(
        written
            .iter()
            .any(|(name, _)| name.contains("verticalUncertainty"))
    );
    let written = zone(&[(72, "1"), (144, "0.2")]);
    assert!(
        !written
            .iter()
            .any(|(name, _)| name.starts_with("zoneOfConfidence.verticalUncertainty"))
    );
    // An unknown zone, or none, gives nothing.
    assert!(zone(&[(72, "9")]).is_empty());
    assert!(zone(&[]).is_empty());
}
