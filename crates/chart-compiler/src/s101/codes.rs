//! The feature types and attributes of S-101 that the engine has its own kinds for.

use chart::model::{Class, Typed};

/// The class of a feature type, under its name in any edition read.
pub(super) fn class(name: &str) -> Class {
    use Class as C;
    match name {
        "DepthArea" => C::DepthArea,
        "DredgedArea" => C::DredgedArea,
        "DepthContour" => C::DepthContour,
        "Sounding" => C::Soundings,
        "LandArea" => C::Land,
        "Coastline" => C::Coastline,
        "UnderwaterAwashRock" => C::UnderwaterRock,
        "Wreck" => C::Wreck,
        "Obstruction" | "FoulGround" => C::Obstruction,
        "ShorelineConstruction" => C::ShorelineConstruction,
        "Pontoon" => C::Pontoon,
        "FloatingDock" => C::FloatingDock,
        "Hulk" => C::Hulk,
        "PylonBridgeSupport" => C::Pylon,
        "Dam" => C::Dam,
        "Dyke" => C::Dyke,
        "Causeway" => C::Causeway,
        "Gate" => C::Gate,
        "LockBasin" => C::LockBasin,
        "MooringWarpingFacility" | "MooringBuoy" | "Dolphin" | "Bollard" => C::MooringFacility,
        "OffshorePlatform" => C::OffshorePlatform,
        "FishingFacility" => C::FishingFacility,
        "Pile" => C::Pile,
        "MarineFarmCulture" => C::MarineFarm,
        "OilBarrier" => C::OilBarrier,
        "LogPond" => C::LogPond,
        "Bridge" | "SpanFixed" | "SpanOpening" => C::Bridge,
        "CableOverhead" => C::OverheadCable,
        "PipelineOverhead" => C::OverheadPipe,
        "Conveyor" => C::Conveyor,
        "BuoyLateral" | "LateralBuoy" => C::LateralBuoy,
        "BuoyCardinal" | "CardinalBuoy" => C::CardinalBuoy,
        "BuoyIsolatedDanger" | "IsolatedDangerBuoy" => C::IsolatedDangerBuoy,
        "BuoySafeWater" | "SafeWaterBuoy" => C::SafeWaterBuoy,
        "BuoySpecialPurposeGeneral" | "SpecialPurposeGeneralBuoy" => C::SpecialBuoy,
        "BeaconLateral" | "LateralBeacon" => C::LateralBeacon,
        "BeaconCardinal" | "CardinalBeacon" => C::CardinalBeacon,
        "BeaconIsolatedDanger" | "IsolatedDangerBeacon" => C::IsolatedDangerBeacon,
        "BeaconSafeWater" | "SafeWaterBeacon" => C::SafeWaterBeacon,
        "BeaconSpecialPurposeGeneral" | "SpecialPurposeGeneralBeacon" => C::SpecialBeacon,
        "LightFloat" => C::LightFloat,
        "LightVessel" => C::LightVessel,
        "LightAllAround" | "LightSectored" | "LightAirObstruction" | "LightFogDetector" => C::Light,
        "Daymark" => C::Daymark,
        "Topmark" => C::Topmark,
        "RestrictedArea" | "RestrictedAreaNavigational" | "RestrictedAreaRegulatory" => {
            C::RestrictedArea
        }
        "AnchorageArea" => C::AnchorageArea,
        "CableSubmarine" => C::SubmarineCable,
        "CableArea" => C::CableArea,
        "PipelineSubmarineOnLand" => C::SubmarinePipeline,
        "SubmarinePipelineArea" => C::PipelineArea,
        "MilitaryPracticeArea" => C::MilitaryPracticeArea,
        "CautionArea" => C::CautionArea,
        "PrecautionaryArea" => C::PrecautionaryArea,
        "Fairway" => C::Fairway,
        "DeepWaterRouteCentreline" => C::DeepWaterRouteCentreline,
        "DeepWaterRoutePart" => C::DeepWaterRoutePart,
        "TwoWayRoutePart" => C::TwoWayRoutePart,
        "WaterTurbulence" => C::WaterTurbulence,
        "RecommendedTrack" => C::RecommendedTrack,
        "RecommendedRouteCentreline" => C::RecommendedCentreline,
        "NavigationLine" => C::NavigationLine,
        "TrafficSeparationSchemeLanePart" => C::TrafficLane,
        "TrafficSeparationSchemeRoundabout" => C::TrafficRoundabout,
        "TrafficSeparationSchemeCrossing" => C::TrafficCrossing,
        "TrafficSeparationSchemeBoundary" => C::TrafficBoundary,
        "SeparationZoneOrLine" | "TrafficSeparationZone" => C::TrafficSeparationZone,
        "InshoreTrafficZone" => C::InshoreTrafficZone,
        "DataCoverage" => C::Coverage,
        "QualityOfBathymetricData" => C::DataQuality,
        "UnsurveyedArea" => C::UnsurveyedArea,
        "SoundingDatum" => C::SoundingDatumArea,
        "VerticalDatumOfData" => C::VerticalDatumArea,
        "NavigationalSystemOfMarks" => C::BuoyageSystem,
        "LocalDirectionOfBuoyage" => C::LocalDirectionOfBuoyage,
        _ => C::Other,
    }
}

/// The typed value an attribute holds, if it is one. The path is without the indexes of repeats.
pub(super) fn typed(path: &str) -> Option<Typed> {
    use Typed as T;
    Some(match path {
        "depthRangeMinimumValue" => T::DepthFrom,
        "depthRangeMaximumValue" => T::DepthTo,
        "valueOfDepthContour" => T::ContourDepth,
        "valueOfSounding" => T::SoundingDepth,
        "verticalClearanceValue" | "verticalClearanceFixed.verticalClearanceValue" => {
            T::VerticalClearance
        }
        "verticalClearanceClosed.verticalClearanceValue" => T::ClosedClearance,
        "verticalClearanceOpen.verticalClearanceValue" => T::OpenClearance,
        "verticalClearanceSafe.verticalClearanceValue" => T::SafeClearance,
        "horizontalClearanceValue"
        | "horizontalClearanceFixed.horizontalClearanceValue"
        | "horizontalClearanceOpen.horizontalClearanceValue" => T::HorizontalClearance,
        "verticalUncertainty.uncertaintyFixed" => T::SoundingAccuracy,
        "horizontalPositionUncertainty.uncertaintyFixed" => T::PositionAccuracy,
        "waterLevelEffect" => T::WaterLevel,
        "qualityOfVerticalMeasurement" => T::SoundingQuality,
        "expositionOfSounding" => T::Exposition,
        "verticalDatum" => T::VerticalDatum,
        "zoneOfConfidence.categoryOfZoneOfConfidenceInData"
        | "categoryOfZoneOfConfidenceInData" => T::ZoneOfConfidence,
        "scaleMinimum" => T::ScaleMinimum,
        _ => return None,
    })
}
