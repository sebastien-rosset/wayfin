//! NOAA CO-OPS' answers about stations (SPEC-0256): untrusted bytes in, checked values out.

use engine_api::Position;
use envstore::harmonic::{Offsets, Shift};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// A station as a list names it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Listed {
    pub id: String,
    pub name: String,
    pub position: Position,
    /// The depth bin and its depth, m, of a current station; `None` for a tide station.
    pub bin: Option<(i64, Option<f64>)>,
    /// Whether it is given as offsets from another station (SPEC-0342).
    pub subordinate: bool,
}

/// A subordinate station's offsets and what they are from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Subordinate {
    /// The id of the reference station, and of a current station its depth bin.
    pub reference: String,
    pub bin: Option<i64>,
    /// The flood direction of a current station, radians.
    pub flood: Option<f64>,
    pub offsets: Offsets,
}

/// The constants of a station: names, amplitudes in m or m/s and Greenwich phases in radians.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Constants {
    pub constituents: Vec<(String, f64, f64)>,
    /// The mean flow and the flood direction, of a current station.
    pub flow: Option<(f64, f64)>,
}

fn parsed(bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|error| format!("not an answer: {error}"))
}

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("no list of {key}"))
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key].as_str().ok_or_else(|| format!("no {key}"))
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    value[key].as_f64().ok_or_else(|| format!("no {key}"))
}

fn units(value: &Value, expected: &str) -> Result<(), String> {
    let units = text(value, "units")?;
    if units == expected {
        Ok(())
    } else {
        Err(format!("its units are {units}, not {expected}"))
    }
}

