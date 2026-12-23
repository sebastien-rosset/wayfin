//! Settings (ADR-0029, SPEC-0076): each is defined once, by the crate that uses it; a registry collects
//! the definitions, generates their schema, and puts the layers of values together. Pure: no I/O.

use std::collections::BTreeMap;

pub mod document;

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
    /// One of these words.
    Choice(&'static [&'static str]),
    /// A list of texts that the check takes.
    List {
        /// The regular expression of each text, for the schema.
        pattern: &'static str,
        /// Whether a text is one.
        check: fn(&str) -> bool,
        /// The most texts.
        max: usize,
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
    /// Texts.
    List(Vec<String>),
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
            (Self::Choice(words), Value::Text(text)) if words.contains(&text.as_str()) => {
                Ok(Value::Text(text))
            }
            (Self::Choice(_), _) => Err("expected one of the words of the setting"),
            (Self::List { check, max, .. }, Value::List(list))
                if list.len() <= max && list.iter().all(|text| check(text)) =>
            {
                Ok(Value::List(list))
            }
            (Self::List { .. }, _) => Err("expected a list of texts that the setting accepts"),
        }
    }

    /// The value of a text of the command line.
    fn parse(&self, text: &str) -> Result<Value, &'static str> {
        let value = match self {
            Self::Bool => text.parse().map(Value::Bool).ok(),
            Self::Integer { .. } => text.parse().map(Value::Integer).ok(),
            Self::Number { .. } => text.parse().map(Value::Number).ok(),
            Self::Text { .. } | Self::Choice(_) => Some(Value::Text(text.to_owned())),
            // A list is not written on the command line.
            Self::List { .. } => None,
        };
        // What does not parse is refused with the same words as what is out of the limits.
        self.take(value.unwrap_or_else(|| Value::Text(String::new())))
    }
}

impl Kind {
    /// The parts of its property in a schema.
    fn schema(&self) -> Vec<String> {
        match *self {
            Self::Bool => vec!["\"type\": \"boolean\"".to_owned()],
            Self::Integer { min, max } => vec![format!(
                "\"type\": \"integer\", \"minimum\": {min}, \"maximum\": {max}"
            )],
            Self::Number { unit, min, max } => vec![format!(
                "\"type\": \"number\", \"minimum\": {min}, \"maximum\": {max}, \"x-unit\": {}",
                quoted(unit)
            )],
            Self::Text { pattern, .. } => vec![format!(
                "\"type\": \"string\", \"pattern\": {}",
                quoted(pattern)
            )],
            Self::Choice(words) => {
                let words: Vec<String> = words.iter().map(|word| quoted(word)).collect();
                vec![format!("\"enum\": [{}]", words.join(", "))]
            }
            Self::List { pattern, max, .. } => vec![format!(
                "\"type\": \"array\", \"maxItems\": {max}, \"items\": {{\"type\": \"string\", \"pattern\": {}}}",
                quoted(pattern)
            )],
        }
    }
}

impl Literal {
    /// As JSON writes it.
    fn json(&self) -> String {
        match *self {
            Self::Bool(b) => b.to_string(),
            Self::Integer(n) => n.to_string(),
            Self::Number(n) => n.to_string(),
            Self::Text(text) => quoted(text),
        }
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

/// Names joined by dots, at least two, each a lower case letter and then letters, digits and `_`
/// (`design.draft.maximum`). The second is not `schema`, the version of a section's file.
fn well_formed(key: &str) -> bool {
    let word = |word: &str| {
        word.starts_with(|c: char| c.is_ascii_lowercase())
            && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    key.contains('.') && key.split('.').all(word) && key.split('.').nth(1) != Some("schema")
}

/// Whether `key` is a table that holds `other`.
fn holds(key: &str, other: &str) -> bool {
    other
        .strip_prefix(key)
        .is_some_and(|rest| rest.starts_with('.'))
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
        let mut parts = self.kind.schema();
        if let Some(default) = self.default {
            let default = default.json();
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
            let mut others = registry.definitions.keys();
            if others.any(|other| holds(key, other) || holds(other, key)) {
                return Err(refuse("a key and a table at once"));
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

/// The version of the layout of a section's file.
const FILE_VERSION: i64 = 1;

/// The values and the problems of the text of a section's file (`schema`, `name = value` lines and
/// tables of them). A text that is not TOML at all is an error.
pub fn parse_section(section: &str, text: &str) -> Result<Section, String> {
    let mut table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let mut found = Section::default();
    // Values of a file without the version, or of another one, count as far as they are understood.
    let version = table.remove("schema");
    if version.and_then(|v| v.as_integer()) != Some(FILE_VERSION) {
        let problem = format!("{section}.schema: expected `schema = {FILE_VERSION}`");
        found.problems.push(problem);
    }
    found.take(section, table);
    Ok(found)
}

impl Section {
    /// The values of a table whose key is `prefix`. The parser limits how deep tables go.
    fn take(&mut self, prefix: &str, table: toml::Table) {
        for (name, value) in table {
            let key = format!("{prefix}.{name}");
            // A quoted name with a dot would say the same key as a table does.
            if name.contains('.') {
                self.problems
                    .push(format!("{key}: a name cannot have a dot"));
                continue;
            }
            let value = match value {
                toml::Value::Boolean(b) => Value::Bool(b),
                toml::Value::Integer(n) => Value::Integer(n),
                toml::Value::Float(n) => Value::Number(n),
                toml::Value::String(text) => Value::Text(text),
                toml::Value::Table(table) => {
                    self.take(&key, table);
                    continue;
                }
                _ => {
                    self.problems.push(format!("{key}: not a single value"));
                    continue;
                }
            };
            self.values.push((key, value));
        }
    }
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
