//! Documents (ADR-0029): settings of which there can be many, such as connections. Each is one file of
//! declared fields and lists of tables. Pure: no I/O, never panics.

use std::collections::BTreeMap;

use crate::reference::Doc;
use crate::{FILE_VERSION, Kind, Literal, Value, quoted};

/// One field of a document or of a table in it.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    /// Its name in the file.
    pub name: &'static str,
    /// What it holds.
    pub kind: Kind,
    /// Whether it must be there.
    pub required: bool,
    /// What it is when it is not there.
    pub default: Option<Literal>,
    /// What it means, in one line.
    pub description: &'static str,
    /// The rest of its reference.
    pub doc: Doc,
}

/// A list of tables of a document (`[[name]]`).
#[derive(Debug, Clone, Copy)]
pub struct TableField {
    /// Its name in the file.
    pub name: &'static str,
    /// The fields of each table.
    pub fields: &'static [Field],
    /// The most tables.
    pub max: usize,
    /// Whether it is one table (`[name]`) rather than a list.
    pub single: bool,
    /// What it means.
    pub description: &'static str,
}

/// What a kind of document is made of.
#[derive(Debug, Clone, Copy)]
pub struct DocumentType {
    /// What the document describes.
    pub title: &'static str,
    /// Its fields, besides `schema`.
    pub fields: &'static [Field],
    /// Its lists of tables.
    pub tables: &'static [TableField],
}

/// The values of the fields of a document or of a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Record {
    values: BTreeMap<&'static str, Value>,
    given: Vec<&'static str>,
}

impl Record {
    /// The names of the fields that the file has, not those that took their default.
    pub fn given(&self) -> &[&'static str] {
        &self.given
    }

    /// The text of a field.
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The whole number of a field.
    pub fn integer(&self, name: &str) -> Option<i64> {
        match self.values.get(name)? {
            Value::Integer(n) => Some(*n),
            _ => None,
        }
    }

