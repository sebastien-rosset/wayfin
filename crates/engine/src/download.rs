//! Fetching a file when a person asks, and saving it whole (ADR-0038).

#[cfg(test)]
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{Certificate, RootCerts, TlsConfig};

/// The longest a fetch may take: the files are small, and a boat's link slow.
const FETCH_FOR: Duration = Duration::from_secs(300);

/// The longest a connection may take to open.
const CONNECT_FOR: Duration = Duration::from_secs(20);

/// The bytes at an address, at most `most` of them.
pub(crate) fn fetch(address: &str, https_only: bool, most: u64) -> Result<Vec<u8>, String> {
    let found = rustls_native_certs::load_native_certs();
    let roots: Vec<_> = found
        .certs
        .iter()
        .map(|certificate| Certificate::from_der(certificate.as_ref()).to_owned())
        .collect();
    // Deprecated for having no post-quantum key exchange: what is fetched is public, and the other
    // provider brings a licence that `deny.toml` does not allow (ADR-0038).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::new_with_certs(&roots))
        .unversioned_rustls_crypto_provider(provider)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(https_only)
        .timeout_connect(Some(CONNECT_FOR))
        .timeout_global(Some(FETCH_FOR))
        .tls_config(tls)
        .build()
        .into();
    agent
        .get(address)
        .call()
        .and_then(|mut response| response.body_mut().with_config().limit(most).read_to_vec())
        .map_err(|error| error.to_string())
}

/// Writes a file beside its place and renames it over it, so that a file cut short never takes
/// its place.
pub(crate) fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    std::fs::File::create(&new)
        .and_then(|mut out| {
            out.write_all(bytes)?;
            out.sync_all()
        })
        .and_then(|()| std::fs::rename(&new, path))
        .inspect_err(|_| {
            // What was half written is not left; what cannot be removed stays.
            let _ = std::fs::remove_file(&new);
        })
}

/// A server that answers one request with a status and a body: its address, and the first line of
/// that request.
#[cfg(test)]
pub(crate) fn serve(
    status: &'static str,
    body: Vec<u8>,
) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let (asked, was_asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut request = [0; 4096];
        let read = stream.read(&mut request).unwrap_or(0);
        let line = String::from_utf8_lossy(&request[..read]);
        let _ = asked.send(line.lines().next().unwrap_or_default().to_owned());
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    });
    (format!("http://{address}"), was_asked)
}
