//! The sockets: who is connected, and what is read from and written to each.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use engine_api::{Engine, LibraryRead, utc_text};
use serde_json::json;
use tungstenite::handshake::derive_accept_key;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

use crate::http::{self, MOST_HEAD};
use crate::model;
use crate::options::Options;
use crate::rest;
use crate::stream::Client;

/// The most connections at once.
const MOST_CLIENTS: usize = 16;
/// How long a request may take to arrive, and its answer to be read.
const PATIENCE: Duration = Duration::from_secs(5);
/// The longest message of a client, and the most that may wait for one.
const MOST_MESSAGE: usize = 16 * 1024;
const MOST_WAITING: usize = 1024 * 1024;
/// How often the values are looked at for the stream.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// The most messages of one client that are taken in one poll.
const AT_ONCE: usize = 16;

/// A Signal K server. It does nothing until it is polled.
#[derive(Debug)]
pub struct Server {
    listener: TcpListener,
    options: Options,
    connections: Vec<Connection>,
    origin: Instant,
    looked: Option<Instant>,
}

#[derive(Debug)]
enum Connection {
    /// The request is arriving.
    Asking {
        stream: TcpStream,
        read: Vec<u8>,
        since: Instant,
    },
    /// The answer is leaving; then the connection is closed.
    Answering {
        stream: TcpStream,
        answer: Vec<u8>,
        written: usize,
        since: Instant,
    },
    Streaming {
        socket: Box<WebSocket<TcpStream>>,
        client: Box<Client>,
    },
}

