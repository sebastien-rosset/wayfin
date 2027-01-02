//! Environment store and timeline engine.
//!
//! Gridded weather, currents, water levels and climatology, decoded once into chunked
//! area x time x parameter tiles, sampled through one `sample(dataset, place, time)` interface.

pub mod chunk;
pub mod field;
pub mod grid;
pub mod harmonic;
pub mod retention;
pub mod sample;
