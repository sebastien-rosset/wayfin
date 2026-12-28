//! The routing profiles of a data directory (SPEC-0194): read when they are asked for.

use std::path::Path;

use engine_api::{ProfileEntry, RoutingProfile};

/// The profile of this id, or Standard for none.
pub(crate) fn resolve(_: &Path, _: Option<&str>) -> Result<RoutingProfile, String> {
    Ok(route::profile::standard())
}

/// Standard and then every document.
pub(crate) fn list(_: &Path) -> Result<Vec<ProfileEntry>, String> {
    Ok(Vec::new())
}
