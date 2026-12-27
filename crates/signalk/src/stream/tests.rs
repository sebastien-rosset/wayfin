#![allow(clippy::expect_used, clippy::panic)]

use super::*;

const OWN: &str = "vessels.urn:mrn:signalk:uuid:own";
const OTHER: &str = "vessels.urn:mrn:imo:mmsi:211000001";

fn item(context: &str, path: &str, report: u64) -> Item {
    Item {
        context: context.to_owned(),
        path: path.to_owned(),
        value: json!(report),
        source: "gps".to_owned(),
        time: None,
        report,
    }
}

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// The paths and values of the deltas, with the vessel.
fn sent(deltas: &[String]) -> Vec<(String, String, Json)> {
    let mut sent = Vec::new();
    for delta in deltas {
        let delta: Json = serde_json::from_str(delta).expect("JSON");
        for update in delta["updates"].as_array().expect("updates") {
            for value in update["values"].as_array().expect("values") {
                sent.push((
                    delta["context"].as_str().expect("context").to_owned(),
                    value["path"].as_str().expect("path").to_owned(),
                    value["value"].clone(),
                ));
            }
        }
    }
    sent
}

fn line(context: &str, path: &str, value: Json) -> (String, String, Json) {
    (context.to_owned(), path.to_owned(), value)
}

#[test]
fn a_report_is_sent_once_and_a_lost_one_is_nulled_once() {
    let mut client = Client::new("");
    let items = [item(OWN, "navigation.position", 1)];
    assert_eq!(
        sent(&client.deltas(&items, OWN, seconds(0))),
        [line(OWN, "navigation.position", json!(1))]
    );
    assert!(client.deltas(&items, OWN, seconds(5)).is_empty());
    assert_eq!(
        sent(&client.deltas(&[], OWN, seconds(6))),
        [line(OWN, "navigation.position", Json::Null)]
    );
    assert!(client.deltas(&[], OWN, seconds(7)).is_empty());
}

#[test]
fn a_new_report_waits_for_the_period() {
    let mut client = Client::new("");
    client.deltas(&[item(OWN, "a", 1)], OWN, seconds(10));
    let next = [item(OWN, "a", 2)];
    assert!(
        client
            .deltas(&next, OWN, Duration::from_millis(10_500))
            .is_empty()
    );
    assert_eq!(client.deltas(&next, OWN, seconds(11)).len(), 1);
}

#[test]
fn the_query_chooses_the_vessels() {
    let items = [item(OWN, "a", 1), item(OTHER, "a", 1)];
    let count = |query: &str| sent(&Client::new(query).deltas(&items, OWN, seconds(1))).len();
    assert_eq!(count(""), 1);
    assert_eq!(count("subscribe=self"), 1);
    assert_eq!(count("x=1&subscribe=all"), 2);
    assert_eq!(count("subscribe=none"), 0);
}

