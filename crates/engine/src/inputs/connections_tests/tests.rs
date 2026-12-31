//! SPEC-0145, criterion 13: a course output whose connection is still being opened.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use transport::Endpoint;

use super::*;

/// An endpoint whose open lasts until it is told to end, and which says what is written to it.
struct SlowOpen {
    opened: Receiver<()>,
    written: Sender<Vec<u8>>,
}

struct Quiet;

impl Read for Quiet {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(10));
        Err(ErrorKind::WouldBlock.into())
    }
}

struct Sink(Sender<Vec<u8>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(bytes.to_vec());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Endpoint for SlowOpen {
    type Reader = Quiet;

    fn open(&mut self, _: Option<u32>) -> std::io::Result<Quiet> {
        // Ends when told to, or when the sender is dropped.
        let _ = self.opened.recv_timeout(Duration::from_secs(10));
        Ok(Quiet)
    }

    fn writer(&self, _: &Quiet) -> std::io::Result<Option<Box<dyn Write + Send>>> {
        Ok(Some(Box::new(Sink(self.written.clone()))))
    }

    fn kind(&self) -> transport::Kind {
        transport::Kind::Datagram
    }
}

/// Opens the connection of the course output anew, with an open that lasts until the first of the
/// two ends is used.
fn reopen_slowly(
    inputs: &mut Inputs,
    connections: &[Connection],
) -> (Sender<()>, Receiver<Vec<u8>>) {
    assert!(inputs.apply(connections).is_empty());
    let id = inputs.pipeline().course_output().expect("an output");
    let running = inputs.running.iter_mut().find(|r| r.ids.contains(&id));
    let running = running.expect("open");
    // No tick has passed since `apply`, so nothing of the real open has been taken in.
    running.handles.clear();
    while inputs.events.try_recv().is_ok() {}
    let (open, opened) = mpsc::channel();
    let (written, sent) = mpsc::channel();
    let slow = SlowOpen { opened, written };
    let handle = inputs
        .thread(id, slow, transport::Config::udp())
        .expect("a thread");
    let running = inputs.running.iter_mut().find(|r| r.ids.contains(&id));
    running.expect("open").handles.push(handle);
    (open, sent)
}

/// A GPS and a course sent by UDP, then the same output to another destination.
fn steering_by_udp() -> (Inputs, TcpStream, [Connection; 2]) {
    let (gps_listener, gps_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let udp = |to: u16| {
        let here = free_udp_port();
        let body = format!(
            "schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {here}\n\
             send_to = \"127.0.0.1:{to}\"\ncourse_output = [\"xte\"]\n"
        );
        documents::read("pilot", &body).expect("a document")
    };
    let mut inputs = Inputs::start(&[gps_connection.clone(), udp(free_udp_port())]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(!output_cautioned(&inputs));
    let next = [gps_connection, udp(free_udp_port())];
    (inputs, gps, next)
}

/// SPEC-0145, criterion 13.
#[test]
fn a_course_due_while_its_connection_is_being_opened_is_not_a_failure() {
    let (mut inputs, mut gps, next) = steering_by_udp();
    let (open, sent) = reopen_slowly(&mut inputs, &next);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(200));
    assert!(!output_cautioned(&inputs));
    open.send(()).expect("open");
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(sent.try_recv().is_ok_and(|s| s.starts_with(b"$ECXTE")));
    assert!(!output_cautioned(&inputs));
}

/// SPEC-0145, criteria 8 and 13: an open that goes on is a failure.
#[test]
fn a_course_output_that_takes_too_long_to_open_is_cautioned() {
    let (mut inputs, mut gps, next) = steering_by_udp();
    let (_open, _sent) = reopen_slowly(&mut inputs, &next);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(output_cautioned(&inputs));
}
