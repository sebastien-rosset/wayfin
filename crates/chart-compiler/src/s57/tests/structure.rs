//! SPEC-0312: what the conversion builds from several records, and from phrases.

use chart::model::{Code, Feature as Charted, Geometry, Value};

use super::super::read_cell;
use super::build::{CellFile, Feature, ISOLATED};

const INFORM: u16 = 102;
const OBJNAM: u16 = 116;
const COLOUR: u16 = 75;
const SECTR1: u16 = 136;
const SECTR2: u16 = 137;
const VERCLR: u16 = 181;
const RADWAL: u16 = 126;

fn object(class: u16, attributes: &[(u16, &'static str)]) -> Feature {
    Feature {
        primitive: 255,
        class,
        attributes: attributes.to_vec(),
        ..Feature::default()
    }
}

/// A point feature at the node of this number.
fn at(node: u32, class: u16, attributes: &[(u16, &'static str)]) -> Feature {
    Feature {
        primitive: 1,
        spatial: vec![(ISOLATED, node, 255, 255, 255)],
        ..object(class, attributes)
    }
}

/// The features of a cell of these, with two nodes.
fn read(features: Vec<Feature>) -> Vec<Charted> {
    let mut cell = CellFile::default();
    cell.node(ISOLATED, 1, 48.0, -123.0);
    cell.node(ISOLATED, 2, 48.1, -123.1);
    for feature in features {
        cell.feature(feature);
    }
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    read.cell.features().to_vec()
}

fn given<'a>(feature: &'a Charted, path: &str) -> Option<&'a str> {
    feature.attributes.iter().find_map(|a| match &a.code {
        Code::Name(name) if &**name == path => Some(a.text.as_str()),
        _ => None,
    })
}

/// The association and role of each link, and the name of what it leads to.
fn links<'a>(all: &'a [Charted], from: &'a Charted) -> Vec<(&'a str, &'a str, &'a str)> {
    from.links
        .iter()
        .map(|link| {
            let to = all.iter().find(|f| f.id == link.target).unwrap();
            (
                link.association.as_deref().unwrap_or(""),
                link.role.as_deref().unwrap_or(""),
                &*to.name,
            )
        })
        .collect()
}

/// SPEC-0312, criterion 1.
#[test]
fn a_phrase_chooses_the_type_that_the_guidance_says() {
    for (class, phrase, name) in [
        (73, "Island group", "IslandGroup"),
        (27, "Discoloured water", "DiscolouredWater"),
        (27, "In dispute", "AdministrationArea"),
        (
            27,
            "Collision regulations limit",
            "CollisionRegulationsLimit",
        ),
        (
            1,
            "Marine pollution regulations area",
            "MarinePollutionRegulationsArea",
        ),
        (1, "Vessel traffic service area", "VesselTrafficServiceArea"),
        (1, "Pilotage district", "PilotageDistrict"),
    ] {
        let mut feature = object(class, &[(INFORM, phrase)]);
        feature.primitive = 3;
        let mut cell = CellFile::default();
        cell.node(super::build::CONNECTED, 1, 48.0, -123.0);
        cell.edge(1, 1, 1, &[(48.1, -123.0), (48.1, -122.9)]);
        feature.spatial = vec![(super::build::EDGE, 1, 1, 1, 255)];
        cell.feature(feature);
        let read = read_cell(&cell.bytes(), None, &[]).unwrap();
        let read = &read.cell.features()[0];
        assert_eq!(&*read.name, name, "{phrase}");
        // A limit is a line, along the boundary of the area.
        let line = matches!(read.geometry, Geometry::Lines(_));
        assert_eq!(line, name == "CollisionRegulationsLimit", "{phrase}");
    }
    let disputed = read(vec![object(27, &[(INFORM, "In dispute")])]);
    assert_eq!(given(&disputed[0], "inDispute"), Some("1"));
}

/// SPEC-0312, criterion 1.
#[test]
fn a_phrase_gives_the_attribute_that_the_guidance_says() {
    for (class, phrase, path, value) in [
        (
            44,
            "Waterway distance = 300 metres",
            "measuredDistanceValue.waterwayDistance",
            "300",
        ),
        (
            44,
            "Waterway distance = 3 nautical miles",
            "measuredDistanceValue.distanceUnitOfMeasurement",
            "5",
        ),
        (12, "Boathouse", "function", "47"),
        (12, "Boatshed", "function", "47"),
        (86, "Wave energy device", "categoryOfObstruction", "12"),
        (86, "Underwater turbine", "categoryOfObstruction", "20"),
        (
            86,
            "Active submarine volcano",
            "categoryOfObstruction",
            "21",
        ),
        (
            112,
            "Speed limit is 5 knots",
            "vesselSpeedLimit.speedLimit",
            "5",
        ),
        (
            112,
            "Speed limit is 9 km/h",
            "vesselSpeedLimit.speedUnits",
            "2",
        ),
        (58, "Radio activated", "signalGeneration", "5"),
        (58, "Call activated", "signalGeneration", "6"),
        (75, "Radio activated light", "signalGeneration", "5"),
        (75, "Call activated light", "signalGeneration", "6"),
        (75, "Height of light 12 metres", "verticalLength", "12"),
        (29, "Maritime Rescue and Coordination Centre", "isMRCC", "1"),
    ] {
        let found = read(vec![object(class, &[(INFORM, phrase)])]);
        assert_eq!(given(&found[0], path), Some(value), "{phrase}");
    }
}

/// SPEC-0312, criterion 2.
#[test]
fn an_aid_that_transmits_carries_a_physical_ais_aid() {
    let note = "Automatic Identification System (AIS) aid to navigation";
    let found = read(vec![at(1, 17, &[(INFORM, note)])]);
    let names: Vec<_> = found.iter().map(|f| &*f.name).collect();
    assert_eq!(names, ["LateralBuoy", "PhysicalAISAidToNavigation"]);
    assert_eq!(found[1].geometry, found[0].geometry);
    assert_eq!(
        links(&found, &found[0]),
        [(
            "StructureEquipment",
            "theEquipment",
            "PhysicalAISAidToNavigation"
        )]
    );
}

/// A collection of these members, and what it is read as.
fn collection(class: u16, members: &[u16]) -> Vec<Charted> {
    let mut features: Vec<_> = members.iter().map(|&class| object(class, &[])).collect();
    let mut all = object(class, &[(OBJNAM, "Sound")]);
    all.links = (1..=members.len()).map(|n| (n as u32, 3)).collect();
    features.push(all);
    read(features)
}

/// SPEC-0312, criterion 3.
#[test]
fn a_collection_is_the_system_that_its_members_make() {
    for (class, members, name, association) in [
        (
            400,
            &[148, 150][..],
            "TrafficSeparationScheme",
            "TrafficSeparationSchemeAggregation",
        ),
        (
            400,
            &[41, 148],
            "TrafficSeparationScheme",
            "TrafficSeparationSchemeAggregation",
        ),
        (400, &[41], "DeepWaterRoute", "DeepWaterRouteAggregation"),
        (400, &[152], "TwoWayRoute", "TwoWayRouteAggregation"),
        (400, &[161, 162], "ArchipelagicSeaLane", "ASLAggregation"),
        (400, &[51, 85], "FairwaySystem", "FairwayAggregation"),
        (401, &[51], "FairwaySystem", "FairwayAggregation"),
        (400, &[85, 109], "RangeSystem", "RangeSystemAggregation"),
        (400, &[7, 7], "RangeSystem", "RangeSystemAggregation"),
        (401, &[75, 75], "RangeSystem", "RangeSystemAggregation"),
        (400, &[11, 98], "Bridge", "BridgeAggregation"),
    ] {
        let found = collection(class, members);
        let all = &found[members.len()];
        assert_eq!(&*all.name, name, "{members:?}");
        assert_eq!(given(all, "featureName.name"), Some("Sound"));
        let to: Vec<_> = links(&found, all)
            .into_iter()
            .map(|(association, role, _)| (association, role))
            .collect();
        assert_eq!(
            to,
            vec![(association, "theComponent"); members.len()],
            "{members:?}"
        );
    }
    // Land and rocks make no system.
    let found = collection(401, &[71, 153]);
    assert_eq!(&*found[2].name, "C_ASSO");
    assert!(found[2].links.iter().all(|l| l.association.is_none()));
}

/// SPEC-0312, criterion 4.
#[test]
fn a_span_has_a_bridge_over_it() {
    let found = read(vec![object(11, &[(VERCLR, "12"), (OBJNAM, "High")])]);
    let [span, bridge] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((&*span.name, &*bridge.name), ("SpanFixed", "Bridge"));
    assert_eq!(given(bridge, "featureName.name"), Some("High"));
    assert_eq!(given(span, "featureName.name"), None);
    assert_eq!(given(bridge, "verticalClearanceFixed"), None);
    assert_eq!(span.values.vertical_clearance, Value::Given(12.0));
    assert_eq!(bridge.values.vertical_clearance, Value::Absent);
    assert_eq!(
        links(&found, bridge),
        [("BridgeAggregation", "theComponent", "SpanFixed")]
    );
}

/// SPEC-0312, criterion 5.
#[test]
fn the_sectors_at_one_place_are_one_light() {
    let light =
        |node, colour, from, to| at(node, 75, &[(COLOUR, colour), (SECTR1, from), (SECTR2, to)]);
    let found = read(vec![
        light(1, "3", "0", "90"),
        light(1, "4", "90", "180"),
        light(2, "1", "0", "360"),
    ]);
    let names: Vec<_> = found.iter().map(|f| &*f.name).collect();
    assert_eq!(
        names,
        ["LightSectored", "MergedLightSector", "LightSectored"]
    );
    let colour = "sectorCharacteristics.lightSector.colour";
    let second = "sectorCharacteristics.lightSector[2].colour";
    assert_eq!(given(&found[0], colour), Some("3"));
    assert_eq!(given(&found[0], second), Some("4"));
    assert_eq!(found[1].written.len(), 3);
}

/// SPEC-0312, criterion 6.
#[test]
fn a_radar_wavelength_is_its_band_and_length() {
    let found = read(vec![object(103, &[(RADWAL, "0.03-X,0.10-S")])]);
    let path = |name| given(&found[0], name);
    assert_eq!(path("radarWaveLength.radarBand"), Some("X"));
    assert_eq!(path("radarWaveLength.waveLengthValue"), Some("0.03"));
    assert_eq!(path("radarWaveLength[2].radarBand"), Some("S"));
    assert_eq!(path("radarWaveLength[2].waveLengthValue"), Some("0.10"));
}

/// SPEC-0312, criterion 8: collections that hold each other, themselves or nothing.
#[test]
fn collections_that_go_round_are_read() {
    let ring = |members: &[u32]| {
        let mut all = object(400, &[]);
        all.links = members.iter().map(|&number| (number, 3)).collect();
        all
    };
    let found = read(vec![ring(&[2]), ring(&[1]), ring(&[3]), ring(&[9])]);
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|f| &*f.name == "C_AGGR"));
    // A long chain is followed only so far.
    let mut chain: Vec<_> = (2..40).map(|next| ring(&[next])).collect();
    chain.push(object(85, &[]));
    assert_eq!(read(chain).len(), 39);
}

