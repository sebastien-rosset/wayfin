//! Typed values of a feature, and their three states (SPEC-0185).

/// A value that was not written, that could not be known, or that was given.
///
/// No default is ever put in the place of the first two.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Value<T> {
    /// Not written.
    #[default]
    Absent,
    /// Written empty, or not readable as what it should be.
    Unknown,
    /// Given.
    Given(T),
}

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

/// The typed values of a feature. Depths are positive downwards; a negative depth dries.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(missing_docs)] // Each field is documented on its `Typed` variant.
pub struct Values {
    pub depth_from: Value<f64>,
    pub depth_to: Value<f64>,
    pub contour_depth: Value<f64>,
    pub sounding_depth: Value<f64>,
    pub vertical_clearance: Value<f64>,
    pub closed_clearance: Value<f64>,
    pub open_clearance: Value<f64>,
    pub safe_clearance: Value<f64>,
    pub horizontal_clearance: Value<f64>,
    pub sounding_accuracy: Value<f64>,
    pub position_accuracy: Value<f64>,
    pub water_level: Value<u8>,
    pub sounding_quality: Value<Vec<u8>>,
    pub exposition: Value<u8>,
    pub vertical_datum: Value<u8>,
    pub coverage_category: Value<u8>,
    pub zone_of_confidence: Value<u8>,
    pub scale_minimum: Value<u32>,
}

impl Values {
    /// Stores an attribute as written. Empty text is unknown; text that is not what the attribute
    /// holds is unknown and reported.
    pub fn set(&mut self, which: Typed, text: &str) -> Result<(), Unreadable> {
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
