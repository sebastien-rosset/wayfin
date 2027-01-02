//! What is read of a portrayal catalogue directory, besides the rules: the colours of a palette
//! and the context parameters with their defaults.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use engine_api::{DisplayCategory, Palette};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

/// The most bytes of a file of the catalogue.
pub(super) const MOST_BYTES: u64 = 4 << 20;

/// The colours of one palette: a token and its sRGB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Colours(pub BTreeMap<String, [u8; 3]>);

/// A context parameter of the rules, as the catalogue declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Parameter {
    pub id: String,
    pub kind: String,
    pub default: String,
}

/// The catalogue as far as it is read here.
#[derive(Debug)]
pub(super) struct Catalogue {
    pub rules: PathBuf,
    pub symbols: PathBuf,
    pub line_styles: PathBuf,
    pub area_fills: PathBuf,
    pub colours: Colours,
    pub parameters: Vec<Parameter>,
    /// The least display category that holds each viewing group of a display mode.
    pub categories: BTreeMap<i32, DisplayCategory>,
}

impl Catalogue {
    pub(super) fn open(directory: &Path, palette: Palette) -> Result<Self, String> {
        let rules = directory.join("Rules");
        if !rules.join("main.lua").is_file() {
            return Err(format!("{} has no Rules/main.lua", directory.display()));
        }
        let colours = read_text(&directory.join("ColorProfiles").join("colorProfile.xml"))?;
        let parameters = read_text(&directory.join("portrayal_catalogue.xml"))?;
        let categories = categories_of(&parameters)?;
        Ok(Self {
            categories,
            rules,
            symbols: directory.join("Symbols"),
            line_styles: directory.join("LineStyles"),
            area_fills: directory.join("AreaFills"),
            colours: colours_of(&colours, palette)?,
            parameters: parameters_of(&parameters)?,
        })
    }
}

/// The least display category that holds each viewing group: a display mode is some layers,
/// and a layer is some viewing groups. A group that no mode holds is not named.
pub(super) fn categories_of(xml: &str) -> Result<BTreeMap<i32, DisplayCategory>, String> {
    #[derive(Default)]
    struct Found {
        /// The layer or the mode that the walk is in.
        layer: Option<String>,
        mode: Option<DisplayCategory>,
        layers: BTreeMap<String, Vec<i32>>,
        modes: Vec<(DisplayCategory, String)>,
    }
    let found = std::cell::RefCell::new(Found::default());
    walk(
        xml,
        |name, element| {
            let mut found = found.borrow_mut();
            match name {
                // A layer is declared with its id, and named inside a mode by its text.
                "viewingGroupLayer" => found.layer = attribute(element, "id")?,
                "displayMode" => {
                    found.mode = match attribute(element, "id")?.as_deref() {
                        Some("DisplayBase") => Some(DisplayCategory::Base),
                        Some("StandardDisplay") => Some(DisplayCategory::Standard),
                        Some("OtherInformation") => Some(DisplayCategory::All),
                        _ => None,
                    };
                }
                "foundationMode" => found.layer = None,
                _ => {}
            }
            Ok(())
        },
        |name, text| {
            let mut found = found.borrow_mut();
            let text = text.trim();
            match name {
                "viewingGroup" => {
                    if let (Some(layer), Ok(group)) = (found.layer.clone(), text.parse()) {
                        found.layers.entry(layer).or_default().push(group);
                    }
                }
                "viewingGroupLayer" => {
                    if let (Some(mode), false) = (found.mode, text.is_empty()) {
                        found.modes.push((mode, text.to_owned()));
                    }
                }
                _ => {}
            }
        },
    )?;
    let found = found.into_inner();
    let mut categories = BTreeMap::new();
    for (mode, layer) in &found.modes {
        for &group in found.layers.get(layer).into_iter().flatten() {
            let least = categories.entry(group).or_insert(*mode);
            *least = (*least).min(*mode);
        }
    }
    Ok(categories)
}

