//! HRRR from NOAA's GRIB filter (SPEC-0224).

use engine_api::{Area, utc_text};
use ingest::grib::Quantity;

#[cfg(test)]
mod tests;

/// Asked on each side beyond the area, in degrees, so that resampling leaves no gap at its edges.
const MARGIN: f64 = 0.1;

/// The area around HRRR's grid.
pub(super) const AREA: Area = Area {
    south: 21.1,
    north: 52.6,
    west: -134.1,
    east: -60.9,
};

/// The west and the east to ask for: the filter takes none that are outside its grid or wrap.
fn longitudes(area: Area) -> (f64, f64) {
    let inside = |longitude: f64, otherwise| {
        if (AREA.west..=AREA.east).contains(&longitude) {
            longitude
        } else {
            otherwise
        }
    };
    let west = inside(area.west - MARGIN, AREA.west);
    let east = inside(area.east + MARGIN, AREA.east);
    // An area around the world from within the grid reaches both of its sides.
    if west < east {
        (west, east)
    } else {
        (AREA.west, AREA.east)
    }
}

/// The quantities asked for.
pub(super) const WANTED: [Quantity; 14] = [
    Quantity::WindEastward,
    Quantity::WindNorthward,
    Quantity::Gust,
    Quantity::Pressure,
    Quantity::CloudCover,
    Quantity::PrecipitationRate,
    Quantity::LowCloud,
    Quantity::MiddleCloud,
    Quantity::HighCloud,
    Quantity::Visibility,
    Quantity::RainFlag,
    Quantity::FreezingRainFlag,
    Quantity::IcePelletsFlag,
    Quantity::SnowFlag,
];

/// The program of the filter and what it is asked.
pub(super) fn query(run: i64, hour: u32, area: Area) -> String {
    let time = utc_text(run);
    let day: String = time.chars().take(10).filter(char::is_ascii_digit).collect();
    let cycle: String = time.chars().skip(11).take(2).collect();
    // Whole millionths, so that no address ends in a long tail of digits.
    let degrees = |angle: f64| (angle * 1e6).round() / 1e6;
    let (west, east) = longitudes(area);
    format!(
        "filter_hrrr_2d.pl?dir=%2Fhrrr.{day}%2Fconus&file=hrrr.t{cycle}z.wrfsfcf{hour:02}.grib2\
         &var_UGRD=on&var_VGRD=on&var_GUST=on&var_MSLMA=on&var_TCDC=on&var_PRATE=on\
         &var_LCDC=on&var_MCDC=on&var_HCDC=on&var_VIS=on\
         &var_CRAIN=on&var_CFRZR=on&var_CICEP=on&var_CSNOW=on\
         &lev_10_m_above_ground=on&lev_surface=on&lev_mean_sea_level=on\
         &lev_entire_atmosphere=on&lev_low_cloud_layer=on\
         &lev_middle_cloud_layer=on&lev_high_cloud_layer=on&subregion=&leftlon={}&rightlon={}&toplat={}\
         &bottomlat={}",
        degrees(west),
        degrees(east),
        degrees((area.north + MARGIN).min(AREA.north)),
        degrees((area.south - MARGIN).max(AREA.south))
    )
}
