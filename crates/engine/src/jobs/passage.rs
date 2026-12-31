//! What a passage job downloads (SPEC-0267).

use engine_api::{Download, Passage, Position};

/// The download for the way from `from`; `None` once the boat is there.
pub(super) fn plan(from: Position, passage: &Passage) -> Option<Download> {
    let _ = (from, passage);
    None
}

#[cfg(test)]
mod tests {
    use engine_api::ForecastModel;

    use super::*;

    const KNOT: f64 = 1852.0 / 3600.0;

    fn at(latitude: f64, longitude: f64) -> Position {
        Position::from_degrees(latitude, longitude).expect("a position")
    }

    fn passage(model: ForecastModel, destination: Position, knots: f64) -> Passage {
        Passage {
            model,
            destination,
            speed: knots * KNOT,
            wind: true,
            waves: false,
        }
    }

    // SPEC-0267, criterion 1
    #[test]
    fn the_area_holds_the_great_circle_and_a_margin() {
        // Due east along 45 north, the great circle reaches further north than both ends.
        let got = plan(at(45.0, -60.0), &passage(ForecastModel::Gfs, at(45.0, -10.0), 6.0))
            .expect("a download")
            .area;
        // About 2100 nautical miles: a margin of 5 and a quarter degrees.
        assert_eq!((got.west, got.east), (-66.0, -4.0));
        assert_eq!(got.south, 39.0);
        assert!(got.north >= 53.0 && got.north <= 55.0, "{}", got.north);
        // A short hop keeps 2 degrees.
        let near = plan(at(48.0, -123.0), &passage(ForecastModel::Gfs, at(48.5, -123.0), 6.0))
            .expect("a download")
            .area;
        assert_eq!(
            (near.south, near.north, near.west, near.east),
            (46.0, 51.0, -125.0, -121.0)
        );
    }

    // SPEC-0267, criterion 1
    #[test]
    fn the_area_crosses_180() {
        let got = plan(at(-18.0, 178.0), &passage(ForecastModel::Gfs, at(-18.0, -178.0), 6.0))
            .expect("a download")
            .area;
        assert_eq!((got.west, got.east), (175.0, -175.0));
    }

    // SPEC-0267, criterion 2
    #[test]
    fn the_hours_cover_the_time_to_run_and_a_quarter() {
        // One degree of latitude is about 60 nautical miles.
        let asked = |model, degrees: f64, knots| {
            let got = plan(at(0.0, 0.0), &passage(model, at(degrees, 0.0), knots))
                .expect("a download");
            (got.hours, got.step)
        };
        // 600 miles at 6 knots: 100 h, and a quarter is 125.
        assert_eq!(asked(ForecastModel::Gfs, 10.05, 6.0), (126, 3));
        assert_eq!(asked(ForecastModel::Aifs, 10.05, 6.0), (126, 6));
        // At 3 knots 251 h.
        assert_eq!(asked(ForecastModel::Ifs, 10.05, 3.0), (252, 6));
        // At least four steps, at most what the source has.
        assert_eq!(asked(ForecastModel::Gfs, 0.1, 6.0), (12, 3));
        assert_eq!(asked(ForecastModel::Ifs, 60.0, 1.0), (360, 6));
        assert_eq!(asked(ForecastModel::Gfs, 60.0, 1.0), (384, 6));
    }
}
