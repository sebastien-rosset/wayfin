//! How large a download is taken to be before it is asked for (SPEC-0280).

use engine_api::{ChartSet, Download, ForecastModel};

/// A field of a global ECMWF file, and of AROME's whole domain.
const ECMWF_FIELD: u64 = 650_000;
const AROME_FIELD: u64 = 600_000;
/// What ICON-EU takes once for its positions, and for each forecast time.
const ICON: (u64, u64) = (1_500_000, 8_600_000);
/// Around the values of one field cut from a grid.
const HEADER: u64 = 200;

/// The bytes a forecast download receives, about.
pub(super) fn forecast(wanted: &Download) -> u64 {
    use ForecastModel::{Aifs, Arome, Gfs, Hrrr, IconEu, Ifs};
    let times = u64::from(wanted.hours / wanted.step.max(1)) + 1;
    // Wind, gust, pressure, cloud and its layers, precipitation and its type, and visibility, as
    // fields of the usual size, measured on 2027-01-02: NOMADS gives GFS's cloud, rain and flags
    // twice, also as means; HRRR's extra fields are small, and so are AIFS's. ICON-EU is counted
    // by the time.
    let atmosphere = match wanted.model {
        Gfs => 18,
        Ifs => 9,
        Hrrr | Arome => 8,
        Aifs | IconEu => 5,
    };
    let fields = atmosphere * u64::from(wanted.wind) + 3 * u64::from(wanted.waves);
    // A field cut to the area: its points, each of so many tenths of a byte.
    let cut = |degrees: f64, tenths: u64| {
        let area = wanted.area;
        let width = area.east - area.west;
        let width = if width < 0.0 { width + 360.0 } else { width };
        // Both are within the globe, so the casts are exact.
        // No wider than the globe, so that what is out of range is estimated too.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let points = |span: f64| (span.clamp(0.0, 360.0) / degrees).round() as u64 + 1;
        HEADER + points(area.north - area.south) * points(width) * tenths / 10
    };
    let each = |field: u64| times.saturating_mul(fields).saturating_mul(field);
    match wanted.model {
        Gfs => each(cut(0.25, 12)),
        Hrrr => each(cut(0.03, 18)),
        Ifs | Aifs => each(ECMWF_FIELD),
        Arome => each(AROME_FIELD),
        IconEu => times.saturating_mul(ICON.1).saturating_add(ICON.0),
    }
}

/// The bytes of a chart set, from above: NOAA's sets were 790 MB for all, 200 MB for Alaska,
/// 100 MB for district 8 and 64 MB for Florida on 2026-12-31.
pub(super) fn chart_set(set: ChartSet) -> u64 {
    const MB: u64 = 1_000_000;
    match set {
        ChartSet::All => 800 * MB,
        ChartSet::State([b'A', b'K']) | ChartSet::District(17) => 200 * MB,
        ChartSet::District(_) => 100 * MB,
        ChartSet::State(_) => 70 * MB,
    }
}

#[cfg(test)]
mod tests;
