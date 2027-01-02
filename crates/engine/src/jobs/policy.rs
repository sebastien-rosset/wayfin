//! What the download policy holds, and how it is kept (SPEC-0264).

use engine_api::{
    Allowance, Category, ConnectionClass, DownloadPolicy, Held, Period, Received, Situation,
};
use serde_json::{Value, json};

const CLASSES: [(ConnectionClass, &str); 4] = [
    (ConnectionClass::Unmarked, "unmarked"),
    (ConnectionClass::Free, "free"),
    (ConnectionClass::Metered, "metered"),
    (ConnectionClass::Expensive, "expensive"),
];

const CATEGORIES: [(Category, &str); 4] = [
    (Category::Charts, "charts"),
    (Category::Weather, "weather"),
    (Category::CurrentsAndTides, "currents"),
    (Category::Reference, "reference"),
];

/// What of the policy holds a category: an active situation that pauses it, or else the
/// connection.
pub(super) fn holds(policy: &DownloadPolicy, category: Category) -> Option<Held> {
    let situation = policy
        .situations
        .iter()
        .find(|situation| situation.active && situation.paused.contains(&category));
    if let Some(situation) = situation {
        return Some(Held::Situation(situation.name.clone()));
    }
    let allowed: &[Category] = match policy.connection {
        ConnectionClass::Unmarked => &[],
        ConnectionClass::Free => &policy.free,
        ConnectionClass::Metered => &policy.metered,
        ConnectionClass::Expensive => &policy.expensive,
    };
    (!allowed.contains(&category)).then_some(Held::Connection(policy.connection))
}

/// The most a job may take by itself on the connection in use (SPEC-0280).
pub(super) fn budget(policy: &DownloadPolicy) -> Option<u64> {
    match policy.connection {
        ConnectionClass::Metered => policy.metered_budget,
        ConnectionClass::Expensive => policy.expensive_budget,
        ConnectionClass::Unmarked | ConnectionClass::Free => None,
    }
}

/// The number the store knows a class by, for those whose bytes are counted (SPEC-0343).
pub(super) fn counted(class: ConnectionClass) -> Option<i64> {
    match class {
        ConnectionClass::Metered => Some(2),
        ConnectionClass::Expensive => Some(3),
        ConnectionClass::Unmarked | ConnectionClass::Free => None,
    }
}

/// What is left of the allowance of the connection in use, and which period leaves least.
pub(super) fn left(policy: &DownloadPolicy, used: Received) -> Option<(u64, Period)> {
    let allowance = match policy.connection {
        ConnectionClass::Metered => policy.metered_allowance,
        ConnectionClass::Expensive => policy.expensive_allowance,
        ConnectionClass::Unmarked | ConnectionClass::Free => return None,
    };
    let day = allowance
        .day
        .map(|most| (most.saturating_sub(used.day), Period::Day));
    let month = allowance
        .month
        .map(|most| (most.saturating_sub(used.month), Period::Month));
    // The month's says more when both leave the same.
    month.into_iter().chain(day).min_by_key(|(left, _)| *left)
}

fn allowance(allowance: Allowance) -> Value {
    json!({ "day": allowance.day, "month": allowance.month })
}

fn names(categories: &[Category]) -> Value {
    categories
        .iter()
        .filter_map(|category| {
            let found = CATEGORIES.iter().find(|(known, _)| known == category);
            found.map(|(_, name)| Value::from(*name))
        })
        .collect()
}

pub(super) fn written(policy: &DownloadPolicy) -> String {
    let connection = CLASSES
        .iter()
        .find(|(class, _)| *class == policy.connection)
        .map_or("", |(_, name)| name);
    let situations: Vec<_> = policy
        .situations
        .iter()
        .map(|situation| {
            json!({
                "name": situation.name,
                "active": situation.active,
                "paused": names(&situation.paused),
            })
        })
        .collect();
    json!({
        "connection": connection,
        "free": names(&policy.free),
        "metered": names(&policy.metered),
        "expensive": names(&policy.expensive),
        "metered_budget": policy.metered_budget,
        "expensive_budget": policy.expensive_budget,
        "metered_allowance": allowance(policy.metered_allowance),
        "expensive_allowance": allowance(policy.expensive_allowance),
        "situations": situations,
    })
    .to_string()
}

fn categories(value: &Value) -> Option<Vec<Category>> {
    value
        .as_array()?
        .iter()
        .map(|name| {
            let name = name.as_str()?;
            let found = CATEGORIES.iter().find(|(_, known)| *known == name);
            found.map(|(category, _)| *category)
        })
        .collect()
}

pub(super) fn read(text: &str) -> Option<DownloadPolicy> {
    let value: Value = serde_json::from_str(text).ok()?;
    let connection = value.get("connection")?.as_str()?;
    let (connection, _) = CLASSES.iter().find(|(_, name)| *name == connection)?;
    let situations = value
        .get("situations")?
        .as_array()?
        .iter()
        .map(|situation| {
            Some(Situation {
                name: situation.get("name")?.as_str()?.to_owned(),
                active: situation.get("active")?.as_bool()?,
                paused: categories(situation.get("paused")?)?,
            })
        })
        .collect::<Option<_>>()?;
    let budget = |key: &str| {
        let value = value.get(key)?;
        if value.is_null() {
            Some(None)
        } else {
            value.as_u64().map(Some)
        }
    };
    let allowed = |key: &str| {
        let value = value.get(key)?;
        let of = |period: &str| match value.get(period)? {
            Value::Null => Some(None),
            bytes => bytes.as_u64().map(Some),
        };
        Some(Allowance {
            day: of("day")?,
            month: of("month")?,
        })
    };
    Some(DownloadPolicy {
        connection: *connection,
        free: categories(value.get("free")?)?,
        metered: categories(value.get("metered")?)?,
        expensive: categories(value.get("expensive")?)?,
        metered_budget: budget("metered_budget")?,
        expensive_budget: budget("expensive_budget")?,
        situations,
        metered_allowance: allowed("metered_allowance")?,
        expensive_allowance: allowed("expensive_allowance")?,
    })
}
