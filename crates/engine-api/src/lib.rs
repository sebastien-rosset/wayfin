//! Public engine API.
//!
//! Every head (native, web, helm-display app), every plugin and every remote client talks to the
//! engine through the types in this crate. It must not depend on any other crate in this workspace.
//! Nothing here is kept backward compatible before pre-release (ADR-0030).

/// Version of the engine API contract, bumped according to semantic versioning.
pub const API_VERSION: &str = "0.0.0";
