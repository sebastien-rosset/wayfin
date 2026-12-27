//! The head of an HTTP request, and who may send it.

use std::net::IpAddr;

/// The longest request head.
pub(crate) const MOST_HEAD: usize = 8 * 1024;

/// What a request asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub host: Option<String>,
    pub origin: Option<String>,
    /// The key of a WebSocket upgrade.
    pub upgrade: Option<String>,
    /// How many bytes the head took; what follows belongs to what comes after it.
    pub length: usize,
}

/// The request in `bytes`: `None` while its head is not complete, an error if it is none.
pub(crate) fn parse(bytes: &[u8]) -> Option<Result<Request, ()>> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    let length = match request.parse(bytes) {
        Ok(httparse::Status::Complete(length)) => length,
        Ok(httparse::Status::Partial) => return None,
        Err(_) => return Some(Err(())),
    };
    let (Some(method), Some(target)) = (request.method, request.path) else {
        return Some(Err(()));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .and_then(|header| std::str::from_utf8(header.value).ok())
            .map(str::trim)
    };
    let websocket = header("upgrade").is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
        && header("sec-websocket-version") == Some("13");
    Some(Ok(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        host: header("host").map(str::to_owned),
        origin: header("origin").map(str::to_owned),
        upgrade: header("sec-websocket-key")
            .filter(|_| websocket)
            .map(str::to_owned),
        length,
    }))
}

/// Whether the request may be answered: it names this server by an address or a local name, and a
/// browser that sends it got its page from here. A page elsewhere cannot read the boat.
pub(crate) fn check(request: &Request) -> bool {
    let Some(host) = request.host.as_deref() else {
        return false;
    };
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split_once(']').map_or(rest, |(name, _)| name),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    let lower = name.to_ascii_lowercase();
    let known = name.parse::<IpAddr>().is_ok() || lower == "localhost" || lower.ends_with(".local");
    known
        && request.origin.as_deref().is_none_or(|origin| {
            origin
                .strip_prefix("http://")
                .or_else(|| origin.strip_prefix("https://"))
                .is_some_and(|from| from.eq_ignore_ascii_case(host))
        })
}

/// A whole response with a JSON body, after which the connection is closed.
pub(crate) fn response(status: u16, body: &str) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[cfg(test)]
mod tests;
