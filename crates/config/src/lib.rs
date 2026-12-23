//! Settings (ADR-0029, SPEC-0076): each is defined once, by the crate that uses it; a registry collects
//! the definitions, generates their schema, and puts the layers of values together. Pure: no I/O.

use std::collections::BTreeMap;

/// What a setting holds.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// Yes or no.
    Bool,
    /// A whole number between the limits, both included.
    Integer {
        /// The least.
        min: i64,
        /// The greatest.
        max: i64,
    },
    /// A number between the limits, both included.
    Number {
        /// The SI unit.
        unit: &'static str,
        /// The least.
        min: f64,
        /// The greatest.
        max: f64,
    },
    /// Text that the check takes.
    Text {
        /// The regular expression of the schema.
        pattern: &'static str,
        /// Whether a text is a value.
        check: fn(&str) -> bool,
    },
}

/// A default, written in a definition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Literal {
    /// Yes or no.
    Bool(bool),
    /// A whole number.
    Integer(i64),
    /// A number.
    Number(f64),
    /// Text.
    Text(&'static str),
}

/// A value of a setting.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Yes or no.
    Bool(bool),
    /// A whole number.
    Integer(i64),
    /// A number.
    Number(f64),
    /// Text.
    Text(String),
}

/// When a change takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applies {
    /// While the engine runs.
    AtOnce,
    /// When the engine next starts.
    AfterRestart,
}

/// One setting.
#[derive(Debug, Clone, Copy)]
pub struct Definition {
    /// `section.name`.
    pub key: &'static str,
    /// What it holds.
    pub kind: Kind,
    /// What it is when nobody says.
    pub default: Option<Literal>,
    /// When a change takes effect.
    pub applies: Applies,
    /// What it means.
    pub description: &'static str,
}

/// Why definitions are refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionError(pub String);

/// Every definition, by key.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    definitions: BTreeMap<&'static str, Definition>,
}

/// Which layer a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// The definition.
    Default,
    /// A file.
    Saved,
    /// Given for this run.
    Override,
}

/// The values in force.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    values: BTreeMap<String, (Value, Layer)>,
    /// What was wrong with saved values; the defaults are used instead.
    pub problems: Vec<String>,
}

impl Kind {
    /// The value, if this kind takes it; a whole number is a number too.
    fn take(&self, value: Value) -> Result<Value, &'static str> {
        match (*self, value) {
            (Self::Bool, value @ Value::Bool(_)) => Ok(value),
            (Self::Bool, _) => Err("expected true or false"),
            (Self::Integer { min, max }, Value::Integer(n)) if (min..=max).contains(&n) => {
                Ok(Value::Integer(n))
            }
            (Self::Integer { .. }, _) => Err("expected a whole number within the limits"),
            (Self::Number { min, max, .. }, Value::Integer(n))
                if (min..=max).contains(&(n as f64)) =>
            {
                Ok(Value::Number(n as f64))
            }
            (Self::Number { min, max, .. }, Value::Number(n)) if (min..=max).contains(&n) => {
                Ok(Value::Number(n))
            }
            (Self::Number { .. }, _) => Err("expected a number within the limits"),
            (Self::Text { check, .. }, Value::Text(text)) if check(&text) => Ok(Value::Text(text)),
            (Self::Text { .. }, _) => Err("expected text in quotes that the setting accepts"),
        }
    }

    /// The value of a text of the command line.
    fn parse(&self, text: &str) -> Result<Value, &'static str> {
        let value = match self {
            Self::Bool => text.parse().map(Value::Bool).ok(),
            Self::Integer { .. } => text.parse().map(Value::Integer).ok(),
            Self::Number { .. } => text.parse().map(Value::Number).ok(),
            Self::Text { .. } => Some(Value::Text(text.to_owned())),
        };
        // What does not parse is refused with the same words as what is out of the limits.
        self.take(value.unwrap_or_else(|| Value::Text(String::new())))
    }
}

impl From<Literal> for Value {
    fn from(literal: Literal) -> Self {
        match literal {
            Literal::Bool(b) => Self::Bool(b),
            Literal::Integer(n) => Self::Integer(n),
            Literal::Number(n) => Self::Number(n),
            Literal::Text(text) => Self::Text(text.to_owned()),
        }
    }
}

/// `section.name`, in lower case letters, digits and `_`.
fn well_formed(key: &str) -> bool {
    let word = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    key.split_once('.')
        .is_some_and(|(section, name)| word(section) && word(name))
}

/// A JSON string.
fn quoted(text: &str) -> String {
    let mut json = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => json.extend(['\\', c]),
            c if c < ' ' => json.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => json.push(c),
        }
    }
    json.push('"');
    json
}

