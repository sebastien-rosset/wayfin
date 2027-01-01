//! How large a download is taken to be before it is asked for (SPEC-0280).

use engine_api::{ChartSet, Download, ForecastModel};

/// A field of a global ECMWF file, and of AROME's whole domain.
const ECMWF_FIELD: u64 = 650_000;
const AROME_FIELD: u64 = 600_000;
/// What ICON-EU takes once for its positions, and for each forecast time.
const ICON: (u64, u64) = (1_500_000, 4_000_000);
/// Around the values of one field cut from a grid.
const HEADER: u64 = 200;

/// The bytes a forecast download receives, about.
pub(super) fn forecast(wanted: &Download) -> u64 {
    use ForecastModel::{Aifs, Arome, Gfs, Hrrr, IconEu, Ifs};
    let times = u64::from(wanted.hours / wanted.step.max(1)) + 1;
    let fields = 4 * u64::from(wanted.wind) + 3 * u64::from(wanted.waves);
    // A field cut to the area: its points, each of so many tenths of a byte.
    let cut = |degrees: f64, tenths: u64| {
        let area = wanted.area;
        let width = area.east - area.west;
        let width = if width < 0.0 { width + 360.0 } else { width };
        // Both are within the globe, so the casts are exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let points = |span: f64| (span / degrees).round().max(0.0) as u64 + 1;
        HEADER + points(area.north - area.south) * points(width) * tenths / 10
    };
    match wanted.model {
        Gfs => times * fields * cut(0.25, 12),
        Hrrr => times * fields * cut(0.03, 18),
        Ifs | Aifs => times * fields * ECMWF_FIELD,
        Arome => times * fields * AROME_FIELD,
        IconEu => ICON.0 + times * ICON.1,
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
mod tests {
    use engine_api::{Area, ChartSet, Download, ForecastModel};

    use super::*;

    fn wanted(model: ForecastModel, waves: bool, hours: u32, step: u32) -> Download {
        Download {
            model,
            area: Area {
                south: 0.0,
                north: 10.0,
                west: 175.0,
                east: -175.0,
            },
            wind: true,
            waves,
            hours,
            step,
        }
    }

    // SPEC-0280, criterion 3
    #[test]
    fn a_forecast_is_estimated_by_its_source() {
        use ForecastModel::{Aifs, Arome, Gfs, Hrrr, IconEu, Ifs};
        // 41 by 41 points, seven fields, 41 times; the area crosses 180.
        assert_eq!(forecast(&wanted(Gfs, true, 120, 3)), 636_279);
        assert_eq!(forecast(&wanted(Ifs, true, 120, 6)), 95_550_000);
        assert_eq!(forecast(&wanted(Aifs, false, 120, 6)), 54_600_000);
        assert_eq!(forecast(&wanted(Arome, false, 48, 3)), 40_800_000);
        assert_eq!(forecast(&wanted(Hrrr, false, 18, 3)), 5_628_000);
        assert_eq!(forecast(&wanted(IconEu, false, 48, 3)), 69_500_000);
    }

    // SPEC-0280, criterion 3
    #[test]
    fn a_chart_set_is_estimated_by_its_kind() {
        let of = |word: &str| chart_set(word.parse::<ChartSet>().expect("a set"));
        assert_eq!(of("all"), 800_000_000);
        assert_eq!((of("AK"), of("cgd17")), (200_000_000, 200_000_000));
        assert_eq!((of("cgd13"), of("WA")), (100_000_000, 70_000_000));
    }
}