/// The text of a file of at most [`MOST_BYTES`].
pub(super) fn read_text(path: &Path) -> Result<String, String> {
    let at = |why: &dyn std::fmt::Display| format!("{}: {why}", path.display());
    let mut text = String::new();
    File::open(path)
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_string(&mut text))
        .map_err(|why| at(&why))?;
    if u64::try_from(text.len()).is_ok_and(|length| length <= MOST_BYTES) {
        Ok(text)
    } else {
        Err(at(&"too large"))
    }
}

/// Each element with what it holds, as the names of the open elements and then the text.
pub(super) fn walk(
    xml: &str,
    mut start: impl FnMut(&str, &BytesStart<'_>) -> Result<(), String>,
    mut text: impl FnMut(&str, &str),
) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    let mut open: Vec<String> = Vec::new();
    loop {
        match reader.read_event().map_err(|why| why.to_string())? {
            Event::Start(element) => {
                let name = element.local_name().as_ref().to_owned();
                start(&name, &element)?;
                open.push(name);
            }
            // An element with nothing in it opens nothing.
            Event::Empty(element) => start(element.local_name().as_ref(), &element)?,
            Event::End(_) => {
                open.pop();
            }
            Event::Text(content) => {
                if let Some(name) = open.last() {
                    text(name, &content.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::Eof if open.is_empty() => return Ok(()),
            Event::Eof => return Err("the file ends early".to_owned()),
            _ => {}
        }
    }
}

pub(super) fn attribute(element: &BytesStart<'_>, name: &str) -> Result<Option<String>, String> {
    let found = element
        .try_get_attribute(name)
        .map_err(|why| why.to_string())?;
    Ok(found.map(|found| found.value.into_owned()))
}

/// The colours of a palette of a colour profile.
pub(super) fn colours_of(xml: &str, palette: Palette) -> Result<Colours, String> {
    let wanted = match palette {
        Palette::Day => "Day",
        Palette::Dusk => "Dusk",
        Palette::Night => "Night",
    };
    // Where the walk is: in the wanted palette, and at which token.
    let place = std::cell::RefCell::new((false, None::<String>));
    let mut colours = BTreeMap::<String, [u8; 3]>::new();
    walk(
        xml,
        |name, element| {
            match name {
                "palette" => {
                    let is = attribute(element, "name")?.is_some_and(|name| name == wanted);
                    place.borrow_mut().0 = is;
                }
                "item" => place.borrow_mut().1 = attribute(element, "token")?,
                _ => {}
            }
            Ok(())
        },
        |name, content| {
            let channel = match name {
                "red" => 0,
                "green" => 1,
                "blue" => 2,
                _ => return,
            };
            let place = place.borrow();
            if let (true, Some(token), Ok(value)) = (place.0, &place.1, content.trim().parse()) {
                colours.entry(token.clone()).or_default()[channel] = value;
            }
        },
    )?;
    if colours.is_empty() {
        return Err(format!("no colours for the palette {wanted}"));
    }
    Ok(Colours(colours))
}

/// The context parameters of a portrayal catalogue.
pub(super) fn parameters_of(xml: &str) -> Result<Vec<Parameter>, String> {
    let parameters = std::cell::RefCell::new(Vec::<Parameter>::new());
    let inside = std::cell::Cell::new(false);
    walk(
        xml,
        |name, element| {
            if name == "parameter" {
                let id = attribute(element, "id")?;
                inside.set(id.is_some());
                if let Some(id) = id {
                    parameters.borrow_mut().push(Parameter {
                        id,
                        kind: String::new(),
                        default: String::new(),
                    });
                }
            }
            Ok(())
        },
        |name, content| {
            if !inside.get() {
                return;
            }
            if let Some(last) = parameters.borrow_mut().last_mut() {
                match name {
                    "type" => content.trim().clone_into(&mut last.kind),
                    "default" => content.trim().clone_into(&mut last.default),
                    _ => {}
                }
            }
        },
    )?;
    let parameters = parameters.into_inner();
    if parameters.is_empty() {
        return Err("no context parameters".to_owned());
    }
    Ok(parameters)
}
