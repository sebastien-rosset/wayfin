//! What the engine knows, served as Signal K (SPEC-0165): discovery and resources over HTTP, live
//! values as deltas over a WebSocket. It is a client of the engine API and changes nothing.
//!
//! The server has no thread of its own: the program that embeds it calls [`Server::poll`] often.

mod http;
mod model;
mod options;
mod rest;
mod server;
mod stream;

pub use options::{Network, Options, RelayKind};
pub use server::Server;

/// What request heads and messages of a client are made of, for the fuzz target.
#[doc(hidden)]
pub mod fuzz {
    /// Reads `bytes` as a request head, and as the messages of a client.
    pub fn connection(bytes: &[u8]) {
        let options = crate::Options::default();
        if let Some(Ok(request)) = crate::http::parse(bytes) {
            let _ = crate::http::check(&request);
            let _ = crate::stream::Client::new(&request.query);
        }
        if let Ok(text) = std::str::from_utf8(bytes) {
            let mut client = crate::stream::Client::new("");
            let _ = client.message(text);
            let _ = client.deltas(&[], &options.self_context(), std::time::Duration::ZERO);
        }
    }
}
