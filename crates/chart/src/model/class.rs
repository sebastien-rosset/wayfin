//! What a feature is (SPEC-0185).

/// The object classes the engine acts on, and [`Class::Other`].
///
/// The list is closed, so that a new class makes the compiler point at every place that must handle
/// it. `Other` never means safe water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // The names say what each is; the source standard defines them.
pub enum Class {
    DepthArea,
    DredgedArea,
    DepthContour,
    Soundings,
    Land,
    Coastline,
    UnderwaterRock,
    Wreck,
    Obstruction,
    ShorelineConstruction,
    Pontoon,
    FloatingDock,
    Hulk,
    Pylon,
    Dam,
    Dyke,
    Causeway,
    Gate,
    LockBasin,
    MooringFacility,
    OffshorePlatform,
    FishingFacility,
    Bridge,
    OverheadCable,
    OverheadPipe,
    Conveyor,
    LateralBuoy,
    CardinalBuoy,
    IsolatedDangerBuoy,
    SafeWaterBuoy,
    SpecialBuoy,
    LateralBeacon,
    CardinalBeacon,
    IsolatedDangerBeacon,
    SafeWaterBeacon,
    SpecialBeacon,
    LightFloat,
    LightVessel,
    Light,
    Daymark,
    Topmark,
    RestrictedArea,
    AnchorageArea,
    SubmarineCable,
    CableArea,
    SubmarinePipeline,
    PipelineArea,
    MilitaryPracticeArea,
    CautionArea,
    PrecautionaryArea,
    Fairway,
    DeepWaterRouteCentreline,
    DeepWaterRoutePart,
    TwoWayRoutePart,
    RecommendedTrack,
    RecommendedCentreline,
    NavigationLine,
    TrafficLane,
    TrafficRoundabout,
    TrafficCrossing,
    TrafficBoundary,
    TrafficSeparationLine,
    TrafficSeparationZone,
    InshoreTrafficZone,
    Coverage,
    CompilationScale,
    DataQuality,
    UnsurveyedArea,
    SoundingDatumArea,
    VerticalDatumArea,
    BuoyageSystem,
    /// Any other class; the feature keeps its source code.
    Other,
}

/// The classes that are alike to a route or a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Depth areas, contours and soundings.
    Depth,
    /// Land and coastline.
    Land,
    /// Rocks, wrecks and obstructions.
    Danger,
    /// Built or moored things in the water.
    Structure,
    /// Things passed under.
    Overhead,
    /// Buoys, beacons and lights.
    Mark,
    /// Restricted areas and cautions.
    Restriction,
    /// Fairways, tracks and traffic schemes.
    Channel,
    /// What the chart covers, at what scale and how well.
    Coverage,
    /// Datum and buoyage areas.
    Datum,
    /// Anything else.
    Other,
}

