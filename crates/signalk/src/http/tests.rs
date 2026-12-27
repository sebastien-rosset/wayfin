#![allow(clippy::expect_used, clippy::panic)]

use super::*;

fn request(head: &str) -> Request {
    parse(head.as_bytes())
        .expect("complete")
        .expect("a request")
}

fn get(headers: &str) -> Request {
    request(&format!("GET /signalk HTTP/1.1\r\n{headers}\r\n"))
}

#[test]
fn a_head_is_read_when_it_is_complete() {
    assert!(parse(b"GET / HTTP/1.1\r\nHost: a").is_none());
    assert_eq!(parse(b"\0\0\r\n\r\n"), Some(Err(())));
    let request = request("GET /a/b?subscribe=all HTTP/1.1\r\nHOST: localhost:1\r\n\r\nrest");
    assert_eq!(
        (request.path.as_str(), request.query.as_str()),
        ("/a/b", "subscribe=all")
    );
    assert_eq!(request.host.as_deref(), Some("localhost:1"));
    assert_eq!(request.upgrade, None);
}

#[test]
fn an_upgrade_needs_the_version_and_a_key() {
    let head = "Upgrade: WebSocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: abc\r\n";
    assert_eq!(get(head).upgrade.as_deref(), Some("abc"));
    assert_eq!(
        get("Upgrade: websocket\r\nSec-WebSocket-Key: abc\r\n").upgrade,
        None
    );
}

#[test]
fn only_addresses_and_local_names_from_this_server_are_answered() {
    for good in [
        "Host: 192.168.1.5:3000\r\n",
        "Host: [fd00::1]:3000\r\n",
        "Host: localhost\r\n",
        "Host: boat.local:3000\r\n",
        "Host: 10.0.0.1:3000\r\nOrigin: http://10.0.0.1:3000\r\n",
    ] {
        assert!(check(&get(good)), "{good}");
    }
    for bad in [
        "",
        "Host: evil.example:3000\r\n",
        "Host: 10.0.0.1:3000\r\nOrigin: http://evil.example\r\n",
        "Host: 10.0.0.1:3000\r\nOrigin: null\r\n",
    ] {
        assert!(!check(&get(bad)), "{bad}");
    }
}

#[test]
fn each_answer_names_its_status() {
    for (status, line) in [
        (200, "200 OK"),
        (400, "400 Bad Request"),
        (403, "403 Forbidden"),
        (404, "404 Not Found"),
        (405, "405 Method Not Allowed"),
        (500, "500 Internal Server Error"),
    ] {
        let answer = String::from_utf8(response(status, "{}")).expect("text");
        assert!(
            answer.starts_with(&format!("HTTP/1.1 {line}\r\n")),
            "{answer}"
        );
        assert!(answer.ends_with(
            "Content-Length: 2\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}"
        ));
    }
}
