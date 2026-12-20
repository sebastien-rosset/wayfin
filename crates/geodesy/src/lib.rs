//! Geodesy on the WGS84 ellipsoid: positions, distances and bearings, great-circle and
//! rhumb-line legs, cross-track error and map projections.
//!
//! Pure computation: no I/O, no UI, no GPU, no other workspace crate. Accuracy targets and test
//! references are defined per function in its spec; values are checked against GeographicLib.
