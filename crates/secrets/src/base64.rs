//! Base64 (RFC 4648), which the credential service speaks.

pub(crate) fn encode(_bytes: &[u8]) -> String {
    String::new()
}

pub(crate) fn decode(_text: &str) -> Option<Vec<u8>> {
    None
}