/// An id goes into an address, so it may hold nothing that means something there.
fn id(value: &Value) -> Option<String> {
    let id = value["id"].as_str()?;
    let fits =
        (1..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    fits.then(|| id.to_owned())
}

fn place(value: &Value) -> Option<Position> {
    Position::from_degrees(value["lat"].as_f64()?, value["lng"].as_f64()?).ok()
}

/// The tide stations of a list: those that are tidal. An entry that is not one is passed over.
pub(crate) fn tide_stations(bytes: &[u8]) -> Result<Vec<Listed>, String> {
    let value = parsed(bytes)?;
    Ok(list(&value, "stations")?
        .iter()
        .filter(|station| station["tidal"].as_bool() == Some(true))
        .filter_map(|station| {
            Some(Listed {
                id: id(station)?,
                name: station["name"].as_str()?.to_owned(),
                position: place(station)?,
                bin: None,
                subordinate: false,
            })
        })
        .collect())
}

/// The subordinate tide stations of a list.
pub(crate) fn tide_subordinates(bytes: &[u8]) -> Result<Vec<Listed>, String> {
    let value = parsed(bytes)?;
    Ok(list(&value, "stations")?
        .iter()
        .filter(|station| station["type"].as_str() == Some("S"))
        .filter_map(|station| {
            Some(Listed {
                id: id(station)?,
                name: station["name"].as_str()?.to_owned(),
                position: place(station)?,
                bin: None,
                subordinate: true,
            })
        })
        .collect())
}

/// The current stations of a list, each once, at its shallowest depth: those that have constants of
/// their own (type H) and the subordinate ones (type S). Weak and variable ones are passed over.
pub(crate) fn current_stations(bytes: &[u8]) -> Result<Vec<Listed>, String> {
    let value = parsed(bytes)?;
    let mut found: std::collections::BTreeMap<String, Listed> = std::collections::BTreeMap::new();
    for station in list(&value, "stations")? {
        let subordinate = match station["type"].as_str() {
            Some("H") => false,
            Some("S") => true,
            _ => continue,
        };
        let (Some(id), Some(name), Some(position), Some(bin)) = (
            id(station),
            station["name"].as_str(),
            place(station),
            station["currbin"].as_i64(),
        ) else {
            continue;
        };
        let depth = station["depth"].as_f64();
        // Its own constants come before offsets, then the shallowest depth.
        let better = |other: &Listed| {
            if subordinate != other.subordinate {
                return !subordinate;
            }
            match (depth, other.bin.and_then(|(_, depth)| depth)) {
                (Some(new), Some(old)) => new < old,
                (new, old) => new.is_some() && old.is_none(),
            }
        };
        if found.get(&id).is_none_or(better) {
            found.insert(
                id.clone(),
                Listed {
                    id,
                    name: name.to_owned(),
                    position,
                    bin: Some((bin, depth)),
                    subordinate,
                },
            );
        }
    }
    Ok(found.into_values().collect())
}

/// The longest a turn is moved, minutes; NOAA's offsets are within a day.
const MOST_MINUTES: f64 = 24.0 * 60.0;

/// An offset in minutes, as milliseconds.
fn minutes(value: &Value, key: &str) -> Result<i64, String> {
    let minutes = number(value, key)?;
    if minutes.abs() <= MOST_MINUTES {
        // Within a day, so the cast is exact to the millisecond.
        #[allow(clippy::cast_possible_truncation)]
        Ok((minutes * 60_000.0).round() as i64)
    } else {
        Err(format!("{key} is too large"))
    }
}

/// A ratio of heights or speeds.
fn ratio(value: &Value, key: &str) -> Result<f64, String> {
    let ratio = number(value, key)?;
    if (0.0..=20.0).contains(&ratio) {
        Ok(ratio)
    } else {
        Err(format!("{key} is not a ratio"))
    }
}

fn reference(value: &Value) -> Result<String, String> {
    id(&serde_json::json!({ "id": value["refStationId"] })).ok_or_else(|| "no reference".to_owned())
}

/// The offsets of a subordinate tide station.
pub(crate) fn tide_offsets(bytes: &[u8]) -> Result<Subordinate, String> {
    let value = parsed(bytes)?;
    let ratios = match text(&value, "heightAdjustedType")? {
        "R" => true,
        "F" => false,
        other => return Err(format!("heights adjusted as {other} are not read")),
    };
    let height = |key: &str| {
        if ratios {
            ratio(&value, key)
        } else {
            // A fixed difference is in feet, whatever units are asked for.
            let feet = number(&value, key)?;
            if feet.abs() <= 100.0 {
                Ok(feet * 0.3048)
            } else {
                Err(format!("{key} is too large"))
            }
        }
    };
    let shift = |time: &str, value_of: &str| {
        Ok::<_, String>(Shift {
            time: minutes(&value, time)?,
            value: height(value_of)?,
        })
    };
    Ok(Subordinate {
        reference: reference(&value)?,
        bin: None,
        flood: None,
        offsets: Offsets::Tide {
            high: shift("timeOffsetHighTide", "heightOffsetHighTide")?,
            low: shift("timeOffsetLowTide", "heightOffsetLowTide")?,
            ratio: ratios,
        },
    })
}

/// The offsets of a subordinate current station.
pub(crate) fn current_offsets(bytes: &[u8]) -> Result<Subordinate, String> {
    let value = parsed(bytes)?;
    let shift = |time: &str, amplitude: &str| {
        Ok::<_, String>(Shift {
            time: minutes(&value, time)?,
            value: ratio(&value, amplitude)?,
        })
    };
    Ok(Subordinate {
        reference: reference(&value)?,
        bin: Some(
            value["refStationBin"]
                .as_i64()
                .ok_or_else(|| "no refStationBin".to_owned())?,
        ),
        flood: Some(number(&value, "meanFloodDir")?.to_radians()),
        offsets: Offsets::Stream {
            before_flood: minutes(&value, "sbfTimeAdjMin")?,
            flood: shift("mfcTimeAdjMin", "mfcAmpAdj")?,
            before_ebb: minutes(&value, "sbeTimeAdjMin")?,
            ebb: shift("mecTimeAdjMin", "mecAmpAdj")?,
        },
    })
}

/// The constants of a tide station.
pub(crate) fn tide_constants(bytes: &[u8]) -> Result<Constants, String> {
    let value = parsed(bytes)?;
    units(&value, "meters")?;
    let constituents = list(&value, "HarmonicConstituents")?
        .iter()
        .map(|one| {
            Ok((
                text(one, "name")?.to_owned(),
                number(one, "amplitude")?,
                number(one, "phase_GMT")?.to_radians(),
            ))
        })
        .collect::<Result<_, String>>()?;
    Ok(Constants {
        constituents,
        flow: None,
    })
}

/// The constants of a current station along its major axis, in m/s.
pub(crate) fn current_constants(bytes: &[u8], bin: i64) -> Result<Constants, String> {
    let value = parsed(bytes)?;
    units(&value, "meters, centimeters/second")?;
    let mut flow = None;
    let mut constituents = Vec::new();
    for one in list(&value, "HarmonicConstituents")? {
        if one["binNbr"].as_i64() != Some(bin) {
            continue;
        }
        flow = Some((
            number(one, "majorMeanSpeed")? / 100.0,
            number(one, "azi")?.to_radians(),
        ));
        constituents.push((
            text(one, "constituentName")?.to_owned(),
            number(one, "majorAmplitude")? / 100.0,
            number(one, "majorPhaseGMT")?.to_radians(),
        ));
    }
    Ok(Constants { constituents, flow })
}

/// The heights of mean sea level and, where it is stated, of mean high water above mean lower low
/// water, m.
pub(crate) fn levels(bytes: &[u8]) -> Result<(f64, Option<f64>), String> {
    let value = parsed(bytes)?;
    units(&value, "meters")?;
    let datums = list(&value, "datums")?;
    let datum = |name: &str| {
        datums
            .iter()
            .find(|datum| datum["name"].as_str() == Some(name))
            .and_then(|datum| datum["value"].as_f64())
            .ok_or_else(|| format!("no datum {name}"))
    };
    let low = datum("MLLW")?;
    let high = datum("MHW").ok().map(|high| high - low);
    Ok((datum("MSL")? - low, high))
}

/// Every parser over the same bytes, for the fuzz target.
pub(crate) fn fuzz(bytes: &[u8]) {
    let _ = tide_stations(bytes);
    let _ = current_stations(bytes);
    let _ = tide_constants(bytes);
    let _ = current_constants(bytes, 1);
    let _ = levels(bytes);
    let _ = tide_subordinates(bytes);
    let _ = tide_offsets(bytes);
    let _ = current_offsets(bytes);
}