/// SPEC-0312, criterion 1: without its phrase, a class keeps its own type.
#[test]
fn a_class_without_the_phrase_keeps_its_type() {
    let found = read(vec![object(73, &[]), object(27, &[]), object(1, &[])]);
    for feature in &found {
        for name in [
            "IslandGroup",
            "DiscolouredWater",
            "CollisionRegulationsLimit",
            "MarinePollutionRegulationsArea",
            "VesselTrafficServiceArea",
            "PilotageDistrict",
        ] {
            assert_ne!(&*feature.name, name);
        }
        assert_eq!(given(feature, "inDispute"), None);
    }
}

/// A collection of the features before it, each linked with the code given.
fn over(attributes: &[(u16, &'static str)], links: &[(u32, u8)]) -> Feature {
    let mut all = object(400, attributes);
    all.links = links.to_vec();
    all
}

/// SPEC-0312, criteria 3 and 8: nested collections are followed eight deep.
#[test]
fn nested_collections_are_followed_eight_deep() {
    for (collections, name) in [(9, "FairwaySystem"), (10, "C_AGGR")] {
        let mut chain: Vec<_> = (2..=collections)
            .map(|next| over(&[], &[(next, 3)]))
            .collect();
        chain.push(over(&[], &[(collections + 1, 3)]));
        chain.push(object(51, &[]));
        assert_eq!(&*read(chain)[0].name, name, "{collections}");
    }
}

/// SPEC-0312, criterion 3.
#[test]
fn what_a_system_takes_and_leaves() {
    // Lights alone range; with a fairway they are no association that the guidance converts.
    assert_eq!(&*collection(400, &[75, 75])[2].name, "RangeSystem");
    assert_eq!(&*collection(401, &[51, 75])[2].name, "C_ASSO");

    // A route that the IMO adopted says so; a fairway does not.
    const CATTSS: u16 = 67;
    for (member, cattss, adopted) in [
        (148, "1", Some("1")),
        (148, "2", None),
        (41, "1", Some("1")),
        (51, "1", None),
    ] {
        let found = read(vec![
            object(member, &[(CATTSS, cattss)]),
            over(&[], &[(1, 3)]),
        ]);
        assert_eq!(given(&found[1], "iMOAdopted"), adopted, "{member} {cattss}");
    }

    // A link that already says what it is stays so.
    let found = read(vec![
        object(51, &[]),
        object(17, &[]),
        over(&[], &[(1, 3), (2, 2)]),
    ]);
    let to = links(&found, &found[2]);
    assert_eq!(to[0].0, "FairwayAggregation");
    assert_ne!(to[1].0, "FairwayAggregation");
}

fn has(feature: &Charted, root: &str) -> bool {
    feature.attributes.iter().any(|a| match &a.code {
        Code::Name(name) => name.starts_with(root),
        Code::Number(_) => false,
    })
}

/// SPEC-0312, criterion 4: what the bridge takes of its span, and what the span keeps.
#[test]
fn a_bridge_and_its_span_divide_what_was_written() {
    let span = &[
        (OBJNAM, "Swing"),
        (86, "20270101"),
        (98, "20"),
        (133, "25000"),
        (182, "5"),
        (183, "30"),
        (185, "3"),
    ];
    let found = read(vec![object(11, span)]);
    let [span, bridge] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((&*span.name, &*bridge.name), ("SpanOpening", "Bridge"));
    assert_eq!(given(bridge, "openingBridge"), Some("1"));
    assert_eq!(given(bridge, "featureName.name"), Some("Swing"));
    assert_eq!(bridge.values.scale_minimum, span.values.scale_minimum);
    assert_ne!(bridge.values.scale_minimum, Value::Absent);
    // The clearances are typed values of the span; the rest goes to the bridge.
    assert_ne!(span.values.horizontal_clearance, Value::Absent);
    assert_eq!(bridge.values.horizontal_clearance, Value::Absent);
    assert!(has(span, "fixedDateRange"));
    assert!(has(bridge, "fixedDateRange"));
    assert!(!has(span, "featureName"));
    // A fixed span makes no opening bridge.
    let found = read(vec![object(11, &[(VERCLR, "12")])]);
    assert_eq!(given(&found[1], "openingBridge"), None);
}

/// SPEC-0312, criteria 3 and 4: a bridge that the cell has is the one over its spans.
#[test]
fn a_collection_of_spans_is_their_bridge() {
    let found = read(vec![
        object(11, &[(OBJNAM, "Swing"), (182, "5"), (183, "30")]),
        over(&[(OBJNAM, "Sound")], &[(1, 3)]),
    ]);
    let [span, bridge] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((&*span.name, &*bridge.name), ("SpanOpening", "Bridge"));
    assert_eq!(given(bridge, "openingBridge"), Some("1"));
    let names: Vec<_> = bridge
        .attributes
        .iter()
        .filter(|a| a.code == Code::Name("featureName.name".into()))
        .map(|a| a.text.as_str())
        .collect();
    assert_eq!(names, ["Sound"]);
}

/// SPEC-0312, criterion 5: one group of sectors for each rhythm.
#[test]
fn sectors_of_two_rhythms_are_two_groups() {
    const SIGPER: u16 = 142;
    let light = |colour, period| {
        at(
            1,
            75,
            &[
                (COLOUR, colour),
                (SECTR1, "0"),
                (SECTR2, "90"),
                (SIGPER, period),
            ],
        )
    };
    let found = read(vec![light("3", "5"), light("4", "6"), light("1", "5")]);
    let of = |path| given(&found[0], path);
    assert_eq!(of("sectorCharacteristics.signalPeriod"), Some("5"));
    assert_eq!(of("sectorCharacteristics[2].signalPeriod"), Some("6"));
    assert_eq!(of("sectorCharacteristics.lightSector.colour"), Some("3"));
    assert_eq!(of("sectorCharacteristics.lightSector[2].colour"), Some("1"));
    assert_eq!(of("sectorCharacteristics[2].lightSector.colour"), Some("4"));
}

/// SPEC-0312, criterion 6: half a wavelength is not written.
#[test]
fn a_radar_wavelength_needs_its_length_and_band() {
    let found = read(vec![object(103, &[(RADWAL, "x-X,0.03-")])]);
    assert!(!has(&found[0], "radarWaveLength"));
}

/// SPEC-0312, criterion 2.
#[test]
fn a_physical_ais_aid_is_there_when_what_carries_it_is() {
    let note = "Automatic Identification System (AIS) aid to navigation";
    let found = read(vec![at(
        1,
        17,
        &[(INFORM, note), (86, "20270101"), (133, "22000")],
    )]);
    let [buoy, aid] = &found[..] else {
        panic!("{found:?}");
    };
    assert_ne!(aid.values.scale_minimum, Value::Absent);
    assert_eq!(aid.values.scale_minimum, buoy.values.scale_minimum);
    assert_eq!(given(aid, "fixedDateRange.dateStart"), Some("20270101"));
}

/// SPEC-0312, criterion 5: one light says one thing, so lights that differ stay apart.
#[test]
fn lights_that_differ_besides_their_sectors_stay_apart() {
    for (number, one, other) in [(133, "20000", "90000"), (86, "20270101", "20270601")] {
        let light = |colour, value| {
            at(
                1,
                75,
                &[
                    (COLOUR, colour),
                    (SECTR1, "0"),
                    (SECTR2, "90"),
                    (number, value),
                ],
            )
        };
        let found = read(vec![light("3", one), light("4", other)]);
        let names: Vec<_> = found.iter().map(|f| &*f.name).collect();
        assert_eq!(names, ["LightSectored", "LightSectored"], "{number}");
    }
}

/// SPEC-0312, criterion 5: a collection of one sector leads to the light that charts it.
#[test]
fn a_collection_of_a_merged_sector_leads_to_the_light() {
    let light = |colour| at(1, 75, &[(COLOUR, colour), (SECTR1, "0"), (SECTR2, "90")]);
    let found = read(vec![
        light("3"),
        light("4"),
        object(85, &[]),
        over(&[], &[(2, 3), (3, 3)]),
    ]);
    assert_eq!(&*found[1].name, "MergedLightSector");
    let to = links(&found, &found[3]);
    assert_eq!(to.len(), 2);
    assert_eq!(to[0].2, "LightSectored");
}
