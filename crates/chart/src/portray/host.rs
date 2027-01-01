//! The host of the rules: a Lua 5.4 state that can read the rules of one directory and the
//! features given to it, and nothing else.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use engine_api::{ChartPictureError, ChartPictureRequest, Distance};
use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, Table, VmState};

use mlua::chunk::ChunkMode;

use super::catalogue::{Catalogue, read_text};
use super::types::{COMPLEX, FEATURES, SIMPLE};
use crate::model::{FeatureId, Link, THE_EQUIPMENT, THE_STRUCTURE, Value, Values};
use crate::pieces::{Runs, Shape, Topology};
use crate::query::Stored;

/// The most memory the rules may hold, 256 MiB.
/// Written as one number: a mutation of a sum of it would take the limit away, and the test of
/// rules that fill memory would then fill the machine's.
const MOST_MEMORY: usize = 268_435_456;
/// The instructions a run may take, and how many more for each feature.
const INSTRUCTIONS: u64 = 50_000_000;
const INSTRUCTIONS_A_FEATURE: u64 = 500_000;
/// How often the instructions are counted.
const EVERY: u32 = 10_000;
/// What the rules take for a value that is written but not known.
const UNKNOWN: &str = "13BD40516CF742E886D5B4125DBB89742A043D0050E44B568CBB1FDDA8B464FF";

/// What the rules said.
#[derive(Debug, Default)]
pub(super) struct Portrayed {
    /// The drawing instructions of each feature, by its index.
    pub instructions: Vec<Option<String>>,
    /// The features that got the default symbology because their rules failed.
    pub failed: usize,
}

/// One feature as the rules ask for it.
struct Feature {
    name: Box<str>,
    shape: &'static str,
    attributes: HashMap<String, Vec<String>>,
    points: Vec<(f64, f64, Option<f64>)>,
    /// The edges a line or area runs along.
    runs: Option<Runs>,
    /// How good the position of a point or of soundings is (`QUAPOS`), where the cell says.
    quality: Option<u8>,
    /// The features of the cell that it is linked with, and what each is to it.
    links: Vec<Tie>,
}

/// A link as one end sees it: the other feature, and its role.
#[derive(Debug, PartialEq)]
struct Tie {
    to: usize,
    association: Option<Box<str>>,
    role: Option<Box<str>>,
}

impl Tie {
    /// Whether it is of an association, with the other in a role where one is asked for.
    fn is(&self, association: &str, role: Option<&str>) -> bool {
        self.association.as_deref() == Some(association)
            && role.is_none_or(|role| self.role.as_deref() == Some(role))
    }
}

fn typed(to: &mut HashMap<String, Vec<String>>, name: &str, value: &Value<f64>) {
    let text = match value {
        Value::Absent => return,
        Value::Unknown => String::new(),
        Value::Given(number) => number.to_string(),
    };
    to.insert(name.to_owned(), vec![text]);
}

/// The attributes under their paths, with those that the typed values hold (SPEC-0185).
fn attributes(
    values: &Values,
    written: &[crate::model::Attribute],
) -> HashMap<String, Vec<String>> {
    let mut all = HashMap::<String, Vec<String>>::new();
    for attribute in written {
        if let crate::model::Code::Name(path) = &attribute.code {
            // A name in the national language is the same attribute again.
            if !attribute.national {
                all.entry(path.to_string())
                    .or_default()
                    .push(attribute.text.clone());
            }
        }
    }
    typed(&mut all, "depthRangeMinimumValue", &values.depth_from);
    typed(&mut all, "depthRangeMaximumValue", &values.depth_to);
    typed(&mut all, "valueOfDepthContour", &values.contour_depth);
    typed(&mut all, "valueOfSounding", &values.sounding_depth);
    match values.scale_minimum {
        Value::Absent | Value::Unknown => {}
        Value::Given(scale) => {
            all.insert("scaleMinimum".to_owned(), vec![scale.to_string()]);
        }
    }
    match values.water_level {
        Value::Absent => {}
        Value::Unknown => {
            all.insert("waterLevelEffect".to_owned(), vec![String::new()]);
        }
        Value::Given(code) => {
            all.insert("waterLevelEffect".to_owned(), vec![code.to_string()]);
        }
    }
    all
}

