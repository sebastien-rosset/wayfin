//! What one client of the stream asked for, and what it has been sent.

use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::utc_text;
use serde_json::{Value as Json, json};

use crate::model::Item;

/// The shortest time between two deltas of one path, and the one of a client that asks for none.
const LEAST_PERIOD: Duration = Duration::from_millis(200);
const PERIOD: Duration = Duration::from_secs(1);

/// The most subscriptions of one client, and the longest pattern.
const MOST_SUBSCRIPTIONS: usize = 64;
const LONGEST_PATTERN: usize = 128;

#[derive(Debug, Clone, PartialEq)]
struct Subscription {
    context: String,
    path: String,
    period: Duration,
}

/// The values that are due of one vessel, by source and time.
type Updates = BTreeMap<(String, Option<i64>), Vec<Json>>;

/// One client of the stream.
#[derive(Debug, Clone, Default)]
pub(crate) struct Client {
    subscriptions: Vec<Subscription>,
    /// What it has been sent, by vessel and path: the report, and when.
    sent: BTreeMap<(String, String), (u64, Duration)>,
}

impl Client {
    /// A client as the query of its request asks: `subscribe=self` when it says nothing.
    pub(crate) fn new(query: &str) -> Self {
        let chosen = query
            .split('&')
            .find_map(|part| part.strip_prefix("subscribe="))
            .unwrap_or("self");
        let context = match chosen {
            "none" => None,
            "all" => Some("*"),
            _ => Some("vessels.self"),
        };
        Self {
            subscriptions: context
                .map(|context| Subscription {
                    context: context.to_owned(),
                    path: "*".to_owned(),
                    period: PERIOD,
                })
                .into_iter()
                .collect(),
            sent: BTreeMap::new(),
        }
    }

    /// Takes a message of the client, and returns the answer it is owed, if any.
    pub(crate) fn message(&mut self, text: &str) -> Option<String> {
        let message: Json = serde_json::from_str(text).ok()?;
        // A request would change something (criterion 15).
        if let Some(id) = message.get("requestId") {
            return Some(
                json!({ "requestId": id, "state": "COMPLETED", "statusCode": 405 }).to_string(),
            );
        }
        let context = message.get("context").and_then(Json::as_str).unwrap_or("*");
        if context.len() > LONGEST_PATTERN {
            return None;
        }
        for (key, subscribing) in [("unsubscribe", false), ("subscribe", true)] {
            let asked = message.get(key).and_then(Json::as_array);
            for one in asked.into_iter().flatten().take(MOST_SUBSCRIPTIONS) {
                let Some(path) = one.get("path").and_then(Json::as_str) else {
                    continue;
                };
                if path.len() > LONGEST_PATTERN {
                    continue;
                }
                if !subscribing {
                    self.subscriptions.retain(|held| {
                        !((context == "*" || held.context == context)
                            && (path == "*" || held.path == path))
                    });
                    // What is asked for again is sent again, and nothing is nulled for it.
                    self.sent.clear();
                    continue;
                }
                let period = one
                    .get("period")
                    .or_else(|| one.get("minPeriod"))
                    .and_then(Json::as_u64)
                    .map_or(PERIOD, Duration::from_millis)
                    .max(LEAST_PERIOD);
                self.subscriptions
                    .retain(|held| held.context != context || held.path != path);
                if self.subscriptions.len() < MOST_SUBSCRIPTIONS {
                    self.subscriptions.push(Subscription {
                        context: context.to_owned(),
                        path: path.to_owned(),
                        period,
                    });
                }
            }
        }
        None
    }

    /// The period of a path the client asked for: the shortest of those that match.
    fn period(&self, context: &str, path: &str, own: &str) -> Option<Duration> {
        self.subscriptions
            .iter()
            .filter(|held| {
                let vessel = if held.context == "vessels.self" {
                    context == own
                } else {
                    matches(&held.context, context)
                };
                vessel && matches(&held.path, path)
            })
            .map(|held| held.period)
            .min()
    }

    /// The deltas that are due at `now`, one for each vessel.
    pub(crate) fn deltas(&mut self, items: &[Item], own: &str, now: Duration) -> Vec<String> {
        let mut due: BTreeMap<String, Updates> = BTreeMap::new();
        let mut present = std::collections::BTreeSet::new();
        for item in items {
            let Some(period) = self.period(&item.context, &item.path, own) else {
                continue;
            };
            let key = (item.context.clone(), item.path.clone());
            present.insert(key.clone());
            if let Some((report, at)) = self.sent.get(&key)
                && (*report == item.report || now.saturating_sub(*at) < period)
            {
                continue;
            }
            self.sent.insert(key, (item.report, now));
            due.entry(item.context.clone())
                .or_default()
                .entry((item.source.clone(), item.time))
                .or_default()
                .push(json!({ "path": item.path, "value": item.value }));
        }
        // What was sent and is served no more is said to have no value, once.
        let gone: Vec<(String, String)> = self
            .sent
            .keys()
            .filter(|key| !present.contains(*key))
            .cloned()
            .collect();
        for key in gone {
            self.sent.remove(&key);
            let (context, path) = key;
            // A name stays: it is not a value that goes stale.
            if path.is_empty() {
                continue;
            }
            due.entry(context)
                .or_default()
                .entry((String::new(), None))
                .or_default()
                .push(json!({ "path": path, "value": null }));
        }
        due.into_iter()
            .map(|(context, updates)| {
                let updates: Vec<Json> = updates
                    .into_iter()
                    .map(|((source, time), values)| {
                        let mut update = json!({ "values": values });
                        if let Some(object) = update.as_object_mut() {
                            if !source.is_empty() {
                                object.insert("$source".to_owned(), source.into());
                            }
                            if let Some(time) = time {
                                object.insert("timestamp".to_owned(), utc_text(time).into());
                            }
                        }
                        update
                    })
                    .collect();
                json!({ "context": context, "updates": updates }).to_string()
            })
            .collect()
    }
}

/// Whether `text` is what `pattern` says, in which `*` stands for any text.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.as_bytes(), text.as_bytes());
    let (mut p, mut t) = (0, 0);
    // Where to go on from when what follows the last `*` does not fit.
    let mut back = None;
    while t < text.len() {
        if pattern.get(p) == Some(&b'*') {
            back = Some((p, t));
            p += 1;
        } else if pattern.get(p) == text.get(t) {
            p += 1;
            t += 1;
        } else if let Some((star, from)) = back {
            back = Some((star, from + 1));
            p = star + 1;
            t = from + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|byte| *byte == b'*')
}

#[cfg(test)]
mod tests;
