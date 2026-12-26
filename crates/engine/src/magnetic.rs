//! The magnetic model in force (SPEC-0148).

use std::io::{ErrorKind, Read};
use std::path::Path;

use engine_api::{Magnetic, MagneticError, MagneticModel};
use geodesy::magnetic::{Date, LegCourse, Model, Models, Variation};
use geodesy::{Distance, Leg, Position};

/// The file of a newer model in the data directory.
pub const FILE: &str = "WMM.COF";
/// The file of a high resolution model there.
pub const HIGH_FILE: &str = "WMMHR.COF";
/// Twice the file of a degree 133 model.
const MOST_BYTES: u64 = 1_048_576;

/// Whether the model comes before the instruments, by the value of the setting.
pub fn model_first(source: Option<&str>) -> bool {
    source != Some("instruments")
}

/// The model to use: of `built_in` and the files of the data directory, the one with the latest
/// epoch, among those the highest degree, and a file before `built_in`. With what is wrong with a
/// file that cannot be read or is older than `built_in`.
pub fn load(directory: &Path, built_in: Option<Model>) -> (Option<Model>, Option<String>) {
    let mut problems = Vec::new();
    let mut best: Option<Model> = None;
    for name in [FILE, HIGH_FILE] {
        match read(&directory.join(name)) {
            Ok(None) => {}
            Ok(Some(found)) => {
                if built_in
                    .as_ref()
                    .is_some_and(|own| found.epoch() < own.epoch())
                {
                    problems.push(format!("{name}: older than the built-in model"));
                } else if best.as_ref().is_none_or(|best| finer(&found, best)) {
                    best = Some(found);
                }
            }
            Err(why) => problems.push(format!("{name}: {why}")),
        }
    }
    let model = match (best, built_in) {
        (Some(file), Some(own)) if finer(&own, &file) => Some(own),
        (file, own) => file.or(own),
    };
    let problem = (!problems.is_empty()).then(|| problems.join("; "));
    (model, problem)
}

/// Whether a model is to be taken before another: of a later epoch, or of the same and a higher
/// degree.
fn finer(model: &Model, than: &Model) -> bool {
    model.epoch() > than.epoch()
        || (model.epoch() == than.epoch() && model.degree() > than.degree())
}

/// The model of a file, `None` when there is no file.
fn read(path: &Path) -> Result<Option<Model>, String> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(_) if bytes.len() as u64 > MOST_BYTES => Err("too long for a model".to_owned()),
        Ok(_) => Model::read(&bytes)
            .map(Some)
            .map_err(|error| error.to_string()),
    }
}

/// The models in force: the built-in ones, and `current`, which [`load`] chose.
pub fn models(current: Option<Model>) -> Models {
    let built_in = Models::built_in().unwrap_or_default();
    match current {
        Some(model) => built_in.with(model),
        None => built_in,
    }
}

/// The model in force as clients ask it.
#[derive(Debug)]
pub struct InForce {
    models: Models,
    problem: Option<String>,
}

impl InForce {
    /// What [`load`] found.
    pub fn new((model, problem): (Option<Model>, Option<String>)) -> Self {
        Self {
            models: models(model),
            problem,
        }
    }
}

impl Magnetic for InForce {
    fn model(&self, date: Date) -> Option<MagneticModel> {
        self.models.on(date).map(|model| MagneticModel {
            name: model.name().to_owned(),
            valid_until: model.valid_until(),
        })
    }

    fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    fn variation(&self, position: Position, date: Date) -> Result<Variation, MagneticError> {
        self.models
            .on(date)
            .ok_or(MagneticError::NoModel)?
            .variation(position, Distance::ZERO, date)
            .map_err(MagneticError::NoVariation)
    }

    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        date: Date,
    ) -> Result<LegCourse, MagneticError> {
        self.models
            .on(date)
            .ok_or(MagneticError::NoModel)?
            .course_at(leg, distance, Distance::ZERO, date)
            .map_err(MagneticError::NoCourse)
    }
}

#[cfg(test)]
mod tests;
