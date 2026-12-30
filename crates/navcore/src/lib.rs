//! Live data store, navigation state and alert manager.
//!
//! Values are stored by Signal K path in SI units, each with its source, timestamp and quality.
//! Readers get immutable snapshots; nothing here may block the render thread.

pub mod actions;
pub mod active_course;
pub mod alerts;
pub mod anchor;
pub mod arrivals;
pub mod beacons;
pub mod collision;
pub mod contract;
pub mod date;
pub mod datum;
pub mod device_alerts;
pub mod devices;
pub mod dsc_calls;
pub mod engine_warnings;
pub mod history;
pub mod limits;
pub mod own_mmsi;
pub mod radar;
pub mod received_course;
pub mod received_routes;
pub mod receivers;
pub mod settings;
pub mod store;
pub mod targets;
pub mod variation;
pub mod wind;
