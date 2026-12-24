//! Engine: assembles the engine services behind the engine API.
//!
//! Heads may depend on this crate only to start an in-process engine; everything else goes
//! through `engine-api`.

pub mod actions;
pub mod config;
pub mod data_directory;
pub mod inputs;
pub mod recording;
pub mod report;
