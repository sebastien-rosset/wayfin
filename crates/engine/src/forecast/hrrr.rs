//! HRRR from NOAA's GRIB filter (SPEC-0224).

use engine_api::{Area, utc_text};
use ingest::grib::Quantity;

#[cfg(test)]
mod tests;

/// Asked on each side beyond the area, in degrees, so that resampling leaves no gap at its edges.
const MARGIN: f64 = 0.1;

/// The quantities asked for.
pub(super) const WANTED: [Quantity; 4] = [
    Quantity::WindEastward,
    Quantity::WindNorthward,
    Quantity::Gust,
    Quantity::Pressure,
];

/// The program of the filter and what it is asked.
pub(super) fn query(run: i64, hour: u32, area: Area) -> String {
    let time = utc_text(run);
    let day: String = time.chars().take(10).filter(char::is_ascii_digit).collect();
    let cycle: String = time.chars().skip(11).take(2).collect();
    // Whole millionths, so that no address ends in a long tail of digits.
    let degrees = |angle: f64| (angle * 1e6).round() / 1e6;
    format!(
        "filter_hrrr_2d.pl?dir=%2Fhrrr.{day}%2Fconus&file=hrrr.t{cycle}z.wrfsfcf{hour:02}.grib2\
         &var_UGRD=on&var_VGRD=on&var_GUST=on&var_MSLMA=on&lev_10_m_above_ground=on\
         &lev_surface=on&lev_mean_sea_level=on&subregion=&leftlon={}&rightlon={}&toplat={}\
         &bottomlat={}",
        degrees(area.west - MARGIN),
        degrees(area.east + MARGIN),
        degrees(area.north + MARGIN),
        degrees(area.south - MARGIN)
    )
}
