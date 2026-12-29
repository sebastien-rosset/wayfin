//! The features of a dataset.

use std::collections::HashMap;

use chart::model::{
    Attribute, Class, Code, EdgeUse, Feature, FeatureId, Geometry, Link, Relation, SetValue, Typed,
    Value, Values,
};

use crate::s57::{Damage, Refusal, Warning};

use super::records::{
    COMPOSITE, CURVE, General, MULTI_POINT, Object, POINT, Records, SURFACE, Use, Written,
};
use super::spatial::{Run, Spatial};
use super::{Bad, codes, refusal, short};

pub(super) struct Built {
    pub features: Vec<Feature>,
    /// The largest scale a coverage asks for, as its denominator.
    pub scale: Option<u32>,
}

fn identifier(object: &Object) -> FeatureId {
    let (agency, number, subdivision) = object.identifier;
    FeatureId {
        agency,
        number,
        subdivision,
    }
}

pub(super) fn build(
    records: &Records,
    general: &General,
    spatial: &mut Spatial,
    warnings: &mut Vec<Warning>,
) -> Result<Built, Refusal> {
    let mut identifiers = HashMap::new();
    for object in &records.features {
        if identifiers.insert(object.id, identifier(object)).is_some() {
            return Err(refusal(Some(object.record), Damage::DuplicateName.into()));
        }
    }
    let mut features = Vec::with_capacity(records.features.len());
    let mut scale: Option<u32> = None;
    for object in &records.features {
        let at = |bad| refusal(Some(object.record), bad);
        let name = general
            .classes
            .get(&object.class)
            .ok_or_else(|| at(Damage::Field.into()))?;
        let class = codes::class(name);
        let (mut values, attributes) = values(object, warnings);
        if class == Class::Coverage {
            values.coverage_category = Value::Given(1);
            let asked = object
                .attributes
                .iter()
                .find(|a| a.plain == "optimumDisplayScale")
                .and_then(|a| a.text.parse().ok())
                .filter(|&asked| asked > 0);
            scale = scale.into_iter().chain(asked).min();
        }
        let mut links = Vec::new();
        for link in &object.links {
            let association = general.feature_associations.get(&link.association);
            let (Some(_), Some(&target)) = (association, identifiers.get(&link.target)) else {
                warnings.push(Warning::LinkToNothing {
                    update: 0,
                    record: object.record,
                });
                continue;
            };
            let relation = match general.roles.get(&link.role).map(String::as_str) {
                Some("theEquipment") => Relation::Slave,
                Some("supports") => Relation::Master,
                _ => Relation::Peer,
            };
            links.push(Link { target, relation });
        }
        features.push(Feature {
            id: identifier(object),
            class,
            source: Code::Name(name.as_str().into()),
            name: name.as_str().into(),
            geometry: geometry(object, spatial).map_err(at)?,
            values,
            attributes,
            written: Vec::new(),
            links,
        });
    }
    Ok(Built { features, scale })
}

/// The typed values of a feature, and every other attribute as written.
fn values(object: &Object, warnings: &mut Vec<Warning>) -> (Values, Vec<Attribute>) {
    let mut values = Values::default();
    let mut attributes = Vec::new();
    let mut typed: Vec<(Typed, &Written)> = Vec::new();
    for written in &object.attributes {
        match codes::typed(&written.plain) {
            Some(which) => typed.push((which, written)),
            None => attributes.push(kept(written)),
        }
    }
    let mut done: Vec<Typed> = Vec::new();
    for &(which, _) in &typed {
        if done.contains(&which) {
            continue;
        }
        done.push(which);
        let all: Vec<&Written> = typed
            .iter()
            .filter(|(other, _)| *other == which)
            .map(|&(_, written)| written)
            .collect();
        if values.set(which, &combined(which, &all)).is_err() {
            for written in all {
                warnings.push(Warning::Unreadable {
                    update: 0,
                    record: object.record,
                    attribute: written.code,
                });
                attributes.push(kept(written));
            }
        }
    }
    (values, attributes)
}

fn kept(written: &Written) -> Attribute {
    Attribute {
        code: Code::Name(written.path.as_str().into()),
        text: written.text.clone(),
        national: false,
    }
}

