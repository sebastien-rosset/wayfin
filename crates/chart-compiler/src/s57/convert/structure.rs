//! What S-101 has that no one S-57 record holds (SPEC-0312): systems from collections, bridges
//! over their spans, one light for the sectors of a place, and physical AIS aids. No feature is
//! dropped and what was written is not changed, so what reads it sees the cell as before.

use std::collections::{BTreeMap, HashMap, HashSet};

use chart::model::{
    Attribute, Class, Code, Feature, FeatureId, Geometry, Link, MERGED_LIGHT, STRUCTURE_EQUIPMENT,
    THE_EQUIPMENT, Values,
};

use super::{segments, texts};

const BRIDGE: u16 = 11;
const COLLECTION: u16 = 400;
const ASSOCIATION: u16 = 401;
const CATTSS: u16 = 67;
const INFORM: u16 = 102;
const COMPONENT: &str = "theComponent";
const AIS_NOTE: &str = "Automatic Identification System (AIS) aid to navigation";
/// Collections of collections are followed this far.
const DEPTH: usize = 8;

/// A system of S-101 and the association of its members with it.
#[derive(Clone, Copy)]
struct System {
    name: &'static str,
    association: &'static str,
}

const fn system(name: &'static str, association: &'static str) -> System {
    System { name, association }
}

const SEPARATION: System = system(
    "TrafficSeparationScheme",
    "TrafficSeparationSchemeAggregation",
);
const DEEP_WATER: System = system("DeepWaterRoute", "DeepWaterRouteAggregation");
const TWO_WAY: System = system("TwoWayRoute", "TwoWayRouteAggregation");
const SEA_LANE: System = system("ArchipelagicSeaLane", "ASLAggregation");
const BRIDGE_SYSTEM: System = system("Bridge", "BridgeAggregation");
const FAIRWAY: System = system("FairwaySystem", "FairwayAggregation");
const RANGE: System = system("RangeSystem", "RangeSystemAggregation");
const TROT: System = system("MooringTrot", "MooringTrotAggregation");

/// Builds all of it. Each step adds no more than one feature for each that it reads.
pub(crate) fn build(features: &mut Vec<Feature>) {
    let mut seen = HashMap::<FeatureId, usize>::new();
    for feature in features.iter() {
        *seen.entry(feature.id).or_default() += 1;
    }
    // Only what one feature alone is named by can be followed.
    let at: HashMap<FeatureId, usize> = features
        .iter()
        .enumerate()
        .filter(|(_, f)| seen.get(&f.id) == Some(&1))
        .map(|(place, f)| (f.id, place))
        .collect();
    systems(features, &at);
    let mut made = Made {
        next: 0,
        taken: seen,
    };
    bridges(features, &mut made);
    ais_aids(features, &mut made);
    lights(features, &at);
}

/// Identifiers for the features that are added, under an agency that no producer has.
struct Made {
    next: u32,
    taken: HashMap<FeatureId, usize>,
}

impl Made {
    fn id(&mut self) -> FeatureId {
        loop {
            self.next = self.next.wrapping_add(1);
            let id = FeatureId {
                agency: 0,
                number: self.next,
                subdivision: 0,
            };
            if !self.taken.contains_key(&id) {
                return id;
            }
        }
    }
}

fn source(feature: &Feature) -> Option<u16> {
    match feature.source {
        Code::Number(class) => Some(class),
        Code::Name(_) => None,
    }
}

/// The members of a collection: what it links with as peers.
fn members<'a>(
    feature: &'a Feature,
    at: &'a HashMap<FeatureId, usize>,
) -> impl Iterator<Item = usize> + 'a {
    feature
        .links
        .iter()
        .filter(|link| link.association.is_none())
        .filter_map(|link| at.get(&link.target).copied())
}

