//! Engine: assembles the engine services behind the engine API.
//!
//! Heads may depend on this crate only to start an in-process engine; everything else goes
//! through `engine-api`.

pub mod config;
pub mod inputs;
pub mod report;