/// Whether S-101 charts the feature. An S-57 object that it does not chart keeps its S-57 name:
/// the collections, the meta objects and a control point that is no landmark (SPEC-0295).
fn charted(stored: &Stored<'_>) -> bool {
    let name = stored.record.name.as_ref();
    let uncharted =
        matches!(name, "C_AGGR" | "C_ASSO" | "C_STAC" | "CTRPNT") || name.starts_with("M_");
    !uncharted && !stored.pieces.is_empty()
}

/// The clearance depth of a hazard whose depth is not known around it, in metres (S-101 encoding
/// guide, table 30.1).
const UNKNOWN_CLEARANCE: &str = "-15";

/// Gives a hazard with no depth the one that the rules need: the guide gives none to one that is
/// always dry or floating, where the depths around are charted (SPEC-0295).
fn give_depth(name: &str, attributes: &mut HashMap<String, Vec<String>>) {
    let hazard = matches!(name, "Obstruction" | "Wreck" | "UnderwaterAwashRock");
    let depth = |key| {
        attributes
            .get(key)
            .is_some_and(|v| v.iter().any(|v| !v.is_empty()))
    };
    if hazard && !depth("valueOfSounding") && !depth("defaultClearanceDepth") {
        attributes.insert(
            "defaultClearanceDepth".to_owned(),
            vec![UNKNOWN_CLEARANCE.to_owned()],
        );
    }
}

/// The feature type that catalogue 2.0.0 has a rule for, of a name from before S-101 2.0
/// (SPEC-0306).
fn current_name<'a>(name: &'a str, attributes: &HashMap<String, Vec<String>>) -> &'a str {
    match name {
        "BuoyLateral" => "LateralBuoy",
        "BuoyCardinal" => "CardinalBuoy",
        "BuoyIsolatedDanger" => "IsolatedDangerBuoy",
        "BuoySafeWater" => "SafeWaterBuoy",
        "BuoySpecialPurposeGeneral" => "SpecialPurposeGeneralBuoy",
        "BuoyInstallation" => "InstallationBuoy",
        "BuoyNewDangerMarking" => "EmergencyWreckMarkingBuoy",
        "BeaconLateral" => "LateralBeacon",
        "BeaconCardinal" => "CardinalBeacon",
        "BeaconIsolatedDanger" => "IsolatedDangerBeacon",
        "BeaconSafeWater" => "SafeWaterBeacon",
        "BeaconSpecialPurposeGeneral" => "SpecialPurposeGeneralBeacon",
        "RestrictedAreaNavigational" | "RestrictedAreaRegulatory" => "RestrictedArea",
        "TrafficSeparationZone" => "SeparationZoneOrLine",
        // One type for each kind now.
        "MooringWarpingFacility" => {
            let category = attributes.get("categoryOfMooringWarpingFacility");
            match category.and_then(|all| all.first()).map(String::as_str) {
                Some("1" | "2") => "Dolphin",
                Some("3") => "Bollard",
                Some("4") => "ShorelineConstruction",
                Some("5") => "Pile",
                Some("7") => "MooringBuoy",
                _ => name,
            }
        }
        _ => name,
    }
}