impl Server {
    /// Listens on `address`.
    ///
    /// # Errors
    ///
    /// The address cannot be listened on.
    pub fn bind(address: SocketAddr, options: Options) -> io::Result<Self> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            options,
            connections: Vec::new(),
            origin: Instant::now(),
            looked: None,
        })
    }

    /// The address that is listened on.
    ///
    /// # Errors
    ///
    /// The system does not say.
    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Does what can be done without waiting: takes new connections, reads and answers, and sends
    /// what is due.
    pub fn poll(&mut self, engine: &impl Engine, library: &impl LibraryRead) {
        self.accept();
        for mut connection in std::mem::take(&mut self.connections) {
            if let Some(next) = self.serve(&mut connection, engine, library) {
                self.connections.push(next.unwrap_or(connection));
            }
        }
        if self.looked.is_none_or(|at| at.elapsed() >= LOOK_EVERY) {
            self.looked = Some(Instant::now());
            self.send(engine);
        }
    }

    fn accept(&mut self) {
        // No more than would fill the server, so that a flood does not keep the loop here.
        for _ in 0..MOST_CLIENTS {
            let Ok((stream, from)) = self.listener.accept() else {
                return;
            };
            if !self.options.admits(from.ip())
                || self.connections.len() >= MOST_CLIENTS
                || stream.set_nonblocking(true).is_err()
            {
                continue;
            }
            self.connections.push(Connection::Asking {
                stream,
                read: Vec::new(),
                since: Instant::now(),
            });
        }
    }

    /// Goes on with one connection: `None` to close it, `Some(None)` to keep it as it is.
    fn serve(
        &self,
        connection: &mut Connection,
        engine: &impl Engine,
        library: &impl LibraryRead,
    ) -> Option<Option<Connection>> {
        match connection {
            Connection::Asking {
                stream,
                read,
                since,
            } => {
                let mut bytes = [0; 2048];
                loop {
                    match stream.read(&mut bytes) {
                        Ok(0) => return None,
                        Ok(count) => read.extend_from_slice(&bytes[..count]),
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                        Err(_) => return None,
                    }
                    if read.len() > MOST_HEAD {
                        break;
                    }
                }
                match http::parse(read) {
                    Some(Ok(request)) if request.length <= MOST_HEAD => {
                        let stream = stream.try_clone().ok()?;
                        let rest = read.split_off(request.length);
                        self.answer(stream, &request, rest, engine, library)
                            .map(Some)
                    }
                    None if read.len() <= MOST_HEAD && since.elapsed() < PATIENCE => Some(None),
                    _ => None,
                }
            }
            Connection::Answering {
                stream,
                answer,
                written,
                since,
            } => loop {
                match stream.write(&answer[*written..]) {
                    Ok(0) => break None,
                    Ok(count) => {
                        *written += count;
                        if *written >= answer.len() {
                            break None;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        break (since.elapsed() < PATIENCE).then_some(None);
                    }
                    Err(_) => break None,
                }
            },
            Connection::Streaming { socket, client } => {
                for _ in 0..AT_ONCE {
                    match socket.read() {
                        Ok(Message::Text(text)) => {
                            if let Some(answer) = client.message(&text) {
                                queued(socket.send(Message::text(answer)))?;
                            }
                        }
                        Ok(Message::Close(_)) => return None,
                        Ok(_) => {}
                        Err(error) => {
                            queued(Err(error))?;
                            break;
                        }
                    }
                }
                queued(socket.flush())?;
                Some(None)
            }
        }
    }

    /// The connection as it goes on after its request.
    fn answer(
        &self,
        mut stream: TcpStream,
        request: &http::Request,
        rest: Vec<u8>,
        engine: &impl Engine,
        library: &impl LibraryRead,
    ) -> Option<Connection> {
        let answering = |stream, answer| Connection::Answering {
            stream,
            answer,
            written: 0,
            since: Instant::now(),
        };
        if !http::check(request) {
            return Some(answering(stream, http::response(403, "{}")));
        }
        let upgrade = request
            .upgrade
            .as_ref()
            .filter(|_| request.method == "GET" && request.path == "/signalk/v1/stream");
        let Some(key) = upgrade else {
            let view = engine.read();
            let (status, body) = rest::respond(request, &view, &self.options, library);
            return Some(answering(stream, http::response(status, &body)));
        };
        let switching = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {}\r\n\r\n",
            derive_accept_key(key.as_bytes())
        );
        // A new connection has room for these few bytes; one that has not is closed.
        stream.write_all(switching.as_bytes()).ok()?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(MOST_MESSAGE))
            .max_frame_size(Some(MOST_MESSAGE))
            .write_buffer_size(0)
            .max_write_buffer_size(MOST_WAITING);
        let mut socket = WebSocket::from_partially_read(stream, rest, Role::Server, Some(config));
        let mut hello = json!({
            "name": "engine",
            "version": model::VERSION,
            "self": self.options.self_context(),
            "roles": ["master", "main"],
        });
        if let (Some(millis), Some(object)) = (engine.read().date().millis, hello.as_object_mut()) {
            object.insert("timestamp".to_owned(), utc_text(millis).into());
        }
        queued(socket.send(Message::text(hello.to_string())))?;
        Some(Connection::Streaming {
            socket: Box::new(socket),
            client: Box::new(Client::new(&request.query)),
        })
    }

    /// Sends each client of the stream what is due.
    fn send(&mut self, engine: &impl Engine) {
        let streaming =
            |connection: &Connection| matches!(connection, Connection::Streaming { .. });
        if !self.connections.iter().any(streaming) {
            return;
        }
        let items = model::items(&engine.read(), &self.options);
        let own = self.options.self_context();
        let now = self.origin.elapsed();
        self.connections.retain_mut(|connection| {
            let Connection::Streaming { socket, client } = connection else {
                return true;
            };
            client
                .deltas(&items, &own, now)
                .into_iter()
                .all(|delta| queued(socket.send(Message::text(delta))).is_some())
        });
    }
}

/// `Some` when the socket goes on: what could not be written now waits in its buffer.
fn queued(result: Result<(), tungstenite::Error>) -> Option<()> {
    match result {
        Ok(()) => Some(()),
        Err(tungstenite::Error::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Some(()),
        Err(_) => None,
    }
}
