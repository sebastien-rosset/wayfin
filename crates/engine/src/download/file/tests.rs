use std::sync::mpsc;

use super::*;

/// A server that answers each request with the next answer, and gives what was asked.
fn answering(
    answers: Vec<(&'static str, &'static str, &'static [u8], usize)>,
) -> (String, mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}/set.zip", listener.local_addr().expect("address"));
    let (asked, was_asked) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, headers, body, said) in answers {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut request = [0; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let _ = asked.send(String::from_utf8_lossy(&request[..read]).to_lowercase());
            // `usize::MAX` says no length: the answer ends with the connection.
            let length = if said == usize::MAX {
                String::new()
            } else {
                format!("Content-Length: {said}\r\n")
            };
            let head = format!("HTTP/1.1 {status}\r\n{headers}{length}Connection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    (address, was_asked)
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("file-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn get(address: &str, into: &Path, known: Option<&str>) -> Result<Got, Failed> {
    let agent = super::super::agent(false);
    get_file(&agent, address, into, known, 1_000, &mut |_, _| true)
}

// SPEC-0269, criterion 3
#[test]
fn a_file_cut_off_is_continued_from_where_it_stopped() {
    let dir = Dir::new("continued");
    let into = dir.0.join("set.zip");
    let (address, asked) = answering(vec![
        ("200 OK", "ETag: \"one\"\r\n", b"hello", 11),
        (
            "206 Partial Content",
            "ETag: \"one\"\r\nContent-Range: bytes 5-10/11\r\n",
            b" world",
            6,
        ),
    ]);
    assert!(matches!(get(&address, &into, None), Err(Failed::CutOff(_))));
    assert!(!into.exists());
    assert_eq!(
        get(&address, &into, None).expect("got"),
        Got::File(Some("\"one\"".to_owned()))
    );
    assert_eq!(std::fs::read(&into).expect("file"), b"hello world");
    let _ = asked.recv();
    let second = asked.recv().expect("asked");
    assert!(
        second.contains("range: bytes=5-") && second.contains("if-range: \"one\""),
        "{second}"
    );
}

// SPEC-0269, criterion 3
#[test]
fn a_file_that_changed_meanwhile_starts_over() {
    let dir = Dir::new("changed");
    let into = dir.0.join("set.zip");
    let (address, _asked) = answering(vec![
        ("200 OK", "ETag: \"one\"\r\n", b"hello", 11),
        ("200 OK", "ETag: \"two\"\r\n", b"other", 5),
    ]);
    assert!(get(&address, &into, None).is_err());
    assert_eq!(
        get(&address, &into, None).expect("got"),
        Got::File(Some("\"two\"".to_owned()))
    );
    assert_eq!(std::fs::read(&into).expect("file"), b"other");
}

// SPEC-0269, criterion 4
#[test]
fn a_file_known_already_is_not_fetched() {
    let dir = Dir::new("known");
    let into = dir.0.join("set.zip");
    let (address, asked) = answering(vec![("304 Not Modified", "", b"", 0)]);
    assert_eq!(
        get(&address, &into, Some("\"one\"")).expect("got"),
        Got::Unchanged
    );
    assert!(
        asked
            .recv()
            .expect("asked")
            .contains("if-none-match: \"one\"")
    );
    assert!(!into.exists());
}

// SPEC-0269, criterion 3
#[test]
fn a_file_continued_keeps_its_tag_and_a_tag_alone_asks_for_no_part() {
    let dir = Dir::new("tag");
    let into = dir.0.join("set.zip");
    let (address, _asked) = answering(vec![
        ("200 OK", "ETag: \"one\"\r\n", b"hello", 11),
        (
            "206 Partial Content",
            "Content-Range: bytes 5-10/11\r\n",
            b" world",
            6,
        ),
    ]);
    assert!(get(&address, &into, None).is_err());
    assert_eq!(
        get(&address, &into, None).expect("got"),
        Got::File(Some("\"one\"".to_owned()))
    );

    let into = dir.0.join("other.zip");
    std::fs::write(beside(&into, ".tag"), "\"old\"").expect("a tag");
    let (address, asked) = answering(vec![("304 Not Modified", "", b"", 0)]);
    get(&address, &into, Some("\"one\"")).expect("got");
    let asked = asked.recv().expect("asked");
    assert!(
        asked.contains("if-none-match") && !asked.contains("range:"),
        "{asked}"
    );
}

// SPEC-0269, criterion 3
#[test]
fn a_file_may_be_as_large_as_allowed_and_no_larger() {
    let dir = Dir::new("large");
    let into = dir.0.join("set.zip");
    let agent = super::super::agent(false);
    let most = |address: &str, most| get_file(&agent, address, &into, None, most, &mut |_, _| true);
    let (address, _asked) = answering(vec![("200 OK", "", b"hello", 5)]);
    assert!(most(&address, 5).is_ok());
    let (address, _asked) = answering(vec![("200 OK", "", b"hello world", usize::MAX)]);
    assert!(matches!(most(&address, 5), Err(Failed::TooLarge)));
}

// SPEC-0269, criterion 3: a part that has all of the file is the file.
#[test]
fn a_part_that_is_the_whole_file_is_not_fetched_again() {
    let dir = Dir::new("whole");
    let into = dir.0.join("set.zip");
    std::fs::write(beside(&into, ".part"), b"hello").expect("a part");
    std::fs::write(beside(&into, ".tag"), "\"one\"").expect("a tag");
    let (address, _asked) = answering(vec![(
        "416 Range Not Satisfiable",
        "Content-Range: bytes */5\r\n",
        b"",
        0,
    )]);
    assert_eq!(
        get(&address, &into, None).expect("got"),
        Got::File(Some("\"one\"".to_owned()))
    );
    assert_eq!(std::fs::read(&into).expect("file"), b"hello");
}

// SPEC-0269, criterion 9
#[test]
fn a_wait_asked_of_a_file_is_kept() {
    let dir = Dir::new("asked");
    let into = dir.0.join("set.zip");
    let (address, asked) = answering(vec![(
        "429 Too Many Requests",
        "Retry-After: 90\r\n",
        b"",
        0,
    )]);
    assert!(matches!(
        get(&address, &into, None),
        Err(Failed::Status(429))
    ));
    assert!(matches!(
        get(&address, &into, None),
        Err(Failed::Status(503))
    ));
    assert_eq!(asked.try_iter().count(), 1);
}

// SPEC-0269, criterion 9: a caller waiting for a busy server is still heard.
#[test]
fn a_file_waiting_for_the_server_can_be_stopped() {
    let dir = Dir::new("busy");
    let into = dir.0.join("set.zip");
    let address = "http://busy.invalid/set.zip";
    let turn = super::super::GATE.turn_of("http://busy.invalid");
    let held = turn.lock().expect("free");
    let agent = super::super::agent(false);
    let got = get_file(&agent, address, &into, None, 10, &mut |_, _| false);
    assert!(matches!(got, Err(Failed::Stopped)), "{got:?}");
    drop(held);
}