/// The one text of a typed value that may be written more than once: the list of qualities, the
/// worst zone of confidence, the least clearance. Otherwise two that differ are neither.
fn combined(which: Typed, all: &[&Written]) -> String {
    let texts = || all.iter().map(|w| w.text.as_str());
    let first = texts().next().unwrap_or_default();
    if texts().all(|text| text == first) {
        return first.to_owned();
    }
    let number = |text: &&str| text.parse::<f64>().ok().filter(|n| n.is_finite());
    let numbers: Option<Vec<f64>> = texts().map(|t| number(&t)).collect();
    let pick = |worse: fn(f64, f64) -> f64| {
        numbers
            .as_ref()
            .and_then(|n| n.iter().copied().reduce(worse))
            .map(|n| n.to_string())
    };
    let chosen = match which {
        Typed::SoundingQuality => Some(texts().collect::<Vec<_>>().join(",")),
        Typed::ZoneOfConfidence => pick(f64::max),
        Typed::VerticalClearance
        | Typed::ClosedClearance
        | Typed::OpenClearance
        | Typed::SafeClearance
        | Typed::HorizontalClearance => pick(f64::min),
        _ => None,
    };
    // Text that no value is read from, so that the value is unknown.
    chosen.unwrap_or_else(|| "?".to_owned())
}

fn geometry(object: &Object, spatial: &mut Spatial) -> Result<Geometry, Bad> {
    let Some(&(first, _)) = object.spatial.first() else {
        return Ok(Geometry::None);
    };
    let alone = object.spatial.len() == 1;
    let mut geometry = match first.0 {
        POINT if alone => Geometry::Point(short(spatial.points.get(&first.1).copied())?),
        MULTI_POINT => Geometry::Soundings(
            object
                .spatial
                .iter()
                .map(|&((kind, id), _)| {
                    spatial
                        .multi_points
                        .get(&id)
                        .copied()
                        .filter(|_| kind == MULTI_POINT)
                        .ok_or(Bad::from(Damage::Pointer))
                })
                .collect::<Result<_, _>>()?,
        ),
        CURVE | COMPOSITE => {
            let parts: Vec<Use> = object
                .spatial
                .iter()
                .map(|&(name, orientation)| Use {
                    name,
                    reversed: orientation == 2,
                })
                .collect();
            // A surface or point here is no curve, so it is not found.
            let run = spatial.expand(&parts)?;
            Geometry::Lines(runs(spatial, run))
        }
        SURFACE if alone => {
            let surface = spatial.surfaces.get(&first.1).ok_or(Damage::Pointer)?;
            Geometry::Area {
                outer: surface.outer.clone(),
                holes: surface.holes.clone(),
            }
        }
        _ => return Err(Damage::Pointer.into()),
    };
    mask(object, spatial, &mut geometry)?;
    Ok(geometry)
}

/// Edges in order, split where one does not start at the node the last ended at.
fn runs(spatial: &Spatial, uses: Run) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut at = None;
    for used in uses {
        let (from, to) = spatial.ends_of(used);
        match runs.last_mut() {
            Some(run) if at == Some(from) => run.push(used),
            _ => runs.push(vec![used]),
        }
        at = Some(to);
    }
    runs
}

/// Marks the edges that the feature says are cut by the data limit or not to be drawn.
fn mask(object: &Object, spatial: &mut Spatial, geometry: &mut Geometry) -> Result<(), Bad> {
    if object.masks.is_empty() {
        return Ok(());
    }
    // Whether each edge lies on the data limit and whether it is not drawn.
    let mut marks: HashMap<usize, (bool, bool)> = HashMap::new();
    for &(name, indicator) in &object.masks {
        for used in spatial.expand(&[Use {
            name,
            reversed: false,
        }])? {
            let mark = marks.entry(used.edge).or_default();
            mark.0 |= indicator == 1;
            mark.1 |= indicator == 2;
        }
    }
    let apply = |used: &mut EdgeUse| {
        if let Some(&(limit, masked)) = marks.get(&used.edge) {
            used.data_limit |= limit;
            used.masked |= masked;
        }
    };
    match geometry {
        Geometry::Lines(lines) => lines.iter_mut().flatten().for_each(apply),
        Geometry::Area { outer, holes } => outer
            .iter_mut()
            .chain(holes.iter_mut().flatten())
            .for_each(apply),
        Geometry::None | Geometry::Point(_) | Geometry::Soundings(_) => {}
    }
    Ok(())
}
