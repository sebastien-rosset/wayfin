//! Compiled chart store and portrayal (S-52 and S-101).
//!
//! Produces GPU-independent drawing instructions, testable as data without a GPU or UI.
//! Mariner settings are inputs to portrayal: changing them must never trigger recompilation.
//! Navigation aids and isolated dangers are never decluttered.

pub mod buoyage;
pub mod catalogue;
pub mod coarse;
pub mod cover;
pub mod index;
pub mod model;
pub mod pieces;
pub mod plane;
pub mod portray;
pub mod query;
pub mod record;
pub mod report;
pub mod tiles;
pub mod world;
