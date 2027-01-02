//! SPEC-0201, criteria 1 to 6, on cells built here.

use chart::model::{Class, Code, EdgeUse, FeatureId, Geometry, Value};

use super::*;
use crate::s57::Unsupported;
use crate::s57::tests::build::{file, record};
use crate::s57::{Damage, Refusal};

mod updates;

const FE: u8 = 0x1e;
const UT: u8 = 0x1f;

const POINT: u8 = 110;
const MULTI: u8 = 115;
const CURVE: u8 = 120;
const COMPOSITE: u8 = 125;
const SURFACE: u8 = 130;
const FEATURE: u8 = 100;
const INFORMATION: u8 = 150;

/// The bytes of one field: numbers little-endian, text with its terminator.
#[derive(Default)]
struct F(Vec<u8>);

impl F {
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn i32(mut self, v: i32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f64(mut self, v: f64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn text(mut self, v: &str) -> Self {
        self.0.extend(v.as_bytes());
        self.0.push(UT);
        self
    }
    fn raw(mut self, v: &[u8]) -> Self {
        self.0.extend(v);
        self
    }
}

type Fields = Vec<(&'static str, Vec<u8>)>;

fn data(fields: &Fields) -> Vec<u8> {
    let terminated: Vec<(&str, Vec<u8>)> = fields
        .iter()
        .map(|(tag, bytes)| (*tag, [bytes.as_slice(), &[FE]].concat()))
        .collect();
    let borrowed: Vec<(&str, &[u8])> = terminated
        .iter()
        .map(|(tag, bytes)| (*tag, bytes.as_slice()))
        .collect();
    record(b'D', &borrowed)
}

/// A dataset under construction. Latitudes and longitudes are in units of 1e-7 degrees.
pub(crate) struct Built {
    product: &'static str,
    pub(crate) edition: &'static str,
    datum: &'static str,
    counts: [u32; 7],
    records: Vec<Fields>,
    features: Vec<&'static str>,
    attributes: Vec<&'static str>,
    informations: Vec<&'static str>,
    associations: Vec<&'static str>,
    roles: Vec<&'static str>,
}

/// One attribute: its name, its index among its name, its parent's place (from 1) and its value.
type A = (&'static str, u16, u16, &'static str);

fn index_of(list: &mut Vec<&'static str>, name: &'static str) -> u16 {
    let at = list.iter().position(|n| *n == name).unwrap_or_else(|| {
        list.push(name);
        list.len() - 1
    });
    u16::try_from(at + 1).unwrap()
}

impl Built {
    pub(crate) fn new() -> Self {
        Self {
            product: "INT.IHO.S-101.2.0",
            edition: "3.2",
            datum: "23",
            counts: [0; 7],
            records: Vec::new(),
            features: Vec::new(),
            attributes: Vec::new(),
            informations: Vec::new(),
            associations: Vec::new(),
            roles: Vec::new(),
        }
    }

    fn attr(&mut self, list: &[A]) -> Vec<u8> {
        list.iter()
            .fold(F::default(), |f, &(name, index, parent, value)| {
                f.u16(index_of(&mut self.attributes, name))
                    .u16(index)
                    .u16(parent)
                    .u8(1)
                    .text(value)
            })
            .0
    }

    fn point(&mut self, id: u32, lat: i32, lon: i32) {
        self.counts[1] += 1;
        self.records.push(vec![
            ("PRID", F::default().u8(POINT).u32(id).u16(1).u8(1).0),
            ("C2IT", F::default().i32(lat).i32(lon).0),
        ]);
    }

    fn soundings(&mut self, id: u32, list: &[(i32, i32, i32)]) {
        self.counts[2] += 1;
        let tuples = list
            .iter()
            .fold(F::default().u8(1), |f, &(y, x, z)| f.i32(y).i32(x).i32(z));
        self.records.push(vec![
            ("MRID", F::default().u8(MULTI).u32(id).u16(1).u8(1).0),
            ("C3IL", tuples.0),
        ]);
    }

    fn curve(&mut self, id: u32, ends: (u32, u32), along: &[(i32, i32)]) {
        self.counts[3] += 1;
        let tuples = along
            .iter()
            .fold(F::default(), |f, &(y, x)| f.i32(y).i32(x));
        let ptas = F::default()
            .u8(POINT)
            .u32(ends.0)
            .u8(1)
            .u8(POINT)
            .u32(ends.1)
            .u8(2);
        self.records.push(vec![
            ("CRID", F::default().u8(CURVE).u32(id).u16(1).u8(1).0),
            ("PTAS", ptas.0),
            ("SEGH", F::default().u8(4).0),
            ("C2IL", tuples.0),
        ]);
    }

    fn composite(&mut self, id: u32, parts: &[(u8, u32, u8)]) {
        self.counts[4] += 1;
        let cuco = parts.iter().fold(F::default(), |f, &(kind, part, way)| {
            f.u8(kind).u32(part).u8(way)
        });
        self.records.push(vec![
            ("CCID", F::default().u8(COMPOSITE).u32(id).u16(1).u8(1).0),
            ("CUCO", cuco.0),
        ]);
    }

    /// Rings as (kind, curve, orientation, usage).
    fn surface(&mut self, id: u32, rings: &[(u8, u32, u8, u8)]) {
        self.counts[5] += 1;
        let rias = rings
            .iter()
            .fold(F::default(), |f, &(kind, curve, way, usage)| {
                f.u8(kind).u32(curve).u8(way).u8(usage).u8(1)
            });
        self.records.push(vec![
            ("SRID", F::default().u8(SURFACE).u32(id).u16(1).u8(1).0),
            ("RIAS", rias.0),
        ]);
    }

    fn information(&mut self, id: u32, class: &'static str, attributes: &[A]) {
        self.counts[0] += 1;
        let code = index_of(&mut self.informations, class);
        let attr = self.attr(attributes);
        self.records.push(vec![
            (
                "IRID",
                F::default()
                    .u8(INFORMATION)
                    .u32(id)
                    .u16(code)
                    .u16(1)
                    .u8(1)
                    .0,
            ),
            ("ATTR", attr),
        ]);
    }

    /// Adds a field to the record written last.
    fn add(&mut self, tag: &'static str, bytes: Vec<u8>) {
        self.records.last_mut().unwrap().push((tag, bytes));
    }

    fn inas(&mut self, id: u32) {
        let association = index_of(&mut self.associations, "SpatialAssociation");
        let role = index_of(&mut self.roles, "theQualityInformation");
        let bytes = F::default()
            .u8(INFORMATION)
            .u32(id)
            .u16(association)
            .u16(role)
            .u8(1);
        self.add("INAS", bytes.0);
    }

    /// A feature whose spatial records are (kind, id, orientation).
    pub(crate) fn feature(
        &mut self,
        id: u32,
        class: &'static str,
        attributes: &[A],
        spatial: &[(u8, u32, u8)],
    ) {
        self.counts[6] += 1;
        let code = index_of(&mut self.features, class);
        let attr = self.attr(attributes);
        let mut fields = vec![
            (
                "FRID",
                F::default().u8(FEATURE).u32(id).u16(code).u16(1).u8(1).0,
            ),
            ("FOID", F::default().u16(550).u32(id).u16(1).0),
        ];
        if !attributes.is_empty() {
            fields.push(("ATTR", attr));
        }
        if !spatial.is_empty() {
            let spas = spatial.iter().fold(F::default(), |f, &(kind, at, way)| {
                f.u8(kind).u32(at).u8(way).u32(u32::MAX).u32(u32::MAX).u8(1)
            });
            fields.push(("SPAS", spas.0));
        }
        self.records.push(fields);
    }

    fn fasc(&mut self, to: u32, association: &'static str, role: &'static str) {
        let association = index_of(&mut self.associations, association);
        let role = index_of(&mut self.roles, role);
        let bytes = F::default()
            .u8(FEATURE)
            .u32(to)
            .u16(association)
            .u16(role)
            .u8(1);
        self.add("FASC", bytes.0);
    }

    fn mask(&mut self, curve: u32, indicator: u8) {
        let bytes = F::default().u8(CURVE).u32(curve).u8(indicator).u8(1);
        self.add("MASK", bytes.0);
    }

    fn codes(list: &[&str]) -> Vec<u8> {
        (1u16..)
            .zip(list)
            .fold(F::default(), |f, (code, name)| f.text(name).u16(code))
            .0
    }

    fn general(&self) -> Fields {
        let dsid = F::default()
            .u8(10)
            .u32(1)
            .text("S-100 Part 10a")
            .text("5.2.0")
            .text(self.product)
            .text("2.0")
            .text("1")
            .text("101XX00TEST1.000")
            .text("A test")
            .raw(b"20260315")
            .text("EN")
            .text("")
            .text(self.edition)
            .u8(14);
        let dssi = [0.0, 0.0, 0.0]
            .iter()
            .fold(F::default(), |f, &v| f.f64(v))
            .u32(10_000_000)
            .u32(10_000_000)
            .u32(100);
        let dssi = self.counts.iter().fold(dssi, |f, &n| f.u32(n));
        let mut fields = vec![("DSID", dsid.0), ("DSSI", dssi.0)];
        for (tag, list) in [
            ("ATCS", &self.attributes),
            ("ITCS", &self.informations),
            ("FTCS", &self.features),
            ("IACS", &self.associations),
            ("FACS", &self.associations),
            ("ARCS", &self.roles),
        ] {
            if !list.is_empty() {
                fields.push((tag, Self::codes(list)));
            }
        }
        fields
    }

    fn crs(&self) -> Fields {
        let header = |index, kind, axes, name: &str, id: &str, source| {
            F::default()
                .u8(index)
                .u8(kind)
                .u8(axes)
                .text(name)
                .text(id)
                .u8(source)
                .text("")
                .0
        };
        vec![
            ("CSID", F::default().u8(15).u32(1).u8(2).0),
            ("CRSH", header(1, 1, 1, "WGS84", "4326", 2)),
            ("CRSH", header(2, 5, 3, "Depth", "", 255)),
            (
                "VDAT",
                F::default()
                    .text("lowest astronomical tide")
                    .text(self.datum)
                    .u8(2)
                    .text("")
                    .0,
            ),
        ]
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut records = vec![data(&self.general()), data(&self.crs())];
        records.extend(self.records.iter().map(data));
        file(&records)
    }

    fn read(&self) -> Result<Read, Refusal> {
        read_cell(&self.bytes(), None, &[])
    }
}

/// Four corners of a square and the curves along its sides: points 1 to 4, curves 1 to 4.
fn square(built: &mut Built) {
    let corners = [(0, 0), (0, 100), (100, 100), (100, 0)];
    for (id, (y, x)) in (1..).zip(corners) {
        built.point(id, y, x);
    }
    for id in 1..=4 {
        let next = id % 4 + 1;
        let (from, to) = (corners[id as usize - 1], corners[next as usize - 1]);
        built.curve(id, (id, next), &[from, to]);
    }
}

fn used(edge: usize, reversed: bool) -> EdgeUse {
    EdgeUse {
        edge,
        reversed,
        data_limit: false,
        masked: false,
    }
}

#[test]
fn points_curves_surfaces_and_soundings_are_held() {
    let mut built = Built::new();
    square(&mut built);
    // A hole, out and back, and a composite curve of two sides of the square.
    built.point(5, 10, 10);
    built.curve(5, (5, 5), &[(10, 10), (10, 20), (20, 20), (10, 10)]);
    built.composite(1, &[(CURVE, 1, 1), (CURVE, 2, 1)]);
    built.composite(2, &[(COMPOSITE, 1, 2)]);
    built.soundings(1, &[(50, 50, 1234), (60, 60, -50)]);
    built.composite(3, &[(COMPOSITE, 1, 1), (CURVE, 3, 1), (CURVE, 4, 1)]);
    built.surface(1, &[(COMPOSITE, 3, 1, 1), (CURVE, 5, 2, 2)]);
    built.feature(1, "DepthArea", &[], &[(SURFACE, 1, 1)]);
    built.mask(2, 1);
    built.mask(3, 2);
    built.feature(2, "Coastline", &[], &[(COMPOSITE, 2, 1)]);
    built.feature(3, "Sounding", &[], &[(MULTI, 1, 255)]);
    built.feature(4, "Pile", &[], &[(POINT, 5, 255)]);
    built.feature(5, "FairwaySystem", &[], &[]);
    let cell = built.read().unwrap().cell;

    assert_eq!(cell.nodes()[1].position.longitude_degrees(), 1e-5);
    assert_eq!(cell.edges()[4].between.len(), 2);
    let Geometry::Area { outer, holes } = &cell.features()[0].geometry else {
        panic!("not an area");
    };
    let limit = EdgeUse {
        data_limit: true,
        ..used(1, false)
    };
    let masked = EdgeUse {
        masked: true,
        ..used(2, false)
    };
    assert_eq!(outer, &[used(0, false), limit, masked, used(3, false)]);
    assert_eq!(holes, &[vec![used(4, true)]]);
    assert_eq!(
        cell.features()[1].geometry,
        Geometry::Lines(vec![vec![used(1, true), used(0, true)]])
    );
    assert_eq!(cell.features()[2].geometry, Geometry::Soundings(vec![0]));
    let depths: Vec<f64> = cell.sounding_groups()[0]
        .soundings
        .iter()
        .map(|s| s.depth)
        .collect();
    assert_eq!(depths, [12.34, -0.5]);
    assert_eq!(cell.features()[3].geometry, Geometry::Point(4));
    assert_eq!(cell.features()[4].geometry, Geometry::None);
}

#[test]
fn each_class_is_known_by_its_old_and_new_names() {
    let pairs = [
        ("DepthArea", Class::DepthArea),
        ("DredgedArea", Class::DredgedArea),
        ("DepthContour", Class::DepthContour),
        ("Sounding", Class::Soundings),
        ("LandArea", Class::Land),
        ("Coastline", Class::Coastline),
        ("UnderwaterAwashRock", Class::UnderwaterRock),
        ("Wreck", Class::Wreck),
        ("Obstruction", Class::Obstruction),
        ("FoulGround", Class::Obstruction),
        ("ShorelineConstruction", Class::ShorelineConstruction),
        ("Pontoon", Class::Pontoon),
        ("FloatingDock", Class::FloatingDock),
        ("Hulk", Class::Hulk),
        ("PylonBridgeSupport", Class::Pylon),
        ("Dam", Class::Dam),
        ("Dyke", Class::Dyke),
        ("Causeway", Class::Causeway),
        ("Gate", Class::Gate),
        ("LockBasin", Class::LockBasin),
        ("MooringWarpingFacility", Class::MooringFacility),
        ("MooringBuoy", Class::MooringFacility),
        ("Dolphin", Class::MooringFacility),
        ("Bollard", Class::MooringFacility),
        ("OffshorePlatform", Class::OffshorePlatform),
        ("FishingFacility", Class::FishingFacility),
        ("Pile", Class::Pile),
        ("MarineFarmCulture", Class::MarineFarm),
        ("OilBarrier", Class::OilBarrier),
        ("LogPond", Class::LogPond),
        ("Bridge", Class::Bridge),
        ("SpanFixed", Class::Bridge),
        ("SpanOpening", Class::Bridge),
        ("CableOverhead", Class::OverheadCable),
        ("PipelineOverhead", Class::OverheadPipe),
        ("Conveyor", Class::Conveyor),
        ("BuoyLateral", Class::LateralBuoy),
        ("LateralBuoy", Class::LateralBuoy),
        ("BuoyCardinal", Class::CardinalBuoy),
        ("CardinalBuoy", Class::CardinalBuoy),
        ("BuoyIsolatedDanger", Class::IsolatedDangerBuoy),
        ("IsolatedDangerBuoy", Class::IsolatedDangerBuoy),
        ("BuoySafeWater", Class::SafeWaterBuoy),
        ("SafeWaterBuoy", Class::SafeWaterBuoy),
        ("BuoySpecialPurposeGeneral", Class::SpecialBuoy),
        ("SpecialPurposeGeneralBuoy", Class::SpecialBuoy),
        ("BeaconLateral", Class::LateralBeacon),
        ("LateralBeacon", Class::LateralBeacon),
        ("BeaconCardinal", Class::CardinalBeacon),
        ("CardinalBeacon", Class::CardinalBeacon),
        ("BeaconIsolatedDanger", Class::IsolatedDangerBeacon),
        ("IsolatedDangerBeacon", Class::IsolatedDangerBeacon),
        ("BeaconSafeWater", Class::SafeWaterBeacon),
        ("SafeWaterBeacon", Class::SafeWaterBeacon),
        ("BeaconSpecialPurposeGeneral", Class::SpecialBeacon),
        ("SpecialPurposeGeneralBeacon", Class::SpecialBeacon),
        ("LightFloat", Class::LightFloat),
        ("LightVessel", Class::LightVessel),
        ("LightAllAround", Class::Light),
        ("LightSectored", Class::Light),
        ("LightAirObstruction", Class::Light),
        ("LightFogDetector", Class::Light),
        ("Daymark", Class::Daymark),
        ("Topmark", Class::Topmark),
        ("RestrictedArea", Class::RestrictedArea),
        ("RestrictedAreaNavigational", Class::RestrictedArea),
        ("RestrictedAreaRegulatory", Class::RestrictedArea),
        ("AnchorageArea", Class::AnchorageArea),
        ("CableSubmarine", Class::SubmarineCable),
        ("CableArea", Class::CableArea),
        ("PipelineSubmarineOnLand", Class::SubmarinePipeline),
        ("SubmarinePipelineArea", Class::PipelineArea),
        ("MilitaryPracticeArea", Class::MilitaryPracticeArea),
        ("CautionArea", Class::CautionArea),
        ("PrecautionaryArea", Class::PrecautionaryArea),
        ("Fairway", Class::Fairway),
        ("DeepWaterRouteCentreline", Class::DeepWaterRouteCentreline),
        ("DeepWaterRoutePart", Class::DeepWaterRoutePart),
        ("TwoWayRoutePart", Class::TwoWayRoutePart),
        // SPEC-0230, criterion 1.
        ("WaterTurbulence", Class::WaterTurbulence),
        ("RecommendedTrack", Class::RecommendedTrack),
        ("RecommendedRouteCentreline", Class::RecommendedCentreline),
        ("NavigationLine", Class::NavigationLine),
        ("TrafficSeparationSchemeLanePart", Class::TrafficLane),
        (
            "TrafficSeparationSchemeRoundabout",
            Class::TrafficRoundabout,
        ),
        ("TrafficSeparationSchemeCrossing", Class::TrafficCrossing),
        ("TrafficSeparationSchemeBoundary", Class::TrafficBoundary),
        ("SeparationZoneOrLine", Class::TrafficSeparationZone),
        ("TrafficSeparationZone", Class::TrafficSeparationZone),
        ("InshoreTrafficZone", Class::InshoreTrafficZone),
        ("DataCoverage", Class::Coverage),
        ("QualityOfBathymetricData", Class::DataQuality),
        ("UnsurveyedArea", Class::UnsurveyedArea),
        ("SoundingDatum", Class::SoundingDatumArea),
        ("VerticalDatumOfData", Class::VerticalDatumArea),
        ("NavigationalSystemOfMarks", Class::BuoyageSystem),
        ("LocalDirectionOfBuoyage", Class::LocalDirectionOfBuoyage),
        ("SomethingNew", Class::Other),
    ];
    let mut built = Built::new();
    for (id, (name, _)) in (1..).zip(pairs) {
        built.feature(id, name, &[], &[]);
    }
    let cell = built.read().unwrap().cell;
    for (feature, (name, class)) in cell.features().iter().zip(pairs) {
        assert_eq!(feature.class, class, "{name}");
        assert_eq!(feature.source, Code::Name(name.into()));
    }
}

fn text_of<'a>(feature: &'a chart::model::Feature, path: &str) -> Option<&'a str> {
    feature
        .attributes
        .iter()
        .find(|a| a.code == Code::Name(path.into()))
        .map(|a| a.text.as_str())
}

#[test]
fn attributes_fill_the_typed_values_and_keep_their_paths() {
    let mut built = Built::new();
    built.feature(
        1,
        "SpanOpening",
        &[
            ("verticalClearanceClosed", 1, 0, ""),
            ("verticalClearanceValue", 1, 1, "4.5"),
            ("verticalClearanceOpen", 1, 0, ""),
            ("verticalClearanceValue", 1, 3, "20"),
            ("verticalClearanceFixed", 1, 0, ""),
            ("verticalClearanceValue", 1, 5, "12"),
            ("horizontalClearanceFixed", 1, 0, ""),
            ("horizontalClearanceValue", 1, 7, "30"),
            ("featureName", 1, 0, ""),
            ("name", 1, 9, "First"),
            ("featureName", 2, 0, ""),
            ("name", 1, 11, "Second"),
        ],
        &[],
    );
    built.feature(
        2,
        "Wreck",
        &[
            ("valueOfSounding", 1, 0, "3.2"),
            ("waterLevelEffect", 1, 0, "3"),
            ("qualityOfVerticalMeasurement", 1, 0, "1"),
            ("qualityOfVerticalMeasurement", 2, 0, "4"),
            ("expositionOfSounding", 1, 0, "2"),
            ("verticalUncertainty", 1, 0, ""),
            ("uncertaintyFixed", 1, 6, "0.3"),
            ("horizontalPositionUncertainty", 1, 0, ""),
            ("uncertaintyFixed", 1, 8, "5"),
            ("scaleMinimum", 1, 0, "22000"),
            ("defaultClearanceDepth", 1, 0, "9"),
        ],
        &[],
    );
    built.feature(
        3,
        "QualityOfBathymetricData",
        &[
            ("zoneOfConfidence", 1, 0, ""),
            ("categoryOfZoneOfConfidenceInData", 1, 1, "2"),
            ("zoneOfConfidence", 2, 0, ""),
            ("categoryOfZoneOfConfidenceInData", 1, 3, "4"),
            ("depthRangeMinimumValue", 1, 0, "nan"),
        ],
        &[],
    );
    built.feature(
        4,
        "DepthArea",
        &[
            ("depthRangeMinimumValue", 1, 0, "2"),
            ("depthRangeMaximumValue", 1, 0, ""),
        ],
        &[],
    );
    built.feature(5, "DataCoverage", &[], &[]);
    let read = built.read().unwrap();
    let features = read.cell.features();
    let span = &features[0];
    assert_eq!(span.values.closed_clearance, Value::Given(4.5));
    assert_eq!(span.values.open_clearance, Value::Given(20.0));
    assert_eq!(span.values.vertical_clearance, Value::Given(12.0));
    assert_eq!(span.values.horizontal_clearance, Value::Given(30.0));
    assert_eq!(text_of(span, "featureName.name"), Some("First"));
    assert_eq!(text_of(span, "featureName[2].name"), Some("Second"));
    let wreck = &features[1];
    assert_eq!(wreck.values.sounding_depth, Value::Given(3.2));
    assert_eq!(wreck.values.water_level, Value::Given(3));
    assert_eq!(wreck.values.sounding_quality, Value::Given(vec![1, 4]));
    assert_eq!(wreck.values.exposition, Value::Given(2));
    assert_eq!(wreck.values.sounding_accuracy, Value::Given(0.3));
    assert_eq!(wreck.values.position_accuracy, Value::Given(5.0));
    assert_eq!(wreck.values.scale_minimum, Value::Given(22_000));
    assert_eq!(text_of(wreck, "defaultClearanceDepth"), Some("9"));
    assert_eq!(features[2].values.zone_of_confidence, Value::Given(4));
    assert_eq!(features[2].values.depth_from, Value::Unknown);
    assert_eq!(features[3].values.depth_from, Value::Given(2.0));
    assert_eq!(features[3].values.depth_to, Value::Unknown);
    assert_eq!(features[4].values.coverage_category, Value::Given(1));
    assert_eq!(read.warnings.len(), 1);
}

#[test]
fn quality_links_and_header_are_read() {
    let mut built = Built::new();
    built.information(
        1,
        "SpatialQuality",
        &[
            ("qualityOfHorizontalMeasurement", 1, 0, "4"),
            ("horizontalPositionUncertainty", 1, 0, ""),
            ("uncertaintyFixed", 1, 2, "25"),
        ],
    );
    built.point(1, 0, 0);
    built.inas(1);
    built.feature(1, "Landmark", &[], &[(POINT, 1, 255)]);
    built.fasc(2, "StructureEquipment", "theEquipment");
    built.fasc(9, "TextAssociation", "theCartographicText");
    built.feature(2, "Daymark", &[], &[(POINT, 1, 255)]);
    built.fasc(1, "StructureEquipment", "theStructure");
    // The names of the roles before S-101 2.0.
    built.fasc(1, "StructureEquipment", "supports");
    built.fasc(1, "RangeSystemAggregation", "consistsOf");
    built.feature(
        3,
        "DataCoverage",
        &[("optimumDisplayScale", 1, 0, "45000")],
        &[],
    );
    built.feature(
        4,
        "DataCoverage",
        &[("optimumDisplayScale", 1, 0, "22000")],
        &[],
    );
    let read = built.read().unwrap();
    let cell = &read.cell;
    assert_eq!(cell.nodes()[0].quality.position, Value::Given(4));
    assert_eq!(cell.nodes()[0].quality.accuracy, Value::Given(25.0));
    let id = |number| FeatureId {
        agency: 550,
        number,
        subdivision: 1,
    };
    // The link to a feature that is not there is left out and warned of.
    assert_eq!(cell.features()[0].links.len(), 1);
    assert_eq!(cell.features()[0].links[0].target, id(2));
    let said = |feature: usize| -> Vec<_> {
        cell.features()[feature]
            .links
            .iter()
            .map(|l| (l.association.as_deref(), l.role.as_deref()))
            .collect()
    };
    let equipment = (Some("StructureEquipment"), Some("theEquipment"));
    assert_eq!(said(0), [equipment]);
    assert_eq!(
        said(1),
        [
            (Some("StructureEquipment"), Some("theStructure")),
            equipment,
            (Some("RangeSystemAggregation"), Some("theComponent")),
        ]
    );
    assert_eq!(read.warnings.len(), 1);
    let header = cell.header();
    assert_eq!(header.name, "101XX00TEST1");
    assert_eq!((header.edition, header.update), (3, 2));
    assert_eq!(header.issued, (2026, 3, 15));
    assert_eq!(header.sounding_datum, Value::Given(23));
    assert_eq!(header.vertical_datum, Value::Absent);
    assert_eq!(header.usage, Value::Absent);
    assert_eq!(header.scale, Value::Given(22_000));
}

/// Some IHO test cells declare fewer records than they hold.
#[test]
fn more_records_than_declared_are_read_with_a_warning() {
    let mut built = Built::new();
    built.feature(1, "Coastline", &[], &[]);
    built.counts[6] = 0;
    let read = built.read().unwrap();
    assert_eq!(read.cell.features().len(), 1);
    assert_eq!(read.warnings.len(), 1);
}

fn refused(change: impl FnOnce(&mut Built)) -> Refusal {
    let mut built = Built::new();
    square(&mut built);
    change(&mut built);
    built.read().unwrap_err()
}

fn damage(change: impl FnOnce(&mut Built)) -> Damage {
    match refused(change) {
        Refusal::Damaged { damage, .. } => damage,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_reason_for_refusal_is_given() {
    assert_eq!(
        refused(|b| b.product = "INT.IHO.S-102.2.0"),
        Refusal::Unsupported(Unsupported::Product)
    );
    assert_eq!(
        refused(|b| b.product = "INT.IHO.S-101.3.0"),
        Refusal::Unsupported(Unsupported::Edition)
    );
    assert_eq!(damage(|b| b.counts[1] += 1), Damage::Counts);
    assert_eq!(
        damage(|b| b.feature(1, "Coastline", &[], &[(CURVE, 99, 1)])),
        Damage::Pointer
    );
    // A curve that does not begin on its point.
    assert_eq!(
        damage(|b| b.curve(9, (1, 2), &[(5, 5), (0, 100)])),
        Damage::EndNode
    );
    assert_eq!(
        damage(|b| b.composite(1, &[(COMPOSITE, 1, 1)])),
        Damage::Pointer
    );
    assert_eq!(
        damage(|b| {
            b.surface(1, &[(CURVE, 1, 1, 1), (CURVE, 3, 1, 1)]);
            b.feature(1, "LandArea", &[], &[(SURFACE, 1, 1)]);
        }),
        Damage::Ring
    );
    assert_eq!(
        damage(|b| {
            const NEST: [A; 18] = {
                let mut list = [("complex", 1, 0, ""); 18];
                let mut at = 1;
                while at < 18 {
                    list[at].2 = at as u16;
                    at += 1;
                }
                list
            };
            b.feature(1, "LandArea", &NEST, &[]);
        }),
        Damage::Field
    );
    assert_eq!(
        read_cell(&Built::new().bytes(), Some(1), &[]),
        Err(Refusal::Checksum)
    );
    // The size is checked first, and a file of just the most bytes is read.
    let most = crate::s57::MAX_BYTES;
    assert_eq!(
        read_cell(&vec![b'0'; most + 1], Some(1), &[]),
        Err(Refusal::TooLarge)
    );
    assert_eq!(
        read_cell(&vec![b'0'; most], Some(1), &[]),
        Err(Refusal::Checksum)
    );
}

#[test]
fn another_datum_and_another_curve_are_not_read() {
    let mut built = Built::new();
    square(&mut built);
    let change = |from: &[u8], to: &[u8]| {
        let mut bytes = built.bytes();
        let at = bytes.windows(from.len()).position(|w| w == from).unwrap();
        bytes[at..at + to.len()].copy_from_slice(to);
        read_cell(&bytes, None, &[])
    };
    assert_eq!(
        change(b"WGS84\x1f4326", b"NAD27\x1f4267"),
        Err(Refusal::Unsupported(Unsupported::Datum))
    );
    // The first segment header: its interpolation, then the field terminator, then coordinates.
    let segment = [4, FE, 0, 0, 0, 0];
    assert_eq!(
        change(&segment, &[7, FE, 0, 0, 0, 0]),
        Err(Refusal::Unsupported(Unsupported::Interpolation))
    );
}

#[test]
fn cut_and_changed_files_do_not_panic() {
    let mut built = Built::new();
    square(&mut built);
    built.composite(1, &(1..=4).map(|c| (CURVE, c, 1)).collect::<Vec<_>>());
    built.surface(1, &[(COMPOSITE, 1, 1, 1)]);
    built.feature(
        1,
        "LandArea",
        &[("featureName", 1, 0, "")],
        &[(SURFACE, 1, 1)],
    );
    let bytes = built.bytes();
    for end in 0..bytes.len() {
        let _ = read_cell(&bytes[..end], None, &[]);
    }
    for at in 0..bytes.len() {
        for value in [0, 1, 0x1f, 0x7f, 0xff] {
            let mut changed = bytes.clone();
            changed[at] = value;
            let _ = read_cell(&changed, None, &[]);
        }
    }
}

#[test]
fn the_other_typed_values_are_filled_and_the_least_clearance_counts() {
    let mut built = Built::new();
    built.feature(
        1,
        "CableOverhead",
        &[
            ("valueOfDepthContour", 1, 0, "5"),
            ("verticalDatum", 1, 0, "3"),
            ("verticalClearanceSafe", 1, 0, ""),
            ("verticalClearanceValue", 1, 3, "14"),
            ("horizontalClearanceFixed", 1, 0, ""),
            ("horizontalClearanceValue", 1, 5, "30"),
            ("horizontalClearanceOpen", 1, 0, ""),
            ("horizontalClearanceValue", 1, 7, "20"),
        ],
        &[],
    );
    let read = built.read().unwrap();
    let values = &read.cell.features()[0].values;
    assert_eq!(values.contour_depth, Value::Given(5.0));
    assert_eq!(values.vertical_datum, Value::Given(3));
    assert_eq!(values.safe_clearance, Value::Given(14.0));
    assert_eq!(values.horizontal_clearance, Value::Given(20.0));
    assert!(read.warnings.is_empty());
}

#[test]
fn a_feature_has_one_point_or_one_surface() {
    assert_eq!(
        damage(|b| b.feature(1, "Pile", &[], &[(POINT, 1, 255), (POINT, 2, 255)])),
        Damage::Pointer
    );
    assert_eq!(
        damage(|b| {
            b.composite(1, &(1..=4).map(|c| (CURVE, c, 1)).collect::<Vec<_>>());
            b.surface(1, &[(COMPOSITE, 1, 1, 1)]);
            b.feature(1, "LandArea", &[], &[(SURFACE, 1, 1), (SURFACE, 1, 1)]);
        }),
        Damage::Pointer
    );
}

#[test]
fn a_record_may_be_numbered_and_names_and_ends_are_bounded() {
    let mut built = Built::new();
    built.point(1, 0, 0);
    built.records[0].insert(0, ("0001", F::default().u32(1).0));
    assert!(built.read().is_ok());
    let longest: &'static str = "n".repeat(128).leak();
    let mut built = Built::new();
    built.feature(1, longest, &[], &[]);
    assert!(built.read().is_ok());
    // A point named as both ends and another as the end.
    assert_eq!(
        damage(|b| {
            b.curve(9, (1, 1), &[(0, 0), (0, 0)]);
            b.records.last_mut().unwrap()[1].1 =
                F::default().u8(POINT).u32(1).u8(3).u8(POINT).u32(2).u8(2).0;
        }),
        Damage::EndNode
    );
}

#[test]
fn the_origin_is_added_and_the_date_line_is_a_coordinate() {
    let mut built = Built::new();
    built.point(1, 0, 1_800_000_000);
    assert_eq!(
        built.read().unwrap().cell.nodes()[0]
            .position
            .longitude_degrees()
            .abs(),
        180.0
    );
    let mut built = Built::new();
    built.point(1, 0, 0);
    let mut bytes = built.bytes();
    // DSSI begins with the three origins.
    let at = bytes
        .windows(4)
        .position(|w| w == 10_000_000_u32.to_le_bytes())
        .unwrap()
        - 24;
    bytes[at..at + 8].copy_from_slice(&2.0_f64.to_le_bytes());
    bytes[at + 8..at + 16].copy_from_slice(&3.0_f64.to_le_bytes());
    let position = read_cell(&bytes, None, &[]).unwrap().cell.nodes()[0].position;
    assert_eq!(position.longitude_degrees(), 2.0);
    assert_eq!(position.latitude_degrees(), 3.0);
}

#[test]
fn either_name_of_the_world_datum_is_enough() {
    let mut built = Built::new();
    built.point(1, 0, 0);
    let mut bytes = built.bytes();
    let at = bytes.windows(5).position(|w| w == b"WGS84").unwrap();
    bytes[at..at + 5].copy_from_slice(b"other");
    assert!(read_cell(&bytes, None, &[]).is_ok());
}

/// SPEC-0202, criterion 7: the same mark charted in S-57 and in S-101 reads with the same names.
#[test]
fn a_mark_reads_the_same_from_either_kind_of_cell() {
    use crate::s57::tests::build::{CellFile, Feature as Built57};

    let mut s57 = CellFile::default();
    s57.feature(Built57 {
        primitive: 255,
        class: 17,
        attributes: vec![(36, "1"), (75, "3,1"), (116, "Reef")],
        ..Built57::default()
    });
    let s57 = crate::s57::read_cell(&s57.bytes(), None, &[]).unwrap();

    let mut s101 = Built::new();
    s101.feature(
        1,
        "LateralBuoy",
        &[
            ("categoryOfLateralMark", 1, 0, "1"),
            ("colour", 1, 0, "3"),
            ("colour", 2, 0, "1"),
            ("featureName", 1, 0, ""),
            ("name", 1, 4, "Reef"),
        ],
        &[],
    );
    let s101 = s101.read().unwrap();

    let told = |features: &[chart::model::Feature]| {
        let feature = &features[0];
        let mut attributes: Vec<_> = feature
            .attributes
            .iter()
            // A nesting attribute has no value of its own.
            .filter(|a| !a.text.is_empty())
            .map(|a| match &a.code {
                Code::Name(name) => (name.clone(), a.text.clone()),
                Code::Number(number) => panic!("{number} is not converted"),
            })
            .collect();
        attributes.sort();
        (feature.name.clone(), feature.class, attributes)
    };
    assert_eq!(told(s57.cell.features()), told(s101.cell.features()));
}

/// SPEC-0202, criterion 7: what S-101 does not allow on a light is still read from its S-57 cell,
/// as are the sectors of a light that has no S-101 sector paths.
#[test]
fn the_marks_of_an_s57_light_are_what_it_wrote() {
    use crate::s57::tests::build::{CellFile, Feature as Built57};

    // Faint (3), interrupted quick (9) and obscured (7) have no place in S-101.
    for (visibility, characteristic) in [("3", "9"), ("7", "2")] {
        let mut s57 = CellFile::default();
        s57.feature(Built57 {
            primitive: 255,
            class: 75,
            attributes: vec![
                (107, characteristic),
                (108, visibility),
                (136, "100"),
                (137, "140"),
            ],
            ..Built57::default()
        });
        let read = crate::s57::read_cell(&s57.bytes(), None, &[]).unwrap();
        let light = &read.cell.features()[0];
        let marks = chart::query::marks(&light.written);
        assert_eq!(
            marks.visibility,
            Value::Given(vec![visibility.parse().unwrap()])
        );
        assert_eq!(
            marks.characteristic,
            Value::Given(characteristic.parse().unwrap())
        );
        assert!(matches!(marks.sectors[0].from, Value::Given(_)));
        assert!(matches!(marks.sectors[0].to, Value::Given(_)));
    }
}

/// SPEC-0312, criterion 7.
#[test]
fn an_older_feature_name_is_read_as_the_current_one() {
    for (name, category, current) in [
        ("BuoyLateral", "", "LateralBuoy"),
        ("BuoyCardinal", "", "CardinalBuoy"),
        ("BuoyIsolatedDanger", "", "IsolatedDangerBuoy"),
        ("BuoySafeWater", "", "SafeWaterBuoy"),
        ("BuoySpecialPurposeGeneral", "", "SpecialPurposeGeneralBuoy"),
        ("BuoyInstallation", "", "InstallationBuoy"),
        ("BuoyNewDangerMarking", "", "EmergencyWreckMarkingBuoy"),
        ("BeaconLateral", "", "LateralBeacon"),
        ("BeaconCardinal", "", "CardinalBeacon"),
        ("BeaconIsolatedDanger", "", "IsolatedDangerBeacon"),
        ("BeaconSafeWater", "", "SafeWaterBeacon"),
        (
            "BeaconSpecialPurposeGeneral",
            "",
            "SpecialPurposeGeneralBeacon",
        ),
        ("RestrictedAreaNavigational", "", "RestrictedArea"),
        ("RestrictedAreaRegulatory", "", "RestrictedArea"),
        ("TrafficSeparationZone", "", "SeparationZoneOrLine"),
        ("MooringWarpingFacility", "1", "Dolphin"),
        ("MooringWarpingFacility", "2", "Dolphin"),
        ("MooringWarpingFacility", "3", "Bollard"),
        ("MooringWarpingFacility", "4", "ShorelineConstruction"),
        ("MooringWarpingFacility", "5", "Pile"),
        ("MooringWarpingFacility", "7", "MooringBuoy"),
        ("MooringWarpingFacility", "6", "MooringWarpingFacility"),
    ] {
        let given = features::current_name(name, Some(category).filter(|c| !c.is_empty()));
        assert_eq!(given, current, "{name} {category}");
    }
}
