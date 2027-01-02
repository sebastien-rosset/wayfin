//! ECMWF open data, fetched by byte range and cut to an area (SPEC-0222).

use engine_api::{ForecastModel, Product, utc_text};
use ingest::grib::Quantity;

use super::line::Line;
use crate::download::Failed;

/// The largest index and the largest field taken: a global field at 0.25° is under 1 MB.
const MOST_INDEX: u64 = 1024 * 1024;
const MOST_FIELD: u64 = 5 * 1024 * 1024;

/// The quantities asked of a model, by ECMWF's names and ours.
pub(super) fn wanted(
    model: ForecastModel,
    product: Product,
) -> &'static [(&'static str, Quantity)] {
    match (product, model) {
        (Product::Waves, _) => &[
            ("swh", Quantity::WaveHeight),
            ("mwd", Quantity::MeanWaveDirection),
            ("mwp", Quantity::MeanWavePeriod),
            ("pp1d", Quantity::PeakWavePeriod),
        ],
        // AIFS has no gust.
        (Product::Wind, ForecastModel::Aifs) => &[
            ("10u", Quantity::WindEastward),
            ("10v", Quantity::WindNorthward),
            ("msl", Quantity::Pressure),
            ("tcc", Quantity::CloudCover),
            // AIFS has no rate, only the total since the run.
            ("tp", Quantity::Precipitation),
            ("lcc", Quantity::LowCloud),
            ("mcc", Quantity::MiddleCloud),
            ("hcc", Quantity::HighCloud),
        ],
        (Product::Wind, _) => &[
            ("10u", Quantity::WindEastward),
            ("10v", Quantity::WindNorthward),
            // From 93 to 144 h the gust of the last three hours is named `10fg3`.
            ("10fg|10fg3", Quantity::Gust),
            ("msl", Quantity::Pressure),
            ("tcc", Quantity::CloudCover),
            ("tprate", Quantity::PrecipitationRate),
            ("lcc", Quantity::LowCloud),
            ("mcc", Quantity::MiddleCloud),
            ("hcc", Quantity::HighCloud),
            ("ptype", Quantity::PrecipitationType),
        ],
    }
}

/// The GRIB2 messages of the quantities wanted of one forecast hour, and the bytes received.
pub(super) fn answer(
    line: &mut Line<'_>,
    address: &str,
    model: ForecastModel,
    product: Product,
    run: i64,
    hour: u32,
) -> Result<(Vec<u8>, u64), Failed> {
    let time = utc_text(run);
    let day: String = time.chars().take(10).filter(char::is_ascii_digit).collect();
    let cycle: String = time.chars().skip(11).take(2).collect();
    let name = if model == ForecastModel::Aifs {
        "aifs-single"
    } else {
        "ifs"
    };
    let stream = match product {
        Product::Wind => "oper",
        Product::Waves => "wave",
    };
    let file = format!(
        "{address}/{day}/{cycle}z/{name}/0p25/{stream}/{day}{cycle}0000-{hour}h-{stream}-fc"
    );
    let index = line.get(&format!("{file}.index"), MOST_INDEX)?;
    let mut received = index.len() as u64;
    let mut grib = Vec::new();
    for (offset, length) in ranges(&index, wanted(model, product))? {
        // The index says the run is there: a field that is not is a failure, not another run.
        let field = line
            .get_range(&format!("{file}.grib2"), offset, length)
            .map_err(|why| match why {
                Failed::Status(_) => Failed::Unusable(why.to_string()),
                why => why,
            })?;
        received += length;
        grib.extend(field);
    }
    Ok((grib, received))
}

/// Reads an index as a download does, for the fuzz target.
pub(crate) fn read_index(index: &[u8]) {
    for product in [Product::Wind, Product::Waves] {
        let _ = ranges(index, wanted(ForecastModel::Ifs, product));
    }
}

/// Where in the file each quantity wanted is, from its index of one JSON object a line.
fn ranges(index: &[u8], wanted: &[(&str, Quantity)]) -> Result<Vec<(u64, u64)>, Failed> {
    let unreadable = || Failed::Unusable("the index cannot be read".to_owned());
    let text = std::str::from_utf8(index).map_err(|_| unreadable())?;
    let lines = text
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| unreadable())?;
    wanted
        .iter()
        .map(|(name, _)| {
            let line = lines
                .iter()
                .find(|line| {
                    let param = line["param"].as_str();
                    name.split('|').any(|name| param == Some(name)) && line["levtype"] == "sfc"
                })
                .ok_or_else(|| Failed::Unusable(format!("the index lacks {name}")))?;
            match (line["_offset"].as_u64(), line["_length"].as_u64()) {
                (Some(_), Some(length)) if length > MOST_FIELD => Err(Failed::TooLarge),
                (Some(offset), Some(length)) => Ok((offset, length)),
                _ => Err(unreadable()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