fn feature(stored: &Stored<'_>, topology: &Topology) -> Feature {
    let mut shape = "None";
    let mut points = Vec::new();
    for piece in stored.pieces {
        match &piece.shape {
            Shape::Point(at) => {
                let (lon, lat) = at.degrees();
                shape = "Point";
                points.push((lon, lat, None));
            }
            Shape::Soundings(soundings) => {
                shape = "MultiPoint";
                points.extend(soundings.iter().map(|(at, depth)| {
                    let (lon, lat) = at.degrees();
                    (lon, lat, Some(*depth))
                }));
            }
            Shape::Line(_) => shape = "Curve",
            Shape::Area(_) => shape = "Surface",
        }
    }
    let mut attributes = attributes(&stored.record.values, &stored.record.attributes);
    let name = current_name(&stored.record.name, &attributes);
    give_depth(name, &mut attributes);
    Feature {
        name: name.into(),
        shape,
        attributes,
        points,
        runs: topology.features.get(&stored.place).cloned(),
        quality: stored
            .record
            .qualities
            .iter()
            .find_map(|one| match one.position {
                Value::Given(code) => Some(code),
                Value::Absent | Value::Unknown => None,
            }),
        links: Vec::new(),
    }
}

/// Gives each feature those it is linked with, from either end (SPEC-0301). `ids` are the
/// identifiers of the features and `links` what each says.
fn link(features: &mut [Feature], ids: &[FeatureId], links: &[&[Link]]) {
    let at: HashMap<FeatureId, usize> = ids.iter().copied().zip(0..).collect();
    for (from, links) in links.iter().enumerate() {
        for link in *links {
            let Some(&to) = at.get(&link.target).filter(|&&to| to != from) else {
                continue;
            };
            for (one, other, role) in [
                (from, to, link.role.clone()),
                (to, from, link.role.as_deref().and_then(opposite)),
            ] {
                let tie = Tie {
                    to: other,
                    association: link.association.clone(),
                    role,
                };
                if let Some(feature) = features.get_mut(one)
                    && !feature.links.contains(&tie)
                {
                    feature.links.push(tie);
                }
            }
        }
    }
}

/// The role at the other end of a link, where the catalogue pairs one with it.
fn opposite(role: &str) -> Option<Box<str>> {
    let pairs = [
        (THE_STRUCTURE, THE_EQUIPMENT),
        ("theCartographicText", "thePositionProvider"),
        ("theCollection", "theComponent"),
        ("thePrimaryFeature", "theAuxiliaryFeature"),
        ("theRoofedStructure", "theSupport"),
        ("theUpdate", "theUpdatedObject"),
    ];
    pairs.iter().find_map(|&(one, other)| match role {
        _ if role == one => Some(other.into()),
        _ if role == other => Some(one.into()),
        _ => None,
    })
}

/// The features linked with one by an association, in a role where the rules name one.
fn associated(
    features: &[Feature],
    at: usize,
    association: &str,
    role: Option<&str>,
) -> Vec<usize> {
    let links = features.get(at).map_or(&[][..], |feature| &feature.links);
    links
        .iter()
        .filter(|tie| tie.is(association, role))
        .map(|tie| tie.to)
        .collect()
}

/// The features that run along each edge, by their indexes.
fn along(features: &[Feature]) -> HashMap<u32, Vec<usize>> {
    let mut all = HashMap::<u32, Vec<usize>>::new();
    for (at, feature) in features.iter().enumerate() {
        for used in feature.runs.iter().flatten().flatten() {
            let users = all.entry(used.edge).or_default();
            if users.last() != Some(&at) {
                users.push(at);
            }
        }
    }
    all
}

/// The part of a path for the `index`th of a name, from 1.
fn indexed(path: &mut String, name: &str, index: &str) {
    if !path.is_empty() {
        path.push('.');
    }
    path.push_str(name);
    if index != "1" {
        path.push('[');
        path.push_str(index);
        path.push(']');
    }
}

/// The path of the attribute `code` under the rules' path `featureName:1;...`.
fn path_of(under: &str, code: &str) -> String {
    let mut path = String::new();
    for part in under.split(';').filter(|part| !part.is_empty()) {
        let (name, index) = part.split_once(':').unwrap_or((part, "1"));
        indexed(&mut path, name, index);
    }
    indexed(&mut path, code, "1");
    path
}

