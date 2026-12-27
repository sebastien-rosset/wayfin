//! Fetching a file when a person asks, and saving it whole (ADR-0038).

#[cfg(test)]
use std::io::{Read as _, Write as _};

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
