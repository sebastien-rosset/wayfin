//! Public engine API.
//!
//! Every head (native, web, helm-display app), every plugin and every remote client talks to the
//! engine through the types in this crate. It must not depend on any other crate in this workspace.
//! Changes to its public surface are checked by CI and need a decision record when breaking.

/// Version of the engine API contract, bumped according to semantic versioning.
pub const API_VERSION: &str = "0.0.0";