impl Feature {
    /// Every value of a simple attribute, in order.
    fn values(&self, path: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut at = path.to_owned();
        let mut index = 1;
        while let Some(values) = self.attributes.get(&at) {
            found.extend(values.iter().map(|text| {
                if text.is_empty() {
                    UNKNOWN.to_owned()
                } else {
                    text.clone()
                }
            }));
            index += 1;
            at = format!("{path}[{index}]");
        }
        found
    }

    /// How many of a complex attribute are written.
    fn count(&self, path: &str) -> usize {
        let mut count = 0;
        loop {
            let mut prefix = path.to_owned();
            if count > 0 {
                prefix = format!("{path}[{}]", count + 1);
            }
            prefix.push('.');
            if !self.attributes.keys().any(|key| key.starts_with(&prefix)) {
                return count;
            }
            count += 1;
        }
    }
}

fn bindings(lua: &Lua, attributes: &[(&str, bool)]) -> mlua::Result<Table> {
    let info = lua.create_table()?;
    let bound = lua.create_table()?;
    for &(code, one) in attributes {
        let binding = lua.create_table()?;
        if one {
            binding.set("UpperMultiplicity", 1)?;
        }
        bound.set(code, binding)?;
    }
    info.set("AttributeBindings", bound)?;
    Ok(info)
}

/// The type information of the feature catalogue, as the rules ask for it.
fn catalogue_functions(lua: &Lua) -> mlua::Result<()> {
    let globals = lua.globals();
    let codes = |list: Vec<&'static str>| lua.create_function(move |_, ()| Ok(list.clone()));
    globals.set(
        "HostGetFeatureTypeCodes",
        codes(FEATURES.iter().map(|f| f.0).collect())?,
    )?;
    globals.set(
        "HostGetSimpleAttributeTypeCodes",
        codes(SIMPLE.iter().map(|a| a.0).collect())?,
    )?;
    globals.set(
        "HostGetComplexAttributeTypeCodes",
        codes(COMPLEX.iter().map(|a| a.0).collect())?,
    )?;
    globals.set(
        "HostGetInformationTypeCodes",
        codes(vec!["SpatialQuality"])?,
    )?;
    globals.set(
        "HostGetRoleTypeCodes",
        codes(vec!["theQualityInformation"])?,
    )?;
    globals.set(
        "HostGetInformationAssociationTypeCodes",
        codes(vec!["SpatialAssociation"])?,
    )?;
    globals.set(
        "HostGetFeatureAssociationTypeCodes",
        codes(vec!["TextAssociation", "StructureEquipment"])?,
    )?;
    globals.set(
        "HostGetInformationTypeInfo",
        lua.create_function(|lua, _: String| {
            bindings(lua, &[("qualityOfHorizontalMeasurement", true)])
        })?,
    )?;
    for (name, types) in [
        ("HostGetFeatureTypeInfo", FEATURES),
        ("HostGetComplexAttributeTypeInfo", COMPLEX),
    ] {
        globals.set(
            name,
            lua.create_function(move |lua, code: String| {
                match types.iter().find(|one| one.0 == code) {
                    Some(one) => Ok(mlua::Value::Table(bindings(lua, one.1)?)),
                    None => Ok(mlua::Value::Nil),
                }
            })?,
        )?;
    }
    globals.set(
        "HostGetSimpleAttributeTypeInfo",
        lua.create_function(|lua, code: String| {
            let info = lua.create_table()?;
            if let Some(one) = SIMPLE.iter().find(|one| one.0 == code) {
                info.set("ValueType", one.1)?;
            }
            Ok(info)
        })?,
    )?;
    Ok(())
}

