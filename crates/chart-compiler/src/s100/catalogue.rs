//! The exchange catalogue of an S-100 exchange set, `CATALOG.XML` (S-100 Part 17). Only what the
//! compiler acts on is read; the digital signatures are not checked.

#[cfg(test)]
mod tests;

use quick_xml::XmlVersion;
use quick_xml::events::Event;
use quick_xml::reader::Reader;

use crate::s57::{Damage, MAX_BYTES, Refusal};

/// The most elements inside one another.
const MAX_DEPTH: usize = 64;
/// The longest text that is read of one element.
const MAX_TEXT: usize = 4096;

/// What a dataset is listed as.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dataset {
    /// Its path from the root of the set, with `/`.
    pub file: String,
    /// Its product, such as `S-101`; empty when not said.
    pub product: String,
    /// Whether it is compressed.
    pub compressed: bool,
    /// Whether it is encrypted.
    pub protected: bool,
    /// Whether the producer withdraws the cell.
    pub cancellation: bool,
    /// The day of issue, when it is written as one.
    pub issued: Option<(u16, u8, u8)>,
}

/// A support file as the catalogue lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Support {
    /// Its path.
    pub file: String,
    /// Whether it is compressed.
    pub compressed: bool,
}

/// What a catalogue lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
    /// The datasets.
    pub datasets: Vec<Dataset>,
    /// The support files.
    pub support: Vec<Support>,
}

const DAMAGED: Refusal = Refusal::Damaged {
    record: None,
    damage: Damage::Field,
};

/// Reads a catalogue.
///
/// # Errors
///
/// It is too large, is not sound XML, declares a document type, or lists nothing.
pub fn read_catalogue(bytes: &[u8]) -> Result<Catalogue, Refusal> {
    if bytes.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DAMAGED)?;
    let mut reader = Reader::from_str(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut walk = Walk::default();
    loop {
        match reader.read_event().map_err(|_| DAMAGED)? {
            Event::Start(start) => walk.start(start.local_name().as_ref())?,
            Event::Empty(start) => {
                walk.start(start.local_name().as_ref())?;
                walk.end();
            }
            Event::End(_) => walk.end(),
            Event::Text(text) => walk.text(&text.xml_content(XmlVersion::Implicit1_0)),
            Event::CData(text) => walk.text(&text.xml_content(XmlVersion::Implicit1_0)),
            Event::GeneralRef(reference) => {
                let character = match reference.resolve_char_ref().map_err(|_| DAMAGED)? {
                    Some(character) => character.to_string(),
                    None => {
                        let name = reference.xml_content(XmlVersion::Implicit1_0);
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or(DAMAGED)?
                            .to_owned()
                    }
                };
                walk.text(&character);
            }
            // A declared type could make entities that grow without end.
            Event::DocType(_) => return Err(DAMAGED),
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    let found = walk.found;
    // A cut file must not pass for a shorter set.
    if !walk.open.is_empty()
        || !walk.root
        || (found.datasets.is_empty() && found.support.is_empty())
    {
        return Err(DAMAGED);
    }
    Ok(found)
}

/// The elements that hold one listed file.
const DATASET: &str = "S100_DatasetDiscoveryMetadata";
const SUPPORT: &str = "S100_SupportFileDiscoveryMetadata";

#[derive(Default)]
struct Walk {
    open: Vec<String>,
    root: bool,
    text: String,
    dataset: Dataset,
    found: Catalogue,
}

impl Walk {
    fn start(&mut self, name: &str) -> Result<(), Refusal> {
        if self.open.len() >= MAX_DEPTH || name.len() > MAX_TEXT {
            return Err(DAMAGED);
        }
        if self.open.is_empty() {
            if self.root || name != "S100_ExchangeCatalogue" {
                return Err(DAMAGED);
            }
            self.root = true;
        }
        if name == DATASET || name == SUPPORT {
            self.dataset = Dataset::default();
        }
        self.open.push(name.to_owned());
        self.text.clear();
        Ok(())
    }

    fn text(&mut self, text: &str) {
        // A longer value than any read here is cut, and is then no value.
        if self.text.len() <= MAX_TEXT {
            self.text.push_str(text);
        }
    }

    fn end(&mut self) {
        let Some(name) = self.open.pop() else {
            return;
        };
        let value = std::mem::take(&mut self.text);
        let value = value.trim();
        let parent = self.open.last().map(String::as_str);
        match (parent, name.as_str()) {
            (Some(DATASET | SUPPORT), "fileName") => self.dataset.file = path(value),
            (Some(DATASET | SUPPORT), "compressionFlag") => self.dataset.compressed = truth(value),
            (Some(DATASET | SUPPORT), "dataProtection") => self.dataset.protected = truth(value),
            // The standard spells it both ways.
            (Some(DATASET), "purpose") => {
                self.dataset.cancellation = matches!(value, "cancellation" | "cancelled");
            }
            (Some(DATASET), "issueDate") => self.dataset.issued = day(value),
            // Also written by the name of the product specification.
            (Some("productSpecification"), "productIdentifier") => {
                value.clone_into(&mut self.dataset.product);
            }
            (_, DATASET) => {
                let dataset = std::mem::take(&mut self.dataset);
                if !dataset.file.is_empty() {
                    self.found.datasets.push(dataset);
                }
            }
            (_, SUPPORT) => {
                let support = std::mem::take(&mut self.dataset);
                // What is scrambled is not the file that features name.
                if !(support.file.is_empty() || support.protected) {
                    self.found.support.push(Support {
                        file: support.file,
                        compressed: support.compressed,
                    });
                }
            }
            _ => {}
        }
    }
}

/// A path as the file system takes it: a name may be written as a `file:` URI from the root,
/// with one colon or two.
pub(crate) fn path(value: &str) -> String {
    let value = value
        .strip_prefix("file:")
        .map_or(value, |rest| rest.trim_start_matches(':'));
    value.replace('\\', "/").trim_start_matches('/').to_owned()
}

/// Anything but a plain "no" counts, so that an unread flag does not pass for clear.
fn truth(value: &str) -> bool {
    !matches!(value, "false" | "0")
}

/// A day written `YYYY-MM-DD`, with or without a time zone after it.
fn day(value: &str) -> Option<(u16, u8, u8)> {
    let mut parts = value.get(..10)?.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let day = (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    (year.len() == 4 && (1..=12).contains(&day.1) && (1..=31).contains(&day.2)).then_some(day)
}
