//! The database as the npm registry gives it (SPEC-0257): the registry's list of releases, then a
//! gzipped tar with the database file in it.

use std::io::Read as _;

use serde_json::Value;

/// The file in the package.
const MEMBER: &[u8] = b"package/dist/generated/slackwater.tcdb";

/// The most a package unpacks to; today's is under 40 MB.
const MOST_UNPACKED: u64 = 256 << 20;

/// The current beta release and the address of its package, which must be on the registry itself.
pub(crate) fn release(list: &[u8], registry: &str) -> Result<(String, String), String> {
    let list: Value = serde_json::from_slice(list).map_err(|error| error.to_string())?;
    let version = list["dist-tags"]["beta"]
        .as_str()
        .or_else(|| list["dist-tags"]["latest"].as_str())
        .ok_or("the registry names no release")?;
    let address = list["versions"][version]["dist"]["tarball"]
        .as_str()
        .ok_or("the release has no package")?;
    let there = address
        .strip_prefix(registry)
        .is_some_and(|rest| rest.starts_with('/'));
    if there {
        Ok((version.to_owned(), address.to_owned()))
    } else {
        Err("the package is not on the registry".to_owned())
    }
}

/// The database file of a package.
pub(crate) fn database(package: &[u8]) -> Result<Vec<u8>, String> {
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(package)
        .take(MOST_UNPACKED)
        .read_to_end(&mut tar)
        .map_err(|error| format!("the package cannot be unpacked: {error}"))?;
    let mut rest = &tar[..];
    // Each file is a header of 512 bytes and its bytes, filled up to the next 512.
    while let Some((header, after)) = rest.split_first_chunk::<512>() {
        let name = header.split(|&byte| byte == 0).next().unwrap_or_default();
        if name.is_empty() {
            break;
        }
        let size = std::str::from_utf8(&header[124..136])
            .ok()
            .and_then(|size| usize::from_str_radix(size.trim_matches(['\0', ' ']), 8).ok())
            .ok_or("the package is damaged")?;
        let body = after.get(..size).ok_or("the package ends early")?;
        if name == MEMBER {
            return Ok(body.to_vec());
        }
        rest = size
            .checked_next_multiple_of(512)
            .and_then(|filled| after.get(filled..))
            .ok_or("the package ends early")?;
    }
    Err("the package holds no database".to_owned())
}