/// The features, as the rules ask for them.
fn feature_functions(lua: &Lua, features: &Rc<Vec<Feature>>) -> mlua::Result<()> {
    let globals = lua.globals();
    // The rules name a feature by its index, written.
    let of = |features: &Rc<Vec<Feature>>, id: &str| {
        id.parse::<usize>()
            .ok()
            .filter(|&at| at < features.len())
            .ok_or_else(|| mlua::Error::runtime("no such feature"))
    };
    let all = features.clone();
    globals.set(
        "HostGetFeatureIDs",
        lua.create_function(move |_, ()| {
            Ok((0..all.len()).map(|at| at.to_string()).collect::<Vec<_>>())
        })?,
    )?;
    let all = features.clone();
    globals.set(
        "HostFeatureGetCode",
        lua.create_function(move |_, id: String| Ok(all[of(&all, &id)?].name.to_string()))?,
    )?;
    let all = features.clone();
    globals.set(
        "HostFeatureGetSimpleAttribute",
        lua.create_function(move |_, (id, under, code): (String, String, String)| {
            Ok(all[of(&all, &id)?].values(&path_of(&under, &code)))
        })?,
    )?;
    let all = features.clone();
    globals.set(
        "HostFeatureGetComplexAttributeCount",
        lua.create_function(move |_, (id, under, code): (String, String, String)| {
            Ok(all[of(&all, &id)?].count(&path_of(&under, &code)))
        })?,
    )?;
    let all = features.clone();
    globals.set(
        "HostFeatureGetSpatialAssociations",
        lua.create_function(move |lua, id: String| {
            let at = of(&all, &id)?;
            let shape = all[at].shape;
            if shape == "None" {
                return Ok(mlua::Value::Nil);
            }
            // A line with edges is made of them.
            let (kind, name) = match (shape, &all[at].runs) {
                ("Curve", Some(_)) => ("CompositeCurve", "Line"),
                _ => (shape, shape),
            };
            let create: Function = lua.globals().get("CreateSpatialAssociation")?;
            let association: Table = create.call((kind, format!("{name}/{id}"), "Forward"))?;
            Ok(mlua::Value::Table(lua.create_sequence_from([association])?))
        })?,
    )?;
    // The features beside an edge; anything else is its own feature's only.
    let shared = along(features);
    globals.set(
        "HostSpatialGetAssociatedFeatureIDs",
        lua.create_function(move |_, spatial: String| {
            let edge = spatial
                .strip_prefix("Curve/e")
                .and_then(|edge| edge.parse::<u32>().ok());
            if let Some(users) = edge.and_then(|edge| shared.get(&edge)) {
                return Ok(users.iter().map(ToString::to_string).collect::<Vec<_>>());
            }
            Ok(spatial
                .split_once('/')
                .map(|(_, id)| id.to_owned())
                .into_iter()
                .collect())
        })?,
    )?;
    let all = features.clone();
    globals.set(
        "HostGetSpatial",
        lua.create_function(move |lua, spatial: String| spatial_of(lua, &all, &spatial))?,
    )?;
    let all = features.clone();
    globals.set(
        "HostFeatureGetAssociatedFeatureIDs",
        lua.create_function(
            move |_, (id, association, role): (String, String, Option<String>)| {
                let linked = associated(&all, of(&all, &id)?, &association, role.as_deref());
                Ok(linked.iter().map(ToString::to_string).collect::<Vec<_>>())
            },
        )?,
    )?;
    globals.set(
        "HostFeatureGetAssociatedInformationIDs",
        lua.create_function(|_, _: mlua::MultiValue| Ok(Vec::<String>::new()))?,
    )?;
    Ok(())
}

/// The name of a `SpatialQuality` of a position quality, which holds the quality.
const QUALITY: &str = "Q/";

