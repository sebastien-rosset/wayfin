//! A file as the fields of the forecast store (SPEC-0261): bytes in, fields or a refusal out. Which
//! program runs this is the caller's choice.

use engine_api::{CurrentDepth, Measure, Source, WaterProduct, WaterRun};
use envstore::field::Field;
use envstore::grid::Grid;
use envstore::sample::Component;

use crate::{Dataset, DepthKind, Product, Refusal, Values};

/// The fields of a file, one time step decoded at a time. A current gives two for each step.
#[derive(Debug)]
pub struct Fields {
    data: Dataset,
    source: Source,
    step: usize,
    /// The northward component of the step whose eastward one was just given.
    pending: Option<Field>,
}

impl Dataset {
    /// The file as fields to keep. Its run is known by its first step; a file that gives no issue
    /// time counts as issued then.
    #[must_use]
    pub fn fields(self) -> Fields {
        let start = self.times().first().copied().unwrap_or_default();
        let issued = self.issued().unwrap_or(start);
        let product = match self.product() {
            Product::SurfaceCurrent { depth, kind } => WaterProduct::Current {
                depth: f64::from(depth),
                kind: match kind {
                    DepthKind::LayerAverage => CurrentDepth::LayerAverage,
                    DepthKind::BelowSurface => CurrentDepth::BelowSurface,
                    DepthKind::BelowDatum => CurrentDepth::BelowDatum,
                    DepthKind::AboveBottom => CurrentDepth::AboveBottom,
                },
            },
            Product::WaterLevel { datum, epsg } => WaterProduct::Level { datum, epsg },
        };
        let source = Source::Water(WaterRun {
            product,
            area: self.area(),
            start: millis(start),
            issued: millis(issued),
        });
        Fields {
            data: self,
            source,
            step: 0,
            pending: None,
        }
    }
}

impl Dataset {
    /// The name of its area; its south-western point for a file that names none, so that unnamed
    /// forecasts of different waters are not taken for one.
    fn area(&self) -> String {
        if self.name().is_empty() {
            let grid = self.grid();
            format!("unnamed at {:.3} {:.3}", grid.south, grid.west)
        } else {
            self.name().to_owned()
        }
    }
}

fn millis(seconds: i64) -> i64 {
    seconds.saturating_mul(1_000)
}

impl Fields {
    fn field(&self, component: Component, valid: i64, values: Vec<Option<f32>>) -> Field {
        let grid = self.data.grid();
        Field {
            source: self.source.clone(),
            component,
            valid: millis(valid),
            interval_start: None,
            grid: Grid {
                south: grid.south,
                west: grid.west,
                latitude_step: grid.latitude_step,
                longitude_step: grid.longitude_step,
                rows: grid.rows,
                columns: grid.columns,
            },
            values,
        }
    }
}

impl Iterator for Fields {
    type Item = Result<Field, Refusal>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(north) = self.pending.take() {
            return Some(Ok(north));
        }
        let valid = *self.data.times().get(self.step)?;
        let values = self.data.values(self.step);
        self.step += 1;
        Some(values.map(|values| match values {
            Values::Currents(currents) => {
                let part = |of: fn(&crate::Current) -> f32| {
                    currents.iter().map(|c| c.as_ref().map(of)).collect()
                };
                self.pending =
                    Some(self.field(Component::CurrentNorthward, valid, part(|c| c.north)));
                self.field(Component::CurrentEastward, valid, part(|c| c.east))
            }
            Values::Heights(heights) => {
                self.field(Component::Scalar(Measure::WaterLevel), valid, heights)
            }
        }))
    }
}
