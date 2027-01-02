//! ICON-EU from DWD's open data: a file of the whole domain for each quantity and hour, and the
//! positions of the cells once for a run (SPEC-0225).

use engine_api::{Area, utc_text};
use ingest::grib::Quantity;

use super::line::Line;
use crate::download::Failed;

#[cfg(test)]
mod tests;

/// The largest file taken: one of the whole domain is about 1 MB.
const MOST_FILE: u64 = 5 * 1024 * 1024;

/// The area of the model.
pub(super) const AREA: Area = Area {
    south: 29.5,
    north: 70.5,
    west: -23.5,
    east: 62.5,
};

/// The quantities asked of a forecast hour, by DWD's names and ours.
const WANTED: [(&str, Quantity); 10] = [
    ("U_10M", Quantity::WindEastward),
    ("V_10M", Quantity::WindNorthward),
    ("PMSL", Quantity::Pressure),
    ("CLCT", Quantity::CloudCover),
    // The total since the run.
    ("TOT_PREC", Quantity::Precipitation),
    ("CLCL", Quantity::LowCloud),
    ("CLCM", Quantity::MiddleCloud),
    ("CLCH", Quantity::HighCloud),
    // The type of precipitation, from the significant weather.
    ("WW", Quantity::PrecipitationType),
    ("VMAX_10M", Quantity::Gust),
];

pub(super) fn wanted(hour: u32) -> impl Iterator<Item = (&'static str, Quantity)> {
    // The gust is the maximum of the hour before, so hour 0 has none.
    WANTED.into_iter().take(if hour == 0 { 9 } else { 10 })
}

/// The positions of the cells, fetched once for a run: the files of their latitudes and longitudes.
#[derive(Debug, Default)]
pub(super) struct Positions(Option<(i64, Vec<u8>)>);

impl Positions {
    /// The GRIB2 messages of one forecast hour with the positions of the cells before them, and the
    /// bytes received.
    pub(super) fn answer(
        &mut self,
        line: &mut Line<'_>,
        address: &str,
        run: i64,
        hour: u32,
    ) -> Result<(Vec<u8>, u64), Failed> {
        let time: String = utc_text(run).chars().take(16).collect();
        let time = time.replace(':', "%3A");
        let file = |line: &mut Line<'_>, quantity: &str, hour: u32| {
            let address = format!(
                "{address}/weather/nwp/v1/m/icon-eu/p/{quantity}/r/{time}/s/PT{hour:03}H00M.grib2"
            );
            line.get(&address, MOST_FILE)
        };
        let mut received = 0;
        let mut grib = match &self.0 {
            Some((known, positions)) if *known == run => positions.clone(),
            _ => {
                let mut positions = file(line, "CLAT", 0)?;
                positions.extend(file(line, "CLON", 0)?);
                received += positions.len() as u64;
                self.0 = Some((run, positions.clone()));
                positions
            }
        };
        for (quantity, _) in wanted(hour) {
            let field = file(line, quantity, hour)?;
            received += field.len() as u64;
            grib.extend(field);
        }
        Ok((grib, received))
    }
}