/// How good positions are, as the rules ask: a `SpatialQuality` information type of a point or an
/// edge (SPEC-0296).
fn quality_functions(
    lua: &Lua,
    features: &Rc<Vec<Feature>>,
    edges: &HashMap<u32, u8>,
) -> mlua::Result<()> {
    let globals = lua.globals();
    let all = features.clone();
    let edges = edges.clone();
    globals.set(
        "HostSpatialGetAssociatedInformationIDs",
        lua.create_function(move |_, (spatial, _): (String, mlua::MultiValue)| {
            let quality = match spatial.split_once('/') {
                Some(("Point" | "MultiPoint", id)) => {
                    id.parse::<usize>().ok().and_then(|at| all.get(at)?.quality)
                }
                Some(("Curve", edge)) => edge
                    .strip_prefix('e')
                    .and_then(|edge| edges.get(&edge.parse().ok()?).copied()),
                _ => None,
            };
            Ok(quality
                .map(|code| format!("{QUALITY}{code}"))
                .into_iter()
                .collect::<Vec<_>>())
        })?,
    )?;
    globals.set(
        "HostInformationTypeGetCode",
        lua.create_function(|_, _: String| Ok("SpatialQuality"))?,
    )?;
    globals.set(
        "HostInformationTypeGetSimpleAttribute",
        lua.create_function(|_, (id, _, code): (String, String, String)| {
            let quality = id.strip_prefix(QUALITY);
            Ok(quality
                .filter(|_| code == "qualityOfHorizontalMeasurement")
                .map(str::to_owned)
                .into_iter()
                .collect::<Vec<_>>())
        })?,
    )?;
    globals.set(
        "HostInformationTypeGetComplexAttributeCount",
        lua.create_function(|_, _: mlua::MultiValue| Ok(0))?,
    )?;
    Ok(())
}

/// The geometry that the rules read: the positions of points and soundings, and for a line or an
/// area only that it is one.
fn spatial_of(lua: &Lua, features: &[Feature], spatial: &str) -> mlua::Result<mlua::Value> {
    let globals = lua.globals();
    let Some((shape, rest)) = spatial.split_once('/') else {
        return Ok(mlua::Value::Nil);
    };
    // `Ring/feature/number` is one ring of an area.
    let (id, ring) = rest.split_once('/').unwrap_or((rest, "0"));
    let (Ok(at), Ok(ring)) = (id.parse::<usize>(), ring.parse::<usize>()) else {
        return Ok(mlua::Value::Nil);
    };
    let Some(feature) = features.get(at) else {
        return Ok(mlua::Value::Nil);
    };
    let point: Function = globals.get("CreatePoint")?;
    let at_point = |&(lon, lat, depth): &(f64, f64, Option<f64>)| {
        point.call::<Table>((
            lon.to_string(),
            lat.to_string(),
            depth.map(|depth| depth.to_string()),
        ))
    };
    match shape {
        "Point" => feature.points.first().map_or(Ok(mlua::Value::Nil), |one| {
            at_point(one).map(mlua::Value::Table)
        }),
        "MultiPoint" => {
            let points = feature
                .points
                .iter()
                .map(at_point)
                .collect::<mlua::Result<Vec<_>>>()?;
            let create: Function = globals.get("CreateMultiPoint")?;
            create.call(lua.create_sequence_from(points)?)
        }
        "Surface" => {
            let association: Function = globals.get("CreateSpatialAssociation")?;
            let create: Function = globals.get("CreateSurface")?;
            let Some(runs) = &feature.runs else {
                let ring: Table = association.call(("Curve", format!("Curve/{at}"), "Forward"))?;
                return create.call(ring);
            };
            let rings = (0..runs.len())
                .map(|ring| {
                    association.call::<Table>((
                        "CompositeCurve",
                        format!("Ring/{at}/{ring}"),
                        "Forward",
                    ))
                })
                .collect::<mlua::Result<Vec<_>>>()?;
            let mut rings = rings.into_iter();
            let Some(outer) = rings.next() else {
                return Ok(mlua::Value::Nil);
            };
            create.call((outer, lua.create_sequence_from(rings)?))
        }
        "Ring" | "Line" => {
            let Some(runs) = &feature.runs else {
                return Ok(mlua::Value::Nil);
            };
            let uses = if shape == "Ring" {
                runs.get(ring).cloned().unwrap_or_default()
            } else {
                runs.concat()
            };
            let association: Function = globals.get("CreateSpatialAssociation")?;
            let curves = uses
                .iter()
                .map(|used| {
                    let way = if used.reversed { "Reverse" } else { "Forward" };
                    association.call::<Table>(("Curve", format!("Curve/e{}", used.edge), way))
                })
                .collect::<mlua::Result<Vec<_>>>()?;
            let create: Function = globals.get("CreateCompositeCurve")?;
            create.call(lua.create_sequence_from(curves)?)
        }
        _ => Ok(mlua::Value::Nil),
    }
}