/// The system that a collection makes, if it makes one.
fn kind(
    features: &[Feature],
    at: &HashMap<FeatureId, usize>,
    found: &mut HashMap<usize, Option<System>>,
    place: usize,
    depth: usize,
) -> Option<System> {
    let collection = features.get(place)?;
    let class = source(collection).filter(|&c| c == COLLECTION || c == ASSOCIATION)?;
    if let Some(&known) = found.get(&place) {
        return known;
    }
    // Held as none while its members are looked at, so that a ring of collections ends.
    found.insert(place, None);
    let mut names: Vec<(&str, bool)> = Vec::new();
    for member in members(collection, at) {
        let Some(feature) = features.get(member) else {
            continue;
        };
        let nested = (depth < DEPTH)
            .then(|| kind(features, at, found, member, depth + 1))
            .flatten();
        let name = nested.map_or(&*feature.name, |system| system.name);
        names.push((name, source(feature) == Some(BRIDGE)));
    }
    let any = |wanted: &[&str]| names.iter().any(|(name, _)| wanted.contains(name));
    let all = |which: fn(&str) -> bool| !names.is_empty() && names.iter().all(|(n, _)| which(n));
    let light = |name: &str| name.starts_with("Light");
    let mark = |name: &str| {
        name.ends_with("Beacon") || name.starts_with("Light") || name == "RadarTransponderBeacon"
    };
    let made = if class == ASSOCIATION {
        // The guidance converts no other association.
        if any(&["Fairway"]) && all(|n| matches!(n, "Fairway" | "FairwaySystem")) {
            Some(FAIRWAY)
        } else {
            all(light).then_some(RANGE)
        }
    } else if any(&[
        "TrafficSeparationSchemeLanePart",
        "SeparationZoneOrLine",
        "TrafficSeparationSchemeBoundary",
        "TrafficSeparationSchemeCrossing",
        "TrafficSeparationSchemeRoundabout",
        "InshoreTrafficZone",
    ]) {
        Some(SEPARATION)
    } else if any(&["DeepWaterRoutePart", "DeepWaterRouteCentreline"]) {
        Some(DEEP_WATER)
    } else if any(&["TwoWayRoutePart"]) {
        Some(TWO_WAY)
    } else if any(&["ArchipelagicSeaLaneArea", "ArchipelagicSeaLaneAxis"]) {
        Some(SEA_LANE)
    } else if names.iter().any(|&(_, bridge)| bridge) {
        Some(BRIDGE_SYSTEM)
    } else if any(&["Fairway", "FairwaySystem"]) {
        Some(FAIRWAY)
    } else if any(&["NavigationLine", "RecommendedTrack", "RangeSystem"]) || all(mark) {
        Some(RANGE)
    } else {
        any(&["MooringBuoy"]).then_some(TROT)
    };
    found.insert(place, made);
    made
}

/// Makes each collection that makes a system that system, linked with its members.
fn systems(features: &mut [Feature], at: &HashMap<FeatureId, usize>) {
    let mut found = HashMap::new();
    let kinds: Vec<_> = (0..features.len())
        .map(|place| kind(features, at, &mut found, place, 0))
        .collect();
    // Read once: a member may be named any number of times.
    let approved: Vec<bool> = features
        .iter()
        .map(|f| texts(&f.written, CATTSS).any(|t| t == "1"))
        .collect();
    for (place, made) in kinds.into_iter().enumerate() {
        let (Some(made), Some(collection)) = (made, features.get(place)) else {
            continue;
        };
        let adopted = members(collection, at).any(|part| approved.get(part) == Some(&true));
        if let Some(feature) = features.get_mut(place) {
            feature.name = made.name.into();
            for link in &mut feature.links {
                if link.association.is_none() && at.contains_key(&link.target) {
                    link.association = Some(made.association.into());
                    link.role = Some(COMPONENT.into());
                }
            }
            let routes = [SEPARATION.name, DEEP_WATER.name];
            if adopted && routes.contains(&made.name) {
                feature.attributes.push(named("iMOAdopted", "1"));
            }
        }
    }
}

fn named(name: &str, text: &str) -> Attribute {
    Attribute {
        code: Code::Name(name.into()),
        text: text.to_owned(),
        national: false,
    }
}

/// The first part of an attribute's path, without its index.
fn root(attribute: &Attribute) -> &str {
    match &attribute.code {
        Code::Name(name) => name.split(['.', '[']).next().unwrap_or(name),
        Code::Number(_) => "",
    }
}

fn of_the_span(attribute: &Attribute) -> bool {
    let root = root(attribute);
    root.starts_with("verticalClearance")
        || root.starts_with("horizontalClearance")
        || root == "verticalDatum"
}

/// What a span and its bridge both have.
fn shared(attribute: &Attribute) -> bool {
    matches!(
        root(attribute),
        "fixedDateRange" | "periodicDateRange" | "information" | "pictorialRepresentation"
    )
}

fn is_span(feature: &Feature) -> bool {
    matches!(&*feature.name, "SpanFixed" | "SpanOpening")
}

