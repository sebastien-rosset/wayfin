//! The chart queries of SPEC-0191: the store read, and `chart` asked what it says.

pub(crate) mod library;
#[cfg(test)]
mod tests;

use std::path::Path;

use chart::model::Header;
use chart::query::{AREA_CLASSES, DEPTH_CLASSES, Stored, area_answer, depth, search_box};
use database::chart::{ChartError, Found};
use engine_api::{
    Area, ChartCell, ChartClass, ChartFeatures, ChartQueryError, ChartRead, CheckLimits,
    CheckPoint, DepthAnswer, Distance, MAX_CHART_FEATURES, MAX_DEPTH_RADIUS_METRES, Position,
    RouteCheck,
};
use route::check::{Source, check};

/// The chart store of one data directory.
#[derive(Debug)]
pub(crate) struct Charts {
    store: database::chart::Charts,
}

impl Charts {
    pub(crate) fn open(data: &Path) -> Result<Self, ChartQueryError> {
        Ok(Self {
            store: database::chart::Charts::open(data).map_err(told)?,
        })
    }
}

fn told(error: ChartError) -> ChartQueryError {
    match error {
        ChartError::BadArea => ChartQueryError::BadRequest,
        ChartError::TooMany => ChartQueryError::TooMany,
        ChartError::Unreadable(why) => ChartQueryError::Unreadable(why),
        ChartError::Failed(why) => ChartQueryError::Failed(why),
        // Only an addition can meet it.
        ChartError::OtherAgency => ChartQueryError::Failed("the cell is another's".to_owned()),
    }
}

fn stored(found: &[Found]) -> Vec<Stored<'_>> {
    found
        .iter()
        .map(|one| Stored {
            cell: &one.cell,
            place: one.place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect()
}

impl Source for Charts {
    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let (found, cells) = self.store.read(area, None, &[], usize::MAX).map_err(told)?;
        then(&stored(&found), &cells);
        Ok(())
    }
}

impl ChartRead for Charts {
    fn installed(&self) -> Result<Vec<ChartCell>, ChartQueryError> {
        self.store.cells().map_err(told)
    }

    fn features(
        &self,
        area: &Area,
        classes: Option<&[ChartClass]>,
    ) -> Result<ChartFeatures, ChartQueryError> {
        let (found, cells) = self
            .store
            .read(area, classes, &AREA_CLASSES, MAX_CHART_FEATURES)
            .map_err(told)?;
        Ok(area_answer(area, &stored(&found), &cells, classes))
    }

    fn depth(&self, position: Position, within: Distance) -> Result<DepthAnswer, ChartQueryError> {
        if !(0.0..=MAX_DEPTH_RADIUS_METRES).contains(&within.metres()) {
            return Err(ChartQueryError::BadRequest);
        }
        let area = search_box(position, within.metres());
        let (found, cells) = self
            .store
            .read(&area, Some(&DEPTH_CLASSES), &[], usize::MAX)
            .map_err(told)?;
        Ok(depth(position, within, &stored(&found), &cells))
    }

    fn check_route(
        &self,
        points: &[CheckPoint],
        limits: &CheckLimits,
    ) -> Result<RouteCheck, ChartQueryError> {
        check(points, limits, self)
    }
}