#[test]
fn messages_change_what_is_sent() {
    let items = [
        item(OWN, "navigation.position", 1),
        item(OWN, "environment.depth.belowKeel", 1),
        item(OTHER, "navigation.position", 1),
    ];
    let mut client = Client::new("subscribe=none");
    client.message(
        r#"{"context":"vessels.self","subscribe":[{"path":"navigation.*","period":100}]}"#,
    );
    assert_eq!(
        sent(&client.deltas(&items, OWN, seconds(1))),
        [line(OWN, "navigation.position", json!(1))]
    );
    // The shortest period is held to.
    let next = [item(OWN, "navigation.position", 2)];
    assert!(
        client
            .deltas(&next, OWN, Duration::from_millis(1100))
            .is_empty()
    );
    assert_eq!(
        client.deltas(&next, OWN, Duration::from_millis(1200)).len(),
        1
    );
    client.message(r#"{"context":"*","unsubscribe":[{"path":"*"}]}"#);
    assert!(client.deltas(&items, OWN, seconds(9)).is_empty());
    client.message(r#"{"context":"vessels.*","subscribe":[{"path":"*.position"}]}"#);
    assert_eq!(sent(&client.deltas(&items, OWN, seconds(9))).len(), 2);
}

#[test]
fn a_request_is_refused_and_other_text_is_passed_over() {
    let mut client = Client::new("");
    let answer = client
        .message(r#"{"requestId":"1","put":{"path":"steering.autopilot.state","value":"auto"}}"#)
        .expect("an answer");
    let answer: Json = serde_json::from_str(&answer).expect("JSON");
    assert_eq!(answer["statusCode"], 405);
    assert_eq!(answer["requestId"], "1");
    for text in ["", "[", "{}", r#"{"subscribe":[{}]}"#, "3"] {
        assert_eq!(client.message(text), None, "{text}");
    }
    assert_eq!(client.subscriptions.len(), 1);
}

#[test]
fn subscriptions_are_bounded() {
    let mut client = Client::new("subscribe=none");
    for n in 0..200 {
        client.message(&format!(r#"{{"subscribe":[{{"path":"a{n}"}}]}}"#));
    }
    assert_eq!(client.subscriptions.len(), MOST_SUBSCRIPTIONS);
}

#[test]
fn a_star_stands_for_any_text() {
    for (pattern, text) in [
        ("*", ""),
        ("*", "a.b"),
        ("a.*", "a.b.c"),
        ("*.c", "a.b.c"),
        ("a*c*e", "abcde"),
        ("abc", "abc"),
    ] {
        assert!(matches(pattern, text), "{pattern} {text}");
    }
    for (pattern, text) in [("a.*", "a"), ("abc", "abd"), ("*.c", "a.cd"), ("", "a")] {
        assert!(!matches(pattern, text), "{pattern} {text}");
    }
}

#[test]
fn a_pattern_goes_back_as_often_as_it_must() {
    for (pattern, text) in [("a*bc", "abbbc"), ("*ab*ab", "aabxab"), ("a*a*a", "aaaa")] {
        assert!(matches(pattern, text), "{pattern} {text}");
    }
    for (pattern, text) in [("a*bc", "abbb"), ("*ab*ab", "abxa")] {
        assert!(!matches(pattern, text), "{pattern} {text}");
    }
}

fn subscribe(client: &mut Client, context: &str, path: &str) {
    client.message(&format!(
        r#"{{"context":"{context}","subscribe":[{{"path":"{path}"}}]}}"#
    ));
}

#[test]
fn patterns_up_to_the_longest_are_taken() {
    let mut client = Client::new("subscribe=none");
    let longest = "a".repeat(LONGEST_PATTERN);
    subscribe(&mut client, &longest, &longest);
    assert_eq!(client.subscriptions.len(), 1);
    subscribe(&mut client, "*", &format!("{longest}a"));
    subscribe(&mut client, &format!("{longest}a"), "*");
    assert_eq!(client.subscriptions.len(), 1);
}

#[test]
fn only_what_is_named_is_unsubscribed_or_replaced() {
    let mut client = Client::new("subscribe=none");
    let held = |client: &Client| {
        client
            .subscriptions
            .iter()
            .map(|held| format!("{} {}", held.context, held.path))
            .collect::<Vec<_>>()
    };
    for context in ["x", "y"] {
        for path in ["a", "b"] {
            subscribe(&mut client, context, path);
        }
    }
    // Asked for again, it is held once.
    subscribe(&mut client, "x", "a");
    assert_eq!(held(&client), ["x b", "y a", "y b", "x a"]);
    client.message(r#"{"context":"x","unsubscribe":[{"path":"a"}]}"#);
    assert_eq!(held(&client), ["x b", "y a", "y b"]);
    client.message(r#"{"context":"y","unsubscribe":[{"path":"*"}]}"#);
    assert_eq!(held(&client), ["x b"]);
    client.message(r#"{"context":"*","unsubscribe":[{"path":"b"}]}"#);
    assert_eq!(held(&client), [""; 0]);
}

#[test]
fn an_update_names_its_source_and_time_when_it_has_them() {
    let mut client = Client::new("");
    let mut one = item(OWN, "a", 1);
    one.time = Some(0);
    let delta = client.deltas(&[one], OWN, seconds(1)).remove(0);
    let delta: Json = serde_json::from_str(&delta).expect("JSON");
    assert_eq!(delta["updates"][0]["$source"], "gps");
    assert_eq!(delta["updates"][0]["timestamp"], utc_text(0));
    let delta = client.deltas(&[], OWN, seconds(2)).remove(0);
    let delta: Json = serde_json::from_str(&delta).expect("JSON");
    assert!(delta["updates"][0].get("$source").is_none());
    assert!(delta["updates"][0].get("timestamp").is_none());
}