impl Class {
    /// Every class.
    pub const ALL: [Self; 72] = [
        Self::DepthArea,
        Self::DredgedArea,
        Self::DepthContour,
        Self::Soundings,
        Self::Land,
        Self::Coastline,
        Self::UnderwaterRock,
        Self::Wreck,
        Self::Obstruction,
        Self::ShorelineConstruction,
        Self::Pontoon,
        Self::FloatingDock,
        Self::Hulk,
        Self::Pylon,
        Self::Dam,
        Self::Dyke,
        Self::Causeway,
        Self::Gate,
        Self::LockBasin,
        Self::MooringFacility,
        Self::OffshorePlatform,
        Self::FishingFacility,
        Self::Bridge,
        Self::OverheadCable,
        Self::OverheadPipe,
        Self::Conveyor,
        Self::LateralBuoy,
        Self::CardinalBuoy,
        Self::IsolatedDangerBuoy,
        Self::SafeWaterBuoy,
        Self::SpecialBuoy,
        Self::LateralBeacon,
        Self::CardinalBeacon,
        Self::IsolatedDangerBeacon,
        Self::SafeWaterBeacon,
        Self::SpecialBeacon,
        Self::LightFloat,
        Self::LightVessel,
        Self::Light,
        Self::Daymark,
        Self::Topmark,
        Self::RestrictedArea,
        Self::AnchorageArea,
        Self::SubmarineCable,
        Self::CableArea,
        Self::SubmarinePipeline,
        Self::PipelineArea,
        Self::MilitaryPracticeArea,
        Self::CautionArea,
        Self::PrecautionaryArea,
        Self::Fairway,
        Self::DeepWaterRouteCentreline,
        Self::DeepWaterRoutePart,
        Self::TwoWayRoutePart,
        Self::RecommendedTrack,
        Self::RecommendedCentreline,
        Self::NavigationLine,
        Self::TrafficLane,
        Self::TrafficRoundabout,
        Self::TrafficCrossing,
        Self::TrafficBoundary,
        Self::TrafficSeparationLine,
        Self::TrafficSeparationZone,
        Self::InshoreTrafficZone,
        Self::Coverage,
        Self::CompilationScale,
        Self::DataQuality,
        Self::UnsurveyedArea,
        Self::SoundingDatumArea,
        Self::VerticalDatumArea,
        Self::BuoyageSystem,
        Self::Other,
    ];

    /// The name the chart store knows it by.
    #[must_use]
    pub fn name(self) -> String {
        format!("{self:?}")
    }

    /// The class of a name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.name() == name)
    }

    /// The group of the class.
    #[must_use]
    pub const fn group(self) -> Group {
        use Class as C;
        match self {
            C::DepthArea | C::DredgedArea | C::DepthContour | C::Soundings => Group::Depth,
            C::Land | C::Coastline => Group::Land,
            C::UnderwaterRock | C::Wreck | C::Obstruction => Group::Danger,
            C::ShorelineConstruction
            | C::Pontoon
            | C::FloatingDock
            | C::Hulk
            | C::Pylon
            | C::Dam
            | C::Dyke
            | C::Causeway
            | C::Gate
            | C::LockBasin
            | C::MooringFacility
            | C::OffshorePlatform
            | C::FishingFacility => Group::Structure,
            C::Bridge | C::OverheadCable | C::OverheadPipe | C::Conveyor => Group::Overhead,
            C::LateralBuoy
            | C::CardinalBuoy
            | C::IsolatedDangerBuoy
            | C::SafeWaterBuoy
            | C::SpecialBuoy
            | C::LateralBeacon
            | C::CardinalBeacon
            | C::IsolatedDangerBeacon
            | C::SafeWaterBeacon
            | C::SpecialBeacon
            | C::LightFloat
            | C::LightVessel
            | C::Light
            | C::Daymark
            | C::Topmark => Group::Mark,
            C::RestrictedArea
            | C::AnchorageArea
            | C::SubmarineCable
            | C::CableArea
            | C::SubmarinePipeline
            | C::PipelineArea
            | C::MilitaryPracticeArea
            | C::CautionArea
            | C::PrecautionaryArea => Group::Restriction,
            C::Fairway
            | C::DeepWaterRouteCentreline
            | C::DeepWaterRoutePart
            | C::TwoWayRoutePart
            | C::RecommendedTrack
            | C::RecommendedCentreline
            | C::NavigationLine
            | C::TrafficLane
            | C::TrafficRoundabout
            | C::TrafficCrossing
            | C::TrafficBoundary
            | C::TrafficSeparationLine
            | C::TrafficSeparationZone
            | C::InshoreTrafficZone => Group::Channel,
            C::Coverage | C::CompilationScale | C::DataQuality | C::UnsurveyedArea => {
                Group::Coverage
            }
            C::SoundingDatumArea | C::VerticalDatumArea | C::BuoyageSystem => Group::Datum,
            C::Other => Group::Other,
        }
    }
}