/// `require`, of the rules in the directory and of nothing else.
fn require(lua: &Lua, rules: std::path::PathBuf) -> mlua::Result<()> {
    let loaded = RefCell::new(HashSet::<String>::new());
    let require = lua.create_function(move |lua, name: String| {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(mlua::Error::runtime(format!("{name} is not a rule")));
        }
        if !loaded.borrow_mut().insert(name.clone()) {
            return Ok(());
        }
        let source = read_text(&rules.join(format!("{name}.lua"))).map_err(|why| {
            loaded.borrow_mut().remove(&name);
            mlua::Error::runtime(why)
        })?;
        lua.load(source)
            .set_name(name)
            .set_mode(ChunkMode::Text)
            .exec()
    })?;
    lua.globals().set("require", require)
}

/// The context parameters, with those of the request in place of the catalogue's defaults.
fn parameters(catalogue: &Catalogue, request: &ChartPictureRequest) -> Vec<[String; 3]> {
    let mut given = BTreeMap::new();
    let mut depth = |name, value: Option<Distance>| {
        if let Some(value) = value {
            given.insert(name, value.metres().to_string());
        }
    };
    depth("SafetyContour", request.safety_contour);
    depth("SafetyDepth", request.safety_depth);
    depth("ShallowContour", request.shallow_contour);
    depth("DeepContour", request.deep_contour);
    if let Some(four) = request.four_shades {
        given.insert("FourShades", four.to_string());
    }
    catalogue
        .parameters
        .iter()
        .map(|one| {
            let value = given.get(one.id.as_str()).unwrap_or(&one.default);
            [one.id.clone(), one.kind.clone(), value.clone()]
        })
        .collect()
}

const RUN: &str = r#"
-- An error of the host is not text, and the rules join what they catch to text. Once the rules
-- have gone on too long, catching that must not let them go on.
local caught, spent = pcall, HostSpent
HostSpent, xpcall = nil, nil
pcall = function(...)
    local results = table.pack(caught(...))
    if spent() then error('the rules go on too long', 0) end
    if not results[1] then results[2] = tostring(results[2]) end
    return table.unpack(results, 1, results.n)
