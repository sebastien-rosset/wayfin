//! A TCP server endpoint: devices that connect in (SPEC-0030).
//!
//! One acceptor thread listens, checks each peer's address against the allowlist and the number of
//! open connections, and hands an allowed peer to a free place. A place is an [`Endpoint`]: the
//! connection loop of SPEC-0021 reads from it like from any other. Only the guard's sentences are
//! written to a peer, when the caller sends them (SPEC-0157).

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use socket2::{SockRef, TcpKeepalive};

use super::{TcpWriter, never_late};
use crate::connection::{Endpoint, Kind, READ_TIMEOUT, WRITE_TIMEOUT};

/// The most connections a server accepts at once (SPEC-0030, Decision 3).
pub const MAX_LIMIT: usize = 16;
/// The default number of connections (Decision 3).
pub const DEFAULT_LIMIT: usize = 4;

/// How long the acceptor sleeps when no peer is waiting.
const ACCEPT_STEP: Duration = Duration::from_millis(10);
/// How long a free place waits for a peer before it answers "nothing yet".
const PLACE_WAIT: Duration = Duration::from_millis(100);
/// How often a free place looks for a peer while it waits.
const PLACE_STEP: Duration = Duration::from_millis(5);
/// How long a peer is quiet before it is probed, and then how often (SPEC-0157, Decision 4).
const KEEPALIVE_IDLE: Duration = Duration::from_secs(10);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(1);

/// One address or range of an allowlist, with the bits after the prefix cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Net {
    V4 { net: u32, mask: u32 },
    V6 { net: u128, mask: u128 },
}

impl Net {
    fn contains(self, ip: IpAddr) -> bool {
        match (self, ip) {
            (Net::V4 { net, mask }, IpAddr::V4(ip)) => u32::from(ip) & mask == net,
            (Net::V6 { net, mask }, IpAddr::V6(ip)) => u128::from(ip) & mask == net,
            _ => false,
        }
    }
}

/// Which peers may connect: single addresses and CIDR ranges.
///
/// An IPv4 address that arrives on an IPv6 socket (`::ffff:a.b.c.d`) is compared as
/// IPv4, in an entry too. The port of a peer does not matter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Allowlist {
    nets: Vec<Net>,
}

/// An entry of an allowlist that is not an address or a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowlistError {
    /// The entry, as given (without the spaces around it).
    pub entry: String,
    /// What is wrong with it.
    pub reason: &'static str,
}

impl Allowlist {
    /// Whether no entry is listed.
    pub fn is_empty(&self) -> bool {
        self.nets.is_empty()
    }

    /// Whether an entry is IPv6, so that the server has to listen on it.
    pub fn has_ipv6(&self) -> bool {
        self.nets.iter().any(|net| matches!(net, Net::V6 { .. }))
    }

    /// Whether `ip` is in an entry.
    pub fn allows(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
            v4 => v4,
        };
        self.nets.iter().any(|net| net.contains(ip))
    }
}

fn v4_net(ip: Ipv4Addr, prefix: u32) -> Net {
    let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
    Net::V4 {
        net: u32::from(ip) & mask,
        mask,
    }
}

fn parse_entry(entry: &str) -> Result<Net, &'static str> {
    if entry.is_empty() {
        return Err("an empty entry");
    }
    let (address, prefix) = match entry.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (entry, None),
    };
    let ip: IpAddr = address.parse().map_err(|_| "not an IP address")?;
    let width: u32 = if ip.is_ipv4() { 32 } else { 128 };
    let prefix = match prefix {
        None => width,
        // Digits only: `+3` and `-1` are not prefix lengths.
        Some(text) if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => {
            match text.parse::<u32>() {
                Ok(n) if n <= width => n,
                _ => return Err("the prefix is longer than the address"),
            }
        }
        Some(_) => return Err("the prefix is not a number"),
    };
    Ok(match ip {
        IpAddr::V4(ip) => v4_net(ip, prefix),
        IpAddr::V6(ip) => {
            // Peers are compared as IPv4 when they are IPv4-mapped, so such an entry is IPv4 too.
            if let (Some(v4), Some(prefix)) = (ip.to_ipv4_mapped(), prefix.checked_sub(96)) {
                return Ok(v4_net(v4, prefix));
            }
            let mask = u128::MAX.checked_shl(128 - prefix).unwrap_or(0);
            Net::V6 {
                net: u128::from(ip) & mask,
                mask,
            }
        }
    })
}

/// Reads a comma-separated allowlist (`192.168.1.0/24, fd00::/8, 10.0.0.7`). Text of nothing but spaces
/// is an empty list; an empty entry between commas is an error.
pub fn parse_allowlist(text: &str) -> Result<Allowlist, AllowlistError> {
    if text.trim().is_empty() {
        return Ok(Allowlist::default());
    }
    let mut nets = Vec::new();
    for entry in text.split(',').map(str::trim) {
        match parse_entry(entry) {
            Ok(net) => nets.push(net),
            Err(reason) => {
                return Err(AllowlistError {
                    entry: entry.to_owned(),
                    reason,
                });
            }
        }
    }
    Ok(Allowlist { nets })
}

