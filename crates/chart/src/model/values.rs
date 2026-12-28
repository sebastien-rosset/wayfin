//! Reading the typed values of a feature from what was written (SPEC-0185).

use engine_api::{ChartValue as Value, ChartValues};

/// The attributes that are typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// The shallow end of a depth range, metres (DRVAL1).
    DepthFrom,
    /// The deep end of a depth range, metres (DRVAL2).
    DepthTo,
    /// The depth of a contour, metres (VALDCO).
    ContourDepth,
    /// The depth of a sounding or danger, metres (VALSOU).
    SoundingDepth,
    /// Vertical clearance, metres (VERCLR).
    VerticalClearance,
    /// Vertical clearance when closed, metres (VERCCL).
    ClosedClearance,
    /// Vertical clearance when open, metres (VERCOP).
    OpenClearance,
    /// Safe vertical clearance, metres (VERCSA).
    SafeClearance,
    /// Horizontal clearance, metres (HORCLR).
    HorizontalClearance,
    /// Accuracy of a sounding, metres (SOUACC).
    SoundingAccuracy,
    /// Accuracy of a position, metres (POSACC).
    PositionAccuracy,
    /// Water level effect, 1 to 7 (WATLEV).
    WaterLevel,
    /// Quality of sounding, a list of 1 to 11 (QUASOU).
    SoundingQuality,
    /// Exposition of sounding, 1 to 3 (EXPSOU).
    Exposition,
    /// Vertical datum, 1 to 30 (VERDAT).
    VerticalDatum,
    /// Category of coverage, 1 or 2 (CATCOV).
    CoverageCategory,
    /// Category of zone of confidence, 1 to 6 (CATZOC).
    ZoneOfConfidence,
    /// The smallest scale at which the feature is meant to be read, as its denominator (SCAMIN).
    ScaleMinimum,
}

/// A value was written that is not what the attribute holds. It is stored as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// Puts a written attribute into its typed value.
pub trait SetValue {
    /// Stores an attribute as written. Empty text is unknown; text that is not what the attribute
    /// holds is unknown and reported.
    ///
    /// # Errors
    ///
    /// The text is not what the attribute holds.
    fn set(&mut self, which: Typed, text: &str) -> Result<(), Unreadable>;
}

impl SetValue for ChartValues {
    fn set(&mut self, which: Typed, text: &str) -> Result<(), Unreadable> {
        match which {
            Typed::DepthFrom => store(&mut self.depth_from, text, finite),
            Typed::DepthTo => store(&mut self.depth_to, text, finite),
            Typed::ContourDepth => store(&mut self.contour_depth, text, finite),
            Typed::SoundingDepth => store(&mut self.sounding_depth, text, finite),
            Typed::VerticalClearance => store(&mut self.vertical_clearance, text, not_negative),
            Typed::ClosedClearance => store(&mut self.closed_clearance, text, not_negative),
            Typed::OpenClearance => store(&mut self.open_clearance, text, not_negative),
            Typed::SafeClearance => store(&mut self.safe_clearance, text, not_negative),
            Typed::HorizontalClearance => store(&mut self.horizontal_clearance, text, not_negative),
            Typed::SoundingAccuracy => store(&mut self.sounding_accuracy, text, not_negative),
            Typed::PositionAccuracy => store(&mut self.position_accuracy, text, not_negative),
            Typed::WaterLevel => store(&mut self.water_level, text, |t| code(t, 7)),
            Typed::SoundingQuality => store(&mut self.sounding_quality, text, |t| {
                t.split(',').map(|one| code(one, 11)).collect()
            }),
            Typed::Exposition => store(&mut self.exposition, text, |t| code(t, 3)),
            Typed::VerticalDatum => store(&mut self.vertical_datum, text, |t| code(t, 30)),
            Typed::CoverageCategory => store(&mut self.coverage_category, text, |t| code(t, 2)),
            Typed::ZoneOfConfidence => store(&mut self.zone_of_confidence, text, |t| code(t, 6)),
            Typed::ScaleMinimum => store(&mut self.scale_minimum, text, |t| {
                t.parse().ok().filter(|&scale| scale > 0)
            }),
        }
    }
}

fn store<T>(
    slot: &mut Value<T>,
    text: &str,
    read: impl FnOnce(&str) -> Option<T>,
) -> Result<(), Unreadable> {
    if text.is_empty() {
        *slot = Value::Unknown;
        return Ok(());
    }
    match read(text) {
        Some(value) => {
            *slot = Value::Given(value);
            Ok(())
        }
        None => {
            *slot = Value::Unknown;
            Err(Unreadable)
        }
    }
}

fn finite(text: &str) -> Option<f64> {
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

fn not_negative(text: &str) -> Option<f64> {
    finite(text).filter(|&number| number >= 0.0)
}

/// A code of a list that runs from 1 to `last`.
fn code(text: &str, last: u8) -> Option<u8> {
    text.parse().ok().filter(|code| (1..=last).contains(code))
}
