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

impl Registry {
    /// Collects definitions.
    pub fn new(
        _definitions: impl IntoIterator<Item = Definition>,
    ) -> Result<Self, DefinitionError> {
        Ok(Self::default())
    }

    /// The definition of a key.
    pub fn get(&self, key: &str) -> Option<&Definition> {
        self.definitions.get(key)
    }

    /// The names of the sections.
    pub fn sections(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// The JSON Schema of the settings.
    pub fn schema(&self) -> String {
        String::new()
    }

    /// Puts the layers together; an override that is wrong is an error.
    pub fn resolve(
        &self,
        _saved: impl IntoIterator<Item = (String, Value)>,
        _overrides: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Settings, String> {
        Ok(Settings::default())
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
