//! The SHA-256 published beside a release asset (SPEC-0292).

#[cfg(test)]
mod tests;

/// A SHA-256.
pub(crate) type Hash = [u8; 32];

/// The hash that a line of `sha256sum` begins with.
pub(crate) fn hash_in(_line: &[u8]) -> Option<Hash> {
    None
}

/// The line that is published for a file of these bytes.
#[cfg(test)]
pub(crate) fn line(bytes: &[u8], name: &str) -> Vec<u8> {
    use std::fmt::Write as _;
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    let mut line = String::new();
    for byte in hash.as_ref() {
        let _ = write!(line, "{byte:02x}");
    }
    format!("{line}  {name}\n").into_bytes()
}

/// A server of one file and of `said` as its published line.
#[cfg(test)]
pub(crate) fn serve_published(
    name: &str,
    body: Vec<u8>,
    said: Vec<u8>,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    super::serve_files(vec![
        (name.to_owned(), body),
        (format!("{name}.sha256"), said),
    ])
}