impl Definition {
    /// Its property of the schema.
    fn schema(&self) -> String {
        let mut parts = Vec::new();
        match self.kind {
            Kind::Bool => parts.push("\"type\": \"boolean\"".to_owned()),
            Kind::Integer { min, max } => parts.push(format!(
                "\"type\": \"integer\", \"minimum\": {min}, \"maximum\": {max}"
            )),
            Kind::Number { unit, min, max } => parts.push(format!(
                "\"type\": \"number\", \"minimum\": {min}, \"maximum\": {max}, \"x-unit\": {}",
                quoted(unit)
            )),
            Kind::Text { pattern, .. } => parts.push(format!(
                "\"type\": \"string\", \"pattern\": {}",
                quoted(pattern)
            )),
        }
        if let Some(default) = self.default {
            let default = match default {
                Literal::Bool(b) => b.to_string(),
                Literal::Integer(n) => n.to_string(),
                Literal::Number(n) => n.to_string(),
                Literal::Text(text) => quoted(text),
            };
            parts.push(format!("\"default\": {default}"));
        }
        parts.push(format!("\"description\": {}", quoted(self.description)));
        let applies = match self.applies {
            Applies::AtOnce => "at-once",
            Applies::AfterRestart => "after-restart",
        };
        parts.push(format!("\"x-applies\": \"{applies}\""));
        format!("    {}: {{{}}}", quoted(self.key), parts.join(", "))
    }
}

impl Registry {
    /// Collects definitions.
    pub fn new(definitions: impl IntoIterator<Item = Definition>) -> Result<Self, DefinitionError> {
        let mut registry = Self::default();
        for definition in definitions {
            let key = definition.key;
            let refuse = |why: &str| DefinitionError(format!("{key}: {why}"));
            if !well_formed(key) {
                return Err(refuse("not a key of the form section.name"));
            }
            if definition.description.is_empty() {
                return Err(refuse("no description"));
            }
            if let Some(default) = definition.default {
                definition.kind.take(default.into()).map_err(refuse)?;
            }
            if registry.definitions.insert(key, definition).is_some() {
                return Err(refuse("defined twice"));
            }
        }
        Ok(registry)
    }

    /// The definition of a key.
    pub fn get(&self, key: &str) -> Option<&Definition> {
        self.definitions.get(key)
    }

    /// The names of the sections, in order.
    pub fn sections(&self) -> Vec<&'static str> {
        let mut sections: Vec<&str> = self
            .definitions
            .keys()
            .filter_map(|key| key.split_once('.').map(|(section, _)| section))
            .collect();
        sections.dedup();
        sections
    }

    /// The JSON Schema of the settings.
    pub fn schema(&self) -> String {
        let properties: Vec<String> = self.definitions.values().map(Definition::schema).collect();
        format!(
            "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \
             \"type\": \"object\",\n  \"additionalProperties\": false,\n  \
             \"properties\": {{\n{}\n  }}\n}}\n",
            properties.join(",\n")
        )
    }

    /// Puts the layers together. A saved value that is wrong is a problem and is not used; an override
    /// that is wrong is an error.
    pub fn resolve(
        &self,
        saved: impl IntoIterator<Item = (String, Value)>,
        overrides: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Settings, String> {
        let mut settings = Settings::default();
        for (key, definition) in &self.definitions {
            if let Some(default) = definition.default {
                let value = (default.into(), Layer::Default);
                settings.values.insert((*key).to_owned(), value);
            }
        }
        for (key, value) in saved {
            let taken = self
                .get(&key)
                .ok_or("no such setting")
                .and_then(|definition| definition.kind.take(value));
            match taken {
                Ok(value) => {
                    settings.values.insert(key, (value, Layer::Saved));
                }
                Err(why) => settings.problems.push(format!("{key}: {why}")),
            }
        }
        for (key, text) in overrides {
            let value = self
                .get(&key)
                .ok_or("no such setting")
                .and_then(|definition| definition.kind.parse(&text))
                .map_err(|why| format!("{key}={text}: {why}"))?;
            let before = settings
                .values
                .insert(key.clone(), (value, Layer::Override));
            if before.is_some_and(|(_, layer)| layer == Layer::Override) {
                return Err(format!("{key}: set twice"));
            }
        }
        Ok(settings)
    }
}

/// What a section's file holds.
#[derive(Debug, Default, PartialEq)]
pub struct Section {
    /// Each `name = value`, keyed `section.name`.
    pub values: Vec<(String, Value)>,
    /// What could not be taken.
    pub problems: Vec<String>,
}

/// The values and the problems of the text of a section's file (`schema` and `name = value` lines).
/// A text that is not TOML at all is an error.
pub fn parse_section(section: &str, text: &str) -> Result<Section, String> {
    let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let mut values = Vec::new();
    let mut problems = Vec::new();
    for (name, value) in table {
        // The version of the file's layout; there is only one so far.
        if name == "schema" {
            continue;
        }
        let key = format!("{section}.{name}");
        let value = match value {
            toml::Value::Boolean(b) => Value::Bool(b),
            toml::Value::Integer(n) => Value::Integer(n),
            toml::Value::Float(n) => Value::Number(n),
            toml::Value::String(text) => Value::Text(text),
            _ => {
                problems.push(format!("{key}: not a single value"));
                continue;
            }
        };
        values.push((key, value));
    }
    Ok(Section { values, problems })
}

impl Settings {
    /// The value of a key and where it comes from; `None` when it has none.
    pub fn get(&self, key: &str) -> Option<(&Value, Layer)> {
        self.values.get(key).map(|(value, layer)| (value, *layer))
    }

    /// The text of a key.
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)?.0 {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
