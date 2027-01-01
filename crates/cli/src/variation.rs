//! The `variation` command (SPEC-0148, criterion 12) and the `magnetic` ones (SPEC-0174).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_api::{Magnetic, MagneticUpdate, ModelKind, ModelUpdated, Position, When};

/// What is asked about the magnetic model.
pub enum Model {
    /// The model that answers today.
    Status,
    /// Fetch a newer one.
    Update(ModelKind),
}

/// `magnetic status` or `magnetic update [high]`.
pub fn model_request(arguments: &[OsString]) -> Option<Model> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    match words.as_slice() {
        ["status"] => Some(Model::Status),
        ["update"] => Some(Model::Update(ModelKind::Standard)),
        ["update", "high"] => Some(Model::Update(ModelKind::High)),
        _ => None,
    }
}

/// Now, by the computer's clock.
fn today() -> When {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    When::Utc(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn print(line: &str) -> Result<(), String> {
    match writeln!(io::stdout(), "{line}") {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Err(format!("the output could not be written: {error}"))
        }
        _ => Ok(()),
    }
}

/// What an update did, as it is printed.
fn done(updated: &ModelUpdated) -> String {
    match updated {
        ModelUpdated::UpToDate => "the magnetic model is up to date".to_owned(),
        ModelUpdated::Replaced { saved, today } => format!(
            "magnetic model {} saved, until {:.0}; today's is {}; a running engine reads it too",
            saved.name, saved.valid_until, today.name
        ),
    }
}

/// Prints the model in force, or what an update did.
pub fn run_model(data: &Path, request: &Model) -> Result<(), String> {
    let magnetic = engine::magnetic(data);
    if let Some(problem) = magnetic.problem() {
        crate::say(&problem);
    }
    let line = match request {
        Model::Status => {
            let model = magnetic
                .model(&today())
                .map_err(|error| error.to_string())?
                .ok_or("there is no magnetic model")?;
            format!(
                "magnetic model {}, until {:.0}",
                model.name, model.valid_until
            )
        }
        Model::Update(kind) => done(
            &magnetic
                .update_magnetic_model(*kind)
                .map_err(|error| error.to_string())?,
        ),
    };
    print(&line)
}

/// The position and date asked for; no date means today.
pub fn request(arguments: &[OsString]) -> Option<(Position, Option<When>)> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    let (latitude, longitude, date) = match words.as_slice() {
        [latitude, longitude] => (latitude, longitude, None),
        [latitude, longitude, time] => (
            latitude,
            longitude,
            Some(crate::values::time(time, "T00:00:00Z")?),
        ),
        _ => return None,
    };
    let position = Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?).ok()?;
    Some((position, date))
}

/// Prints the variation at the position on the date.
pub fn run(data: &Path, position: Position, when: Option<&When>) -> Result<(), String> {
    let when = when.cloned().unwrap_or_else(today);
    let magnetic = engine::magnetic(data);
    if let Some(problem) = magnetic.problem() {
        crate::say(&problem);
    }
    let found = magnetic
        .variation(position, &when)
        .map_err(|error| error.to_string())?;
    let model = magnetic
        .model(&when)
        .map_err(|error| error.to_string())?
        .ok_or("there is no magnetic model")?;
    let degrees = found.variation.degrees();
    let side = if degrees < 0.0 { 'W' } else { 'E' };
    let mut line = format!(
        "variation {:.2} deg {side}, uncertainty {:.2} deg, {} until {:.0}",
        degrees.abs(),
        found.uncertainty.degrees(),
        model.name,
        model.valid_until
    );
    if found.out_of_date {
        line.push_str(", model out of date");
    }
    if found.compass_unreliable {
        line.push_str(", compass unreliable here");
    }
    print(&line)
}

#[cfg(test)]
mod tests {
    use engine_api::{MagneticModel, ModelUpdated};

    // SPEC-0174 criterion 9.
    #[test]
    fn what_an_update_did_is_said() {
        assert_eq!(
            super::done(&ModelUpdated::UpToDate),
            "the magnetic model is up to date"
        );
        let model = |name: &str, valid_until| MagneticModel {
            name: name.to_owned(),
            valid_until,
        };
        let said = super::done(&ModelUpdated::Replaced {
            saved: model("WMM-2030", 2035.0),
            today: model("WMM-2025", 2030.0),
        });
        assert!(
            said.starts_with("magnetic model WMM-2030 saved, until 2035; today's is WMM-2025;"),
            "{said}"
        );
    }
}
