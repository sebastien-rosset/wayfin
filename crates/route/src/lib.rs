//! Routes, route check, look-ahead, coastal routing and weather routing.
//!
//! Every route shown as valid has passed the vector route check at the user's safety settings.
//! The CPU implementation is the reference; any GPU path must agree with it in CI.

mod buoyage;
pub mod check;
pub mod extent;
pub mod extras;
mod fairway;
pub mod gpx;
mod keep_off;
pub mod library;
pub mod long;
pub mod margins;
pub mod profile;
pub mod race;
pub mod router;
pub mod rtz;
pub mod sets;
pub mod settings;
pub mod simplify;
pub mod timing;
mod turbulence;
pub mod vtk;
pub mod water;