/// What a server is built from.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// The address to listen on; `None` is loopback (Decision 2). `::` is every interface, on IPv6
    /// and on IPv4 (SPEC-0030, criterion 14).
    pub address: Option<IpAddr>,
    /// The port; 0 asks for a free one.
    pub port: u16,
    /// Who may connect.
    pub allowlist: Allowlist,
    /// How many connections at once, 1 to [`MAX_LIMIT`].
    pub limit: usize,
}

impl ServerConfig {
    /// Loopback, the default limit.
    pub fn new(port: u16, allowlist: Allowlist) -> Self {
        Self {
            address: None,
            port,
            allowlist,
            limit: DEFAULT_LIMIT,
        }
    }
}

/// Why a server could not be built.
#[derive(Debug)]
pub enum ServerError {
    /// The allowlist has no entry.
    NoAllowlist,
    /// The limit is 0 or more than [`MAX_LIMIT`].
    BadLimit(usize),
    /// The socket could not be bound.
    Bind(io::Error),
}

/// What a server has done so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServerStats {
    /// Connections handed to a place.
    pub accepted: u64,
    /// Peers closed because their address is not on the allowlist.
    pub refused_not_allowed: u64,
    /// Peers closed because every place was taken.
    pub refused_full: u64,
}

/// What the acceptor and the places share.
#[derive(Debug, Default)]
struct Shared {
    stop: AtomicBool,
    /// For each place, whether it has a peer that is not yet closed.
    busy: [AtomicBool; MAX_LIMIT],
    stats: Mutex<ServerStats>,
}

impl Shared {
    fn count(&self, change: impl FnOnce(&mut ServerStats)) {
        // A poisoned lock only means a panic elsewhere; the counters are still numbers.
        change(&mut self.stats.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// A listening socket that hands allowed peers to places.
#[derive(Debug)]
pub struct TcpServer {
    local: SocketAddr,
    shared: Arc<Shared>,
    /// The peers of each place, one queue for each.
    peers: Vec<Arc<Mutex<Receiver<Accepted>>>>,
    thread: Option<JoinHandle<()>>,
}

impl TcpServer {
    /// Binds and starts accepting.
    pub fn bind(config: ServerConfig) -> Result<Self, ServerError> {
        if config.allowlist.is_empty() {
            return Err(ServerError::NoAllowlist);
        }
        if config.limit == 0 || config.limit > MAX_LIMIT {
            return Err(ServerError::BadLimit(config.limit));
        }
        let address = config.address.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let (listener, second) = listen(address, config.port).map_err(ServerError::Bind)?;
        Self::serve(listener, second, config).map_err(ServerError::Bind)
    }

    /// Starts accepting on the socket, and on the second one if there is one.
    fn serve(
        listener: TcpListener,
        second: Option<TcpListener>,
        config: ServerConfig,
    ) -> io::Result<Self> {
        let local = listener.local_addr()?;
        let listeners: Vec<TcpListener> = std::iter::once(listener).chain(second).collect();
        for listener in &listeners {
            listener.set_nonblocking(true)?;
        }
        let shared = Arc::new(Shared::default());
        let (senders, receivers): (Vec<_>, Vec<_>) =
            (0..config.limit).map(|_| mpsc::channel()).unzip();
        let acceptor = Acceptor {
            listeners,
            allowlist: config.allowlist,
            shared: Arc::clone(&shared),
            senders,
        };
        let thread = std::thread::Builder::new()
            .name("tcp-server".to_owned())
            .spawn(move || acceptor.run())?;
        Ok(Self {
            local,
            shared,
            peers: receivers
                .into_iter()
                .map(|receiver| Arc::new(Mutex::new(receiver)))
                .collect(),
            thread: Some(thread),
        })
    }

    /// The address bound.
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// One endpoint for each place (as many as the limit), in order: a peer takes the first free one.
    pub fn places(&self) -> Vec<ServerEndpoint> {
        self.peers
            .iter()
            .map(|peers| ServerEndpoint {
                shared: Arc::clone(&self.shared),
                peers: Arc::clone(peers),
            })
            .collect()
    }

    /// The counters.
    pub fn stats(&self) -> ServerStats {
        *self
            .shared
            .stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Closes the socket and ends the acceptor.
    pub fn stop(self) {}
}

/// The sockets that listen on `address`: one, or two where `::` does not take IPv4 peers.
fn listen(address: IpAddr, port: u16) -> io::Result<(TcpListener, Option<TcpListener>)> {
    if address != IpAddr::V6(Ipv6Addr::UNSPECIFIED) {
        return Ok((TcpListener::bind((address, port))?, None));
    }
    // Whether `::` takes IPv4 peers too depends on the system (Linux and macOS do by default, Windows
    // does not), and the standard library cannot ask. With IPv4 bound first, a second socket on `::`
    // succeeds where it is IPv6 only and is refused where it would take the same peers.
    let v4 = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
    let port = v4.local_addr()?.port();
    match TcpListener::bind((address, port)) {
        Ok(v6) => Ok((v6, Some(v4))),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            drop(v4);
            Ok((TcpListener::bind((address, port))?, None))
        }
        Err(error) => Err(error),
    }
}

impl Drop for TcpServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // A panic in the acceptor has nothing left to report here.
            let _ = thread.join();
        }
    }
}