    /// The number of a field.
    pub fn number(&self, name: &str) -> Option<f64> {
        match self.values.get(name)? {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Whether a field says yes.
    pub fn yes(&self, name: &str) -> Option<bool> {
        match self.values.get(name)? {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The texts of a list.
    pub fn list(&self, name: &str) -> Option<&[String]> {
        match self.values.get(name)? {
            Value::List(list) => Some(list),
            _ => None,
        }
    }
}

/// A document that was read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    /// Its fields.
    pub fields: Record,
    tables: BTreeMap<&'static str, Vec<Record>>,
}

impl Document {
    /// The tables of a list; none when the file has none.
    pub fn table(&self, name: &str) -> &[Record] {
        self.tables.get(name).map_or(&[], Vec::as_slice)
    }
}

/// The value of a TOML value, if it is one that a setting can have.
fn value(found: toml::Value) -> Option<Value> {
    Some(match found {
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Integer(n) => Value::Integer(n),
        toml::Value::Float(n) => Value::Number(n),
        toml::Value::String(text) => Value::Text(text),
        toml::Value::Array(items) => Value::List(
            items
                .into_iter()
                .map(|item| match item {
                    toml::Value::String(text) => Some(text),
                    _ => None,
                })
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}

/// The record of a table whose fields are these. Each problem is `field: why`, after `prefix`.
fn record(
    fields: &[Field],
    mut table: toml::Table,
    prefix: &str,
    problems: &mut Vec<String>,
) -> Record {
    let mut record = Record::default();
    for field in fields {
        let taken = match table.remove(field.name) {
            Some(found) => {
                record.given.push(field.name);
                value(found)
                    .ok_or("not a value of this field")
                    .and_then(|value| field.kind.take(value))
                    .map(Some)
            }
            None if field.required => Err("missing"),
            None => Ok(field.default.map(Value::from)),
        };
        match taken {
            Ok(Some(value)) => {
                record.values.insert(field.name, value);
            }
            Ok(None) => {}
            Err(why) => problems.push(format!("{prefix}{}: {why}", field.name)),
        }
    }
    for name in table.keys() {
        problems.push(format!("{prefix}{name}: no such field"));
    }
    record
}

impl DocumentType {
    /// Reads the text of a document. All of it is taken or none: every problem is given.
    pub fn parse(&self, text: &str) -> Result<Document, Vec<String>> {
        let mut table = text.parse::<toml::Table>().map_err(|error| {
            let why: Vec<&str> = error.message().lines().collect();
            vec![format!("not TOML: {}", why.join(" "))]
        })?;
        let mut problems = Vec::new();
        let version = table.remove("schema").and_then(|v| v.as_integer());
        if version != Some(FILE_VERSION) {
            problems.push(format!("schema: expected `schema = {FILE_VERSION}`"));
        }
        let mut document = Document::default();
        for list in self.tables {
            let Some(found) = table.remove(list.name) else {
                continue;
            };
            let items = match found {
                toml::Value::Table(table) if list.single => vec![toml::Value::Table(table)],
                toml::Value::Array(items) if !list.single => items,
                _ => {
                    let expected = if list.single { "a table" } else { "tables" };
                    problems.push(format!("{}: expected {expected}", list.name));
                    continue;
                }
            };
            if items.len() > list.max {
                problems.push(format!("{}: at most {}", list.name, list.max));
                continue;
            }
            let mut records = Vec::new();
            for (number, item) in (1..).zip(items) {
                let toml::Value::Table(item) = item else {
                    problems.push(format!("{}: expected tables", list.name));
                    break;
                };
                let prefix = if list.single {
                    format!("{}.", list.name)
                } else {
                    format!("{}.{number}.", list.name)
                };
                records.push(record(list.fields, item, &prefix, &mut problems));
            }
            document.tables.insert(list.name, records);
        }
        document.fields = record(self.fields, table, "", &mut problems);
        if problems.is_empty() {
            Ok(document)
        } else {
            Err(problems)
        }
    }

    /// The JSON Schema of a document.
    pub fn schema(&self) -> String {
        let mut properties = vec![format!(
            "    \"schema\": {{\"const\": {FILE_VERSION}, \"description\": \"The version of the layout.\"}}"
        )];
        let mut required = vec!["\"schema\"".to_owned()];
        for field in self.fields {
            properties.push(format!("    {}", property(field)));
            if field.required {
                required.push(quoted(field.name));
            }
        }
        for list in self.tables {
            let fields: Vec<String> = list.fields.iter().map(property).collect();
            let needed: Vec<String> = list
                .fields
                .iter()
                .filter(|field| field.required)
                .map(|field| quoted(field.name))
                .collect();
            let table = format!(
                "\"type\": \"object\", \"additionalProperties\": false, \"required\": [{}], \
                 \"properties\": {{{}}}",
                needed.join(", "),
                fields.join(", ")
            );
            let (name, what) = (quoted(list.name), quoted(list.description));
            properties.push(if list.single {
                format!("    {name}: {{\"description\": {what}, {table}}}")
            } else {
                format!(
                    "    {name}: {{\"type\": \"array\", \"maxItems\": {}, \"description\": {what}, \
                     \"items\": {{{table}}}}}",
                    list.max
                )
            });
        }
        format!(
            "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \
             \"title\": {},\n  \"type\": \"object\",\n  \"additionalProperties\": false,\n  \
             \"required\": [{}],\n  \"properties\": {{\n{}\n  }}\n}}\n",
            quoted(self.title),
            required.join(", "),
            properties.join(",\n")
        )
    }
}

/// The property of one field in the schema.
fn property(field: &Field) -> String {
    let mut parts = field.kind.schema();
    if let Some(default) = field.default {
        parts.push(format!("\"default\": {}", default.json()));
    }
    parts.push(format!("\"description\": {}", quoted(field.description)));
    parts.extend(field.doc.schema());
    format!("{}: {{{}}}", quoted(field.name), parts.join(", "))
}

#[cfg(test)]
mod tests;