end
require 'main'
local parameters = {}
for _, p in ipairs(...) do
    parameters[#parameters + 1] = PortrayalCreateContextParameter(p[1], p[2], p[3])
end
PortrayalInitializeContextParameters(parameters)
return PortrayalMain()
"#;

/// Runs the rules of the catalogue over the features.
pub(super) fn portray(
    features: &[Stored<'_>],
    topology: &Topology,
    catalogue: &Catalogue,
    request: &ChartPictureRequest,
) -> Result<Portrayed, ChartPictureError> {
    // The rules see only what S-101 charts, and their answers go back to the places here.
    let (places, mut asked): (Vec<usize>, Vec<Feature>) = features
        .iter()
        .enumerate()
        .filter(|(_, one)| charted(one))
        .map(|(at, one)| (at, feature(one, topology)))
        .unzip();
    let records = places.iter().filter_map(|&at| features.get(at));
    let (ids, links): (Vec<_>, Vec<_>) = records
        .map(|one| (one.record.id, one.record.links.as_slice()))
        .unzip();
    link(&mut asked, &ids, &links);
    let count = u64::try_from(asked.len()).unwrap_or(u64::MAX);
    let budget = INSTRUCTIONS.saturating_add(INSTRUCTIONS_A_FEATURE.saturating_mul(count));
    let said = run(asked, &topology.positions, catalogue, request, budget)
        .map_err(ChartPictureError::Rules)?;
    let mut instructions = vec![None; features.len()];
    for (at, one) in places.into_iter().zip(said.instructions) {
        if let Some(slot) = instructions.get_mut(at) {
            *slot = one;
        }
    }
    Ok(Portrayed {
        instructions,
        failed: said.failed,
    })
}

fn run(
    features: Vec<Feature>,
    positions: &HashMap<u32, u8>,
    catalogue: &Catalogue,
    request: &ChartPictureRequest,
    budget: u64,
) -> Result<Portrayed, String> {
    let why = |error: mlua::Error| error.to_string();
    let lua = Lua::new_with(
        StdLib::TABLE | StdLib::STRING | StdLib::MATH,
        LuaOptions::default(),
    )
    .map_err(why)?;
    lua.set_memory_limit(MOST_MEMORY).map_err(why)?;
    // The base library reads files and compiles text.
    for name in ["dofile", "loadfile", "load", "print"] {
        lua.globals().set(name, mlua::Value::Nil).map_err(why)?;
    }

    let count = features.len();
    let features = Rc::new(features);
    let instructions = Rc::new(RefCell::new(vec![None; count]));
    let failed = Rc::new(Cell::new(0));
    require(&lua, catalogue.rules.clone()).map_err(why)?;
    catalogue_functions(&lua).map_err(why)?;
    feature_functions(&lua, &features).map_err(why)?;
    quality_functions(&lua, &features, positions).map_err(why)?;

    let emitted = instructions.clone();
    let emit = lua
        .create_function(move |_, (id, drawing, _): (String, String, mlua::Value)| {
            let mut emitted = emitted.borrow_mut();
            if let Some(slot) = id.parse::<usize>().ok().and_then(|at| emitted.get_mut(at)) {
                *slot = Some(drawing);
            }
            Ok(true)
        })
        .map_err(why)?;
    lua.globals().set("HostPortrayalEmit", emit).map_err(why)?;
    // The rules say through this that a feature's rules failed.
    let failures = failed.clone();
    let debug = lua
        .create_function(move |_, (action, message): (String, Option<String>)| {
            if action == "trace" && message.is_some_and(|m| m.starts_with("Error: ")) {
                failures.set(failures.get() + 1);
            }
            Ok(())
        })
        .map_err(why)?;
    lua.globals().set("HostDebuggerEntry", debug).map_err(why)?;

    // The rules catch errors, so that the run has gone on too long is also kept here.
    let spent = Rc::new(Cell::new(0_u64));
    let asked = spent.clone();
    let over = lua
        .create_function(move |_, ()| Ok(asked.get() > budget))
        .map_err(why)?;
    lua.globals().set("HostSpent", over).map_err(why)?;
    let used = spent.clone();
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(EVERY),
        move |_, _| {
            used.set(used.get() + u64::from(EVERY));
            if used.get() > budget {
                Err(mlua::Error::runtime("the rules go on too long"))
            } else {
                Ok(VmState::Continue)
            }
        },
    )
    .map_err(why)?;

    let ran = lua
        .load(RUN)
        .set_name("host")
        .call::<bool>(parameters(catalogue, request));
    if spent.get() > budget {
        return Err("the rules go on too long".to_owned());
    }
    if !ran.map_err(why)? {
        return Err("the rules stopped".to_owned());
    }
    let instructions = std::mem::take(&mut *instructions.borrow_mut());
    Ok(Portrayed {
        instructions,
        failed: failed.get(),
    })
}

#[cfg(test)]
mod tests;