/// What the bridge over these spans has of theirs, taken from the first; each span keeps what is
/// a span's.
fn divide(features: &mut [Feature], spans: &[usize]) -> Vec<Attribute> {
    let opening = spans
        .iter()
        .any(|&s| features.get(s).is_some_and(|f| &*f.name == "SpanOpening"));
    let mut bridge: Vec<Attribute> = spans
        .first()
        .and_then(|&s| features.get(s))
        .map(|f| {
            f.attributes
                .iter()
                .filter(|a| !of_the_span(a))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if opening {
        bridge.retain(|a| root(a) != "openingBridge");
        bridge.push(named("openingBridge", "1"));
    }
    for &span in spans {
        if let Some(feature) = features.get_mut(span) {
            feature.attributes.retain(|a| of_the_span(a) || shared(a));
        }
    }
    bridge
}

fn aggregates(target: FeatureId) -> Link {
    Link {
        target,
        association: Some(BRIDGE_SYSTEM.association.into()),
        role: Some(COMPONENT.into()),
    }
}

/// Gives every span a bridge: the collection that holds it, or a new one over it.
fn bridges(features: &mut Vec<Feature>, made: &mut Made) {
    let mut held = HashMap::<FeatureId, ()>::new();
    let collections: Vec<usize> = (0..features.len())
        .filter(|&i| {
            features
                .get(i)
                .is_some_and(|f| &*f.name == "Bridge" && source(f) == Some(COLLECTION))
        })
        .collect();
    let places: HashMap<FeatureId, usize> = features
        .iter()
        .enumerate()
        .map(|(place, f)| (f.id, place))
        .collect();
    for collection in collections {
        let Some(links) = features.get(collection).map(|f| f.links.clone()) else {
            continue;
        };
        let spans: Vec<usize> = links
            .iter()
            .filter_map(|link| places.get(&link.target).copied())
            .filter(|&i| features.get(i).is_some_and(is_span))
            .filter(|&i| {
                features
                    .get(i)
                    .is_some_and(|f| held.insert(f.id, ()).is_none())
            })
            .collect();
        let of_spans = divide(features, &spans);
        if let Some(feature) = features.get_mut(collection) {
            let mut had: HashSet<Code> =
                feature.attributes.iter().map(|a| a.code.clone()).collect();
            for attribute in of_spans {
                if had.insert(attribute.code.clone()) {
                    feature.attributes.push(attribute);
                }
            }
        }
    }
    for span in 0..features.len() {
        let Some(feature) = features.get(span) else {
            continue;
        };
        if !is_span(feature) || held.contains_key(&feature.id) {
            continue;
        }
        let (id, source, geometry) = (feature.id, feature.source.clone(), feature.geometry.clone());
        let values = Values {
            scale_minimum: feature.values.scale_minimum.clone(),
            ..Values::default()
        };
        let attributes = divide(features, &[span]);
        features.push(Feature {
            id: made.id(),
            // The span alone has the clearances, and is what is checked.
            class: Class::Other,
            source,
            name: "Bridge".into(),
            geometry,
            values,
            attributes,
            written: Vec::new(),
            links: vec![aggregates(id)],
        });
    }
}

/// Puts a physical AIS aid on each point whose note says that it transmits.
fn ais_aids(features: &mut Vec<Feature>, made: &mut Made) {
    for place in 0..features.len() {
        let Some(feature) = features.get(place) else {
            continue;
        };
        let transmits = texts(&feature.written, INFORM)
            .flat_map(segments)
            .any(|part| part.eq_ignore_ascii_case(AIS_NOTE));
        if !transmits || !matches!(feature.geometry, Geometry::Point(_)) {
            continue;
        }
        let aid = Feature {
            id: made.id(),
            class: Class::Other,
            source: feature.source.clone(),
            name: "PhysicalAISAidToNavigation".into(),
            geometry: feature.geometry.clone(),
            // It is there at the scales and on the days that what carries it is.
            values: Values {
                scale_minimum: feature.values.scale_minimum.clone(),
                ..Values::default()
            },
            attributes: feature
                .attributes
                .iter()
                .filter(|a| matches!(root(a), "fixedDateRange" | "periodicDateRange"))
                .cloned()
                .collect(),
            written: Vec::new(),
            links: Vec::new(),
        };
        if let Some(feature) = features.get_mut(place) {
            feature.links.push(Link {
                target: aid.id,
                association: Some(STRUCTURE_EQUIPMENT.into()),
                role: Some(THE_EQUIPMENT.into()),
            });
        }
        features.push(aid);
    }
}

/// What a light has besides its sectors. Lights that differ in any of it stay apart, as the one
/// light that is charted can say only one thing.
type Alike = (String, Vec<(Box<str>, String)>);

fn alike(light: &Feature) -> Alike {
    let mut rest: Vec<_> = light
        .attributes
        .iter()
        .filter_map(|a| match &a.code {
            Code::Name(name) if !name.starts_with(CHARACTERISTICS) => {
                Some((name.clone(), a.text.clone()))
            }
            _ => None,
        })
        .collect();
    rest.sort_unstable();
    (format!("{:?}", light.values), rest)
}

/// Where a sector light is: its node, what it stands on and what else it says.
type Place = (usize, Vec<(u16, u32, u16)>, Alike);

/// Makes the sectored lights of one place and structure one light with all their sectors.
fn lights(features: &mut [Feature], at: &HashMap<FeatureId, usize>) {
    let mut structures = HashMap::<FeatureId, Vec<(u16, u32, u16)>>::new();
    for feature in features.iter() {
        for link in &feature.links {
            if link.association.as_deref() == Some(STRUCTURE_EQUIPMENT) {
                let id = feature.id;
                structures.entry(link.target).or_default().push((
                    id.agency,
                    id.number,
                    id.subdivision,
                ));
            }
        }
    }
    let mut places = BTreeMap::<Place, Vec<usize>>::new();
    for (i, feature) in features.iter().enumerate() {
        // A light that shares its identifier cannot be told from the others that have it.
        if let (true, Some(&place), &Geometry::Point(node)) = (
            &*feature.name == "LightSectored",
            at.get(&feature.id),
            &feature.geometry,
        ) && place == i
        {
            let mut held = structures.remove(&feature.id).unwrap_or_default();
            held.sort_unstable();
            places
                .entry((node, held, alike(feature)))
                .or_default()
                .push(i);
        }
    }
    let mut carried = HashMap::<FeatureId, FeatureId>::new();
    for lights in places.values().filter(|lights| lights.len() > 1) {
        let all = merged(lights.iter().filter_map(|&i| features.get(i)));
        let Some(carrier) = lights.first().and_then(|&i| features.get(i)).map(|f| f.id) else {
            continue;
        };
        for (which, &i) in lights.iter().enumerate() {
            if let Some(feature) = features.get_mut(i) {
                if which == 0 {
                    feature.attributes.clone_from(&all);
                } else {
                    feature.name = MERGED_LIGHT.into();
                    carried.insert(feature.id, carrier);
                }
            }
        }
    }
    carry(features, &carried);
}

/// Leads what led to an uncharted light to the light that charts it, once.
fn carry(features: &mut [Feature], carried: &HashMap<FeatureId, FeatureId>) {
    for feature in features {
        if !feature
            .links
            .iter()
            .any(|l| carried.contains_key(&l.target))
        {
            continue;
        }
        for link in &mut feature.links {
            if let Some(&carrier) = carried.get(&link.target) {
                link.target = carrier;
            }
        }
        let mut had = HashSet::new();
        feature
            .links
            .retain(|l| had.insert((l.target, l.association.clone())));
    }
}

const CHARACTERISTICS: &str = "sectorCharacteristics.";
const SECTOR: &str = "lightSector.";

/// The attributes of the first, and the sectors of all: one `sectorCharacteristics` for each
/// rhythm, with a `lightSector` for each light that has it.
fn merged<'a>(lights: impl Iterator<Item = &'a Feature>) -> Vec<Attribute> {
    let mut others = Vec::new();
    // The rhythm, and the sectors that have it.
    type Rhythm = Vec<(Box<str>, String, bool)>;
    let mut rhythms: Vec<(Rhythm, Vec<Vec<&Attribute>>)> = Vec::new();
    let mut at = HashMap::<Rhythm, usize>::new();
    for (which, light) in lights.enumerate() {
        let mut rhythm = Vec::new();
        let mut sector = Vec::new();
        for attribute in &light.attributes {
            let Code::Name(name) = &attribute.code else {
                if which == 0 {
                    others.push(attribute.clone());
                }
                continue;
            };
            match name.strip_prefix(CHARACTERISTICS) {
                Some(rest) if rest.starts_with(SECTOR) => sector.push(attribute),
                Some(rest) => {
                    rhythm.push((rest.into(), attribute.text.clone(), attribute.national));
                }
                None if which == 0 => others.push(attribute.clone()),
                None => {}
            }
        }
        let group = *at.entry(rhythm.clone()).or_insert_with(|| {
            rhythms.push((rhythm, Vec::new()));
            rhythms.len() - 1
        });
        if let Some(found) = rhythms.get_mut(group) {
            found.1.push(sector);
        }
    }
    for (group, (rhythm, sectors)) in rhythms.into_iter().enumerate() {
        let under = match group {
            0 => "sectorCharacteristics".to_owned(),
            _ => format!("sectorCharacteristics[{}]", group + 1),
        };
        for (rest, text, national) in rhythm {
            others.push(Attribute {
                code: Code::Name(format!("{under}.{rest}").into()),
                text,
                national,
            });
        }
        for (number, sector) in sectors.into_iter().enumerate() {
            let this = match number {
                0 => "lightSector".to_owned(),
                _ => format!("lightSector[{}]", number + 1),
            };
            for attribute in sector {
                let Code::Name(name) = &attribute.code else {
                    continue;
                };
                let rest = name
                    .strip_prefix(CHARACTERISTICS)
                    .and_then(|rest| rest.strip_prefix(SECTOR));
                if let Some(rest) = rest {
                    others.push(Attribute {
                        code: Code::Name(format!("{under}.{this}.{rest}").into()),
                        text: attribute.text.clone(),
                        national: attribute.national,
                    });
                }
            }
        }
    }
    others
}
