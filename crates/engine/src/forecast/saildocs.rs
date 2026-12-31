//! The text of a request to Saildocs, which answers an email with a GRIB file (SPEC-0253).

use engine_api::{Download, EmailRequest, ForecastError, ForecastModel};

#[cfg(test)]
mod tests;

const ADDRESS: &str = "query@saildocs.com";
/// The grid spacings asked for, degrees.
const SPACINGS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
/// The hours between forecast times asked for.
const STEPS: [u32; 4] = [3, 6, 12, 24];

pub(super) fn request(wanted: &Download, spacing: f64) -> Result<EmailRequest, ForecastError> {
    let refused = |why: &str| Err(ForecastError::BadRequest(why.to_owned()));
    let Download {
        model,
        area,
        wind,
        waves,
        hours,
        step,
    } = *wanted;
    // The name in the request, the wind quantities and the furthest hour.
    let (name, winds, most) = match model {
        ForecastModel::Gfs => ("GFS", "WIND,PRMSL,GUST", 180),
        ForecastModel::Ifs => ("ECMWF", "WIND,MSLP", 144),
        _ => return refused("only GFS and IFS are asked by email"),
    };
    let latitude = |degrees: f64| (-90.0..=90.0).contains(&degrees);
    let longitude = |degrees: f64| (-180.0..=180.0).contains(&degrees);
    if !(latitude(area.south) && latitude(area.north) && area.south < area.north) {
        return refused("the south of the area is not below its north, both from -90 to 90");
    }
    if !(longitude(area.west) && longitude(area.east)) {
        return refused("the west and the east of the area are from -180 to 180");
    }
    if !(wind || waves) {
        return refused("neither wind nor waves are asked for");
    }
    if !SPACINGS.contains(&spacing) {
        return refused("the spacing is 0.25, 0.5, 1 or 2 degrees");
    }
    if !(STEPS.contains(&step) && hours >= step && hours <= most && hours.is_multiple_of(step)) {
        return refused(
            "the step is 3, 6, 12 or 24 hours, and the hours a multiple of it, at most 180 for \
             GFS and 144 for IFS",
        );
    }
    let (south, north) = (area.south.floor(), area.north.ceil());
    let (west, east) = (area.west.floor(), area.east.ceil());
    // From the edges as given: widened past a whole turn, an area would come out as a strip.
    let mut given = (area.east - area.west).rem_euclid(360.0);
    if given <= 0.0 && area.east > area.west {
        given = 360.0;
    }
    let width = given + (area.west - west) + (east - area.east);
    if !(given > 0.0 && width < 360.0) {
        return refused("the area has no width, or goes around the world");
    }

    let north_south = |degrees: f64| {
        let side = if degrees < 0.0 { 'S' } else { 'N' };
        format!("{}{side}", degrees.abs())
    };
    let east_west = |degrees: f64| {
        let side = if degrees < 0.0 { 'W' } else { 'E' };
        format!("{}{side}", degrees.abs())
    };
    let times = if hours == step {
        format!("0,{step}")
    } else {
        format!("0,{step}..{hours}")
    };
    let waved = "HTSGW,DIRPW,PERPW";
    let quantities = match (wind, waves) {
        (true, true) => format!("{winds},{waved}"),
        (true, false) => winds.to_owned(),
        _ => waved.to_owned(),
    };
    let body = format!(
        "send {name}:{},{},{},{}|{spacing},{spacing}|{times}|{quantities}",
        north_south(south),
        north_south(north),
        east_west(west),
        east_west(east),
    );

    // Wind is two values, its components; pressure, gust and each wave quantity one.
    let values = u64::from(wind) * (winds.split(',').count() as u64 + 1) + u64::from(waves) * 3;
    // The area and the spacing are limited above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let points = |degrees: f64| (degrees / spacing).floor() as u64 + 1;
    let all = points(north - south) * points(width) * u64::from(hours / step + 1) * values;
    Ok(EmailRequest {
        to: ADDRESS.to_owned(),
        body,
        estimated_bytes: all * 3 / 2,
    })
}