struct Acceptor {
    listeners: Vec<TcpListener>,
    allowlist: Allowlist,
    shared: Arc<Shared>,
    /// One for each place.
    senders: Vec<Sender<Accepted>>,
}

impl Acceptor {
    fn run(self) {
        loop {
            if self.shared.stop.load(Ordering::Relaxed) {
                return;
            }
            let mut idle = true;
            for listener in &self.listeners {
                if let Ok((stream, peer)) = listener.accept() {
                    self.admit(stream, peer);
                    idle = false;
                }
            }
            // Nothing waiting, or a peer that left before it was accepted, or no file descriptor for
            // now: look again shortly.
            if idle {
                std::thread::sleep(ACCEPT_STEP);
            }
        }
    }

    /// Decides what happens to one peer. A refused peer costs a close, never a thread.
    fn admit(&self, stream: TcpStream, peer: SocketAddr) {
        if !self.allowlist.allows(peer.ip()) {
            self.shared.count(|s| s.refused_not_allowed += 1);
            return;
        }
        // Only this thread takes a place, so a free one stays free until it is taken below.
        let free = self
            .senders
            .iter()
            .zip(&self.shared.busy)
            .enumerate()
            .find(|(_, (_, busy))| !busy.load(Ordering::Relaxed));
        let Some((place, (sender, busy))) = free else {
            self.shared.count(|s| s.refused_full += 1);
            return;
        };
        // The stream may inherit the listener's non-blocking mode; the reads wait, with a timeout.
        if prepare(&stream).is_err() {
            return;
        }
        busy.store(true, Ordering::Relaxed);
        let accepted = Accepted {
            stream,
            shared: Arc::clone(&self.shared),
            place,
        };
        // If the places are gone the send fails, and dropping the peer frees its place again.
        if sender.send(accepted).is_ok() {
            self.shared.count(|s| s.accepted += 1);
        }
    }
}

/// Makes an accepted stream ready for the connection loop: blocking reads that time out, no delay,
/// the bounds of a connection that is written to, and probes that find a peer that is gone.
fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    stream.set_nodelay(true)?;
    never_late(stream)?;
    let probes = TcpKeepalive::new()
        .with_time(KEEPALIVE_IDLE)
        .with_interval(KEEPALIVE_INTERVAL);
    SockRef::from(stream).set_tcp_keepalive(&probes)
}

/// One place of a server: an [`Endpoint`] that waits for an allowed peer.
#[derive(Debug)]
pub struct ServerEndpoint {
    shared: Arc<Shared>,
    peers: Arc<Mutex<Receiver<Accepted>>>,
}

/// What is read from an accepted peer. Closing it frees its place.
#[derive(Debug)]
pub struct Accepted {
    stream: TcpStream,
    shared: Arc<Shared>,
    place: usize,
}

impl Read for Accepted {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buffer)
    }
}

impl Drop for Accepted {
    fn drop(&mut self) {
        if let Some(busy) = self.shared.busy.get(self.place) {
            busy.store(false, Ordering::Relaxed);
        }
    }
}

impl Endpoint for ServerEndpoint {
    type Reader = Accepted;

    /// Waits a short time for a peer; `WouldBlock` says there is none yet (SPEC-0030, criterion 13).
    fn open(&mut self, baud: Option<u32>) -> io::Result<Accepted> {
        let _ = baud;
        let deadline = Instant::now() + PLACE_WAIT;
        loop {
            // The lock is held for one look, not for the wait, so the places do not queue behind one.
            let next = self
                .peers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .try_recv();
            match next {
                Ok(peer) => return Ok(peer),
                Err(TryRecvError::Disconnected) => {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                Err(TryRecvError::Empty) => {}
            }
            if self.shared.stop.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            std::thread::sleep(PLACE_STEP);
        }
    }

    fn writer(&self, reader: &Accepted) -> io::Result<Option<Box<dyn Write + Send>>> {
        TcpWriter::boxed(&reader.stream).map(Some)
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
