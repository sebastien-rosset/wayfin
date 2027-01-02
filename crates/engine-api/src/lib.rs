//! Public engine API.
//!
//! Every head (native, web, helm-display app), every plugin and every remote client talks to the
//! engine through the types in this crate. It depends on no other crate of this workspace but
//! `geodesy` and `config`. Nothing here is kept backward compatible before pre-release (ADR-0030).

mod active_course;
mod aid_area;
mod alert;
mod alert_history;
mod anchor;
mod app;
mod approach;
mod arrivals;
mod beacons;
mod chart;
mod chart_catalogue;
mod chart_mesh;
mod chart_picture;
mod course;
mod date;
mod devices;
mod dsc;
mod engine;
mod forecast;
mod history;
mod jobs;
mod library;
mod limits;
mod local_time;
mod magnetic;
mod mail;
mod output;
mod radar;
mod received_route;
mod receiver;
mod record;
mod reference;
mod replay;
mod route_check;
mod routing;
mod signal_k;
mod snapshot;
mod statement;
mod sun;
mod target;
mod tide;
mod time;
mod value;
mod values;
mod way;
mod when;
mod world_map;
mod zone_map;

pub use active_course::*;
pub use alert::*;
pub use alert_history::*;
pub use app::{AppFix, FixRefused};
// A client that gives a position makes it with this, and needs no other crate.
pub use aid_area::{AidArea, AidAreaPart, AidShape};
pub use anchor::*;
pub use approach::*;
pub use arrivals::*;
pub use beacons::*;
pub use chart::*;
pub use chart_catalogue::*;
pub use chart_mesh::{
    ChartMesh, ChartMeshCorner, ChartMeshLevel, ChartMeshLine, ChartMeshPattern, ChartMeshShape,
    ChartMeshStamp, ChartMeshSymbol, ChartMeshText, ChartMeshes, ChartView, MOST_PATTERNS,
    TILE_UNITS,
};
pub use chart_picture::{
    ChartCurrents, ChartLayer, ChartPicture, ChartPictureError, ChartPictureRequest, ChartPictures,
    DisplayCategory, MAX_PICTURE_CELLS, MAX_PICTURE_PIXELS, MIN_PICTURE_PIXELS, Palette,
    PictureShape, TextAcross, TextDown, TextFace,
};
pub use course::*;
pub use date::*;
pub use devices::*;
pub use dsc::*;
pub use engine::*;
pub use forecast::*;
pub use geodesy::Position;
pub use geodesy::magnetic::{Date, LegCourse, MagneticCourse, NoCourse, NoVariation, Variation};
pub use geodesy::{Angle, Distance, Leg as LegLine, LegKind};
pub use history::*;
pub use jobs::*;
pub use library::*;
pub use limits::*;
pub use local_time::*;
pub use magnetic::*;
pub use mail::*;
pub use output::*;
pub use radar::*;
pub use received_route::*;
pub use receiver::*;
pub use record::*;
pub use reference::*;
pub use replay::*;
pub use route_check::*;
pub use routing::*;
pub use signal_k::*;
pub use snapshot::*;
pub use statement::*;
pub use sun::*;
pub use target::*;
pub use tide::*;
pub use time::*;
pub use value::*;
pub use values::*;
pub use way::*;
pub use when::*;
pub use world_map::*;
pub use zone_map::*;

/// Version of the engine API contract, bumped according to semantic versioning.
pub const API_VERSION: &str = "0.0.0";

#[cfg(test)]
mod tests;
