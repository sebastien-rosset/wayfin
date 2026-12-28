//! The routing profiles of a data directory (SPEC-0194): read when they are asked for, so that a
//! check uses a profile as it is now. Nothing is held between checks, and a document that cannot be
//! used is never replaced by another profile.

use std::io::ErrorKind;
use std::path::Path;

use engine_api::{ProfileEntry, RoutingProfile};
use route::profile::{STANDARD_ID, is_id, read, standard};

use crate::inputs::documents::{MAX_DOCUMENTS, read_file, read_folder};

/// The folder of the documents in the data directory.
const DIRECTORY: &str = "routing-profiles";

/// The profile of this id, or Standard for none.
pub(crate) fn resolve(data: &Path, id: Option<&str>) -> Result<RoutingProfile, String> {
    let id = id.unwrap_or(STANDARD_ID);
    if id == STANDARD_ID {
        return Ok(standard());
    }
    // Looked at before a path is made of it.
    if !is_id(id) {
        return Err("the id is 1 to 64 letters, digits, - and _".to_owned());
    }
    let path = data.join(DIRECTORY).join(format!("{id}.toml"));
    if matches!(std::fs::metadata(&path), Err(error) if error.kind() == ErrorKind::NotFound) {
        return Err(format!("there is no profile `{id}`"));
    }
    let refused = |why: String| format!("{DIRECTORY}/{id}.toml: {why}");
    let text = read_file(&path).map_err(refused)?;
    read(id, &text).map_err(|problems| refused(problems.join("; ")))
}

/// Standard and then every document, in the order of their ids.
pub(crate) fn list(data: &Path) -> Result<Vec<ProfileEntry>, String> {
    let files = read_folder(data, DIRECTORY).map_err(|error| format!("{DIRECTORY}: {error}"))?;
    let standard = ProfileEntry {
        id: STANDARD_ID.to_owned(),
        profile: Ok(standard()),
    };
    let documents = files.into_iter().enumerate().map(|(number, (id, text))| {
        let profile = if number < MAX_DOCUMENTS {
            text.map_err(|why| vec![why])
                .and_then(|text| read(&id, &text))
        } else {
            Err(vec![format!(
                "not read: there are more than {MAX_DOCUMENTS} profiles"
            )])
        };
        ProfileEntry { id, profile }
    });
    Ok(std::iter::once(standard).chain(documents).collect())
}
